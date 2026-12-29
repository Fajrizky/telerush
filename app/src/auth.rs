//! Drop the command sender to close without starting a logout. An in-flight
//! logout continues until TDLib closes, reports an error or reaches its deadline.
mod storage;
pub use storage::validate_credentials;
#[allow(unsafe_code)]
mod td;

use crate::messaging::{Engine, Request, Snapshot};
use serde_json::{Value, json};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "Telegram authentication failed. Try connecting again.";
const LOGOUT_FAILED: &str = "Logout not confirmed. Check Devices in Telegram.";
const CLEANUP_FAILED: &str =
    "Telegram signed out, but local session cleanup failed. Check the TeleRush data folder.";
const UNSUPPORTED: &str = "This sign-in step is not supported. Use QR and two-step verification.";

pub enum Command {
    Connect,
    SaveAndConnect { id: String, hash: String },
    Password(String),
    Messaging(Request),
    Cancel,
    Logout,
}

/// Replace the previous QR on every update; discard it on any other event.
pub enum Event {
    Connecting,
    NeedsCredentials,
    Qr(String),
    Password {
        invalid: bool,
    },
    Ready,
    Inbox(Box<Snapshot>),
    /// TDLib completed local sign-out. This does not prove remote revocation.
    SignedOut,
    Cancelled,
    Error(&'static str),
}

pub fn spawn() -> (Sender<Command>, Receiver<Event>) {
    let (commands, events, _) = spawn_joinable();
    (commands, events)
}

/// Drop all command senders before joining. Keep both channel ends with the
/// window: a dropped event receiver is only observable on the next event.
pub fn spawn_joinable() -> (
    Sender<Command>,
    Receiver<Event>,
    std::thread::JoinHandle<()>,
) {
    let (commands, inbox) = mpsc::channel();
    let (events, outbox) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        worker(
            inbox,
            events,
            storage::read,
            storage::write,
            storage::delete_local_key,
            session,
        )
    });
    (commands, outbox, handle)
}

fn worker(
    inbox: Receiver<Command>,
    events: Sender<Event>,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    write: impl Fn(&str, &[u8]) -> Result<()>,
    delete: impl Fn(&str) -> Result<()>,
    mut connect: impl FnMut(&Receiver<Command>, &Sender<Event>, (i32, String)) -> Result<Event>,
) {
    while let Ok(command) = inbox.recv() {
        let submitted = match command {
            Command::Connect => None,
            Command::SaveAndConnect { id, hash } => Some((id, hash)),
            _ => continue,
        };
        if events.send(Event::Connecting).is_err() {
            break;
        }
        let stop = || cancelled(&inbox);
        let end = match storage::credentials(&stop, submitted, &read, &write) {
            _ if stop() => Event::Cancelled,
            Err(storage::SetupError::Cancelled) => Event::Cancelled,
            Err(storage::SetupError::Failed(message)) => Event::Error(message),
            Ok(None) => Event::NeedsCredentials,
            Ok(Some(api)) => match connect(&inbox, &events, api) {
                Ok(Event::SignedOut) => match storage::cleanup_session(&delete) {
                    Ok(()) => Event::SignedOut,
                    Err(()) => Event::Error(CLEANUP_FAILED),
                },
                Ok(event) => event,
                Err(message) => Event::Error(message),
            },
        };
        if events.send(end).is_err() {
            break;
        }
    }
}

fn cancelled(inbox: &Receiver<Command>) -> bool {
    loop {
        match inbox.try_recv() {
            Ok(Command::Cancel) | Err(TryRecvError::Disconnected) => return true,
            Err(TryRecvError::Empty) => return false,
            Ok(_) => continue,
        }
    }
}

fn session(inbox: &Receiver<Command>, events: &Sender<Event>, api: (i32, String)) -> Result<Event> {
    let setup = storage::parameters(&|| cancelled(inbox), api);
    let (params, _lock) = match setup {
        _ if cancelled(inbox) => return Ok(Event::Cancelled),
        Err(storage::SetupError::Cancelled) => return Ok(Event::Cancelled),
        Err(storage::SetupError::Failed(message)) => return Err(message),
        Ok(params) => params,
    };
    let mut client = td::Client::new()?;
    let mut state = State::new(params);
    // Wake the client; only ordered authorization updates drive transitions.
    client.send(json!({"@type":"getAuthorizationState"}));
    let result = drive(&mut client, &mut state, inbox, events);
    if !state.closed {
        client.send(json!({"@type":"close"}));
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Some(update) = client.receive()?
                && authorization(&update) == Some("authorizationStateClosed")
            {
                break;
            }
        }
    }
    result
}

fn drive(
    client: &mut td::Client,
    state: &mut State,
    inbox: &Receiver<Command>,
    events: &Sender<Event>,
) -> Result<Event> {
    loop {
        if state.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(if state.logging_out() {
                LOGOUT_FAILED
            } else {
                "Sign-in timed out. Try again."
            });
        }
        let action = state.poll(inbox, || client.receive())?;
        match action {
            Action::Ignore => {}
            Action::Send(value) => client.send(value),
            Action::Notify(event) => {
                if events.send(event).is_err() {
                    return Ok(Event::Cancelled);
                }
            }
            Action::Finish(event) => return Ok(event),
        }
        if state.phase == Phase::Ready {
            state.engine.tick();
            for request in state.engine.take_requests() {
                client.send(request);
            }
            if let Some(snapshot) = state.engine.snapshot()
                && events.send(Event::Inbox(Box::new(snapshot))).is_err()
            {
                return Ok(Event::Cancelled);
            }
        }
    }
}

fn authorization(update: &Value) -> Option<&str> {
    if update["@type"] == "updateAuthorizationState" {
        Some(
            update["authorization_state"]["@type"]
                .as_str()
                .unwrap_or_default(),
        )
    } else {
        None
    }
}

enum Action {
    Ignore,
    Send(Value),
    Notify(Event),
    Finish(Event),
}

#[derive(PartialEq)]
enum Phase {
    Starting,
    Qr,
    Password,
    Checking,
    Ready,
    Logout,
    LogoutAccepted,
}

struct State {
    engine: Engine,
    params: Option<Value>,
    phase: Phase,
    deadline: Option<Instant>,
    closed: bool,
}

impl State {
    fn new(params: Value) -> Self {
        Self {
            engine: Engine::default(),
            params: Some(params),
            phase: Phase::Starting,
            deadline: Some(Instant::now() + Duration::from_secs(60)),
            closed: false,
        }
    }

    fn logging_out(&self) -> bool {
        matches!(self.phase, Phase::Logout | Phase::LogoutAccepted)
    }

    fn poll(
        &mut self,
        inbox: &Receiver<Command>,
        receive: impl FnOnce() -> Result<Option<Value>>,
    ) -> Result<Action> {
        match inbox.try_recv() {
            Ok(command) => Ok(self.command(command)),
            Err(TryRecvError::Disconnected) if !self.logging_out() => {
                Ok(Action::Finish(Event::Cancelled))
            }
            // A disconnected channel always returns immediately. Keep using the
            // timed native receive during logout, under the original deadline.
            Err(_) => match receive()? {
                Some(value) => self.update(&value),
                None => Ok(Action::Ignore),
            },
        }
    }

    fn command(&mut self, command: Command) -> Action {
        match command {
            Command::Messaging(request) if self.phase == Phase::Ready => {
                self.engine.request(request);
                Action::Ignore
            }
            Command::Cancel if !self.logging_out() => Action::Finish(Event::Cancelled),
            Command::Password(password) if self.phase == Phase::Password => {
                self.phase = Phase::Checking;
                self.deadline = Some(Instant::now() + Duration::from_secs(60));
                Action::Send(json!({
                    "@type":"checkAuthenticationPassword","password":password,"@extra":"password"
                }))
            }
            Command::Logout if self.phase == Phase::Ready => {
                self.phase = Phase::Logout;
                self.deadline = Some(Instant::now() + Duration::from_secs(60));
                Action::Send(json!({"@type":"logOut","@extra":"logout"}))
            }
            _ => Action::Ignore,
        }
    }

    fn password(&mut self, invalid: bool) -> Action {
        self.phase = Phase::Password;
        self.deadline = None;
        Action::Notify(Event::Password { invalid })
    }

    fn update(&mut self, value: &Value) -> Result<Action> {
        // A late chat request can fail while logout is waiting for its own reply.
        let messaging = value["@extra"]
            .as_str()
            .is_some_and(|tag| tag.starts_with("msg:"));
        if messaging {
            if self.phase == Phase::Ready {
                self.engine.update(value);
            }
            return Ok(Action::Ignore);
        }
        if value["@type"] == "error" {
            if self.logging_out() {
                return Err(LOGOUT_FAILED);
            }
            if self.phase == Phase::Checking
                && value["@extra"] == "password"
                && value["message"] == "PASSWORD_HASH_INVALID"
            {
                return Ok(self.password(true));
            }
            return Err(FAILED);
        }
        if self.phase == Phase::Logout && value["@type"] == "ok" && value["@extra"] == "logout" {
            self.phase = Phase::LogoutAccepted;
        }
        let Some(name) = authorization(value) else {
            // TDLib may publish user and chat metadata before a restored session
            // reaches Ready. The worker never publishes it to a signed-out UI.
            if !self.logging_out()
                && value["@type"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("update"))
            {
                self.engine.update(value);
            }
            return Ok(Action::Ignore);
        };
        if name == "authorizationStateClosed" {
            self.closed = true;
            return match self.phase {
                Phase::LogoutAccepted => Ok(Action::Finish(Event::SignedOut)),
                Phase::Logout => Err(LOGOUT_FAILED),
                _ => Err(FAILED),
            };
        }
        if self.logging_out() {
            return Ok(Action::Ignore);
        }
        match name {
            "authorizationStateWaitTdlibParameters" => {
                Ok(Action::Send(self.params.take().ok_or(FAILED)?))
            }
            "authorizationStateWaitPhoneNumber" if self.phase == Phase::Starting => {
                self.phase = Phase::Qr;
                Ok(Action::Send(
                    json!({"@type":"requestQrCodeAuthentication","other_user_ids":[],"@extra":"qr"}),
                ))
            }
            "authorizationStateWaitOtherDeviceConfirmation" => {
                let link = value["authorization_state"]["link"]
                    .as_str()
                    .ok_or(FAILED)?;
                let token = link.strip_prefix("tg://login?token=").ok_or(FAILED)?;
                if token.is_empty()
                    || token.len() > 512
                    || !token
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err(FAILED);
                }
                self.phase = Phase::Qr;
                // TDLib rotates the link. Don't leave a stale code up during outages.
                self.deadline = Some(Instant::now() + Duration::from_secs(45));
                Ok(Action::Notify(Event::Qr(link.to_owned())))
            }
            "authorizationStateWaitPassword" if self.phase == Phase::Checking => Ok(Action::Ignore),
            "authorizationStateWaitPassword" => Ok(self.password(false)),
            "authorizationStateReady" if self.phase == Phase::Ready => Ok(Action::Ignore),
            "authorizationStateReady" => {
                self.phase = Phase::Ready;
                self.deadline = None;
                self.engine.start();
                Ok(Action::Notify(Event::Ready))
            }
            "authorizationStateLoggingOut" | "authorizationStateClosing" => Err(FAILED),
            _ => Err(UNSUPPORTED),
        }
    }
}

#[cfg(test)]
mod tests;
