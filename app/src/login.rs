use qrcode::QrCode;
use rune::{
    AppSpec, Color, Cx, El, Key, ScrollSpec, Shape, Span, TextEdit, TextStyle, Tx, canvas, col, el,
    rich, row, text, text_input,
};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::Duration;
use telerush_rune::auth::{self, Command, Event};
use telerush_rune::icons;
use telerush_rune::settings::{
    AppConfig, Appearance, Density, SendShortcut, SidebarWidth, TextScale,
};

mod inbox;

pub fn run() {
    // Rune defaults to fast process exit, which would skip the worker joins.
    rune::orderly_exit();
    let (commands, events, worker) = auth::spawn_joinable();
    let app = AppSpec::<Login> {
        min_size: Some((420.0, 480.0)),
        families: ("system-ui", "ui-monospace"),
        on_key: Some(Login::on_key),
        ..AppSpec::without_init("TeleRush", (480.0, 640.0), view)
    }
    .with_state(Login::new_auto_connect(commands))
    .chrome(rune::Chrome {
        full_size_content: false,
        traffic_lights: None,
        drag_regions: false,
    })
    .on_quit(|s, _| s.close());

    // AppHandle::update queues work on the UI thread AND wakes Rune from rest.
    let handle = app.handle();
    let picker = handle.clone();
    handle.update(move |s, _| s.picker = Some(picker));
    let relay = std::thread::spawn(move || {
        for event in events {
            handle.update(move |s, tx| s.receive_with_focus(event, tx));
        }
        handle.update(|s, _| s.step = Step::Stopped);
    });
    let result = app.try_run();
    // Closing drops the sole sender immediately. Only an explicitly requested
    // logout may still be in progress; worker exit also ends the relay.
    // Give TDLib its ten-second close deadline plus a little scheduling room.
    // A blocked Keychain prompt or native call must not keep the process alive.
    if !finish_threads(worker, relay, Duration::from_secs(12)) || result.is_err() {
        eprintln!(
            "TeleRush could not start or close cleanly. Check Settings > Devices in Telegram for active sessions."
        );
        std::process::exit(1);
    }
}

fn finish_threads(worker: JoinHandle<()>, relay: JoinHandle<()>, grace: Duration) -> bool {
    let (done, completion) = mpsc::channel();
    std::thread::spawn(move || {
        let stopped = worker.join();
        let drained = relay.join();
        let _ = done.send(stopped.is_ok() && drained.is_ok());
    });
    completion.recv_timeout(grace).unwrap_or(false)
}

enum Step {
    Start,
    Connecting,
    Scan(QrCode),
    Password { edit: Box<TextEdit>, invalid: bool },
    Checking,
    Cancelling,
    Cancelled,
    Ready(Box<inbox::Inbox>),
    SigningOut,
    SignedOut,
    Error(&'static str),
    Stopped,
}

struct Login {
    step: Step,
    config: AppConfig,
    persist: bool,
    commands: Option<Sender<Command>>,
    picker: Option<rune::AppHandle<Login>>,
}

impl Login {
    fn new(commands: Sender<Command>) -> Self {
        #[cfg(test)]
        {
            Self::new_with_config(commands, AppConfig::default(), false)
        }
        #[cfg(not(test))]
        {
            Self::new_with_config(commands, AppConfig::load(), true)
        }
    }

    fn new_auto_connect(commands: Sender<Command>) -> Self {
        let mut state = Self::new(commands);
        state.connect();
        state
    }

    fn new_with_config(commands: Sender<Command>, config: AppConfig, persist: bool) -> Self {
        Self {
            step: Step::Start,
            config,
            persist,
            commands: Some(commands),
            picker: None,
        }
    }

    fn save_config(&self) {
        if self.persist {
            self.config.save();
        }
    }

    fn settings(&self) -> AppConfig {
        self.config
    }

    fn update_config(&mut self, f: impl FnOnce(&mut AppConfig)) {
        f(&mut self.config);
        self.save_config();
    }

    fn reset_settings(&mut self) {
        self.config = AppConfig::default();
        self.save_config();
    }

    fn cycle_appearance(&mut self, tx: &mut Tx) {
        self.config.appearance = self.config.appearance.next();
        self.save_config();
        tx.focus("Appearance", true);
    }

    fn close(&mut self) {
        self.step = Step::Stopped;
        self.commands = None;
    }

    fn send(&mut self, command: Command, pending: Step) {
        self.step = if self
            .commands
            .as_ref()
            .is_some_and(|tx| tx.send(command).is_ok())
        {
            pending
        } else {
            Step::Stopped
        };
    }

    fn can_connect(&self) -> bool {
        matches!(
            self.step,
            Step::Start | Step::Cancelled | Step::SignedOut | Step::Error(_)
        )
    }

    fn connect(&mut self) {
        if self.can_connect() {
            self.send(Command::Connect, Step::Connecting);
        }
    }

    fn dismiss(&mut self, tx: &mut Tx) {
        let _ = tx;
        self.cancel();
    }

    fn on_key(&mut self, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if matches!(key.key, Key::Escape) && self.can_cancel() {
            self.dismiss(tx);
            return true;
        }
        if matches!(self.step, Step::Ready(_)) && key.mods.cmd && !key.mods.ctrl && !key.mods.alt {
            if let Key::Text(text) = &key.key {
                if text.eq_ignore_ascii_case("k") {
                    self.shortcut_search(tx);
                    return true;
                }
                if text.eq_ignore_ascii_case("f") {
                    self.shortcut_find(tx);
                    return true;
                }
                if text == "," {
                    self.shortcut_settings(tx);
                    return true;
                }
                if key.mods.shift && text.eq_ignore_ascii_case("d") {
                    self.toggle_diagnostics(tx);
                    return true;
                }
                if key.mods.shift && text.eq_ignore_ascii_case("v") {
                    self.shortcut_paste_image(tx);
                    return true;
                }
                if let Some(idx) = match text.as_str() {
                    "1" => Some(0),
                    "2" => Some(1),
                    "3" => Some(2),
                    "4" => Some(3),
                    "5" => Some(4),
                    "6" => Some(5),
                    _ => None,
                } {
                    self.shortcut_folder(idx, tx);
                    return true;
                }
            }
        }
        if matches!(self.step, Step::Ready(_)) && key.mods.alt && !key.mods.cmd && !key.mods.ctrl {
            match key.key {
                Key::Down => {
                    self.shortcut_step_chat(1, tx);
                    return true;
                }
                Key::Up => {
                    self.shortcut_step_chat(-1, tx);
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn submit(&mut self) {
        if let Step::Password { edit, .. } = &mut self.step
            && !edit.text.is_empty()
        {
            let password = std::mem::take(&mut edit.text);
            self.send(Command::Password(password), Step::Checking);
        }
    }

    fn can_cancel(&self) -> bool {
        matches!(
            self.step,
            Step::Connecting | Step::Scan(_) | Step::Password { .. } | Step::Checking
        )
    }

    fn cancel(&mut self) {
        if self.can_cancel() {
            self.send(Command::Cancel, Step::Cancelling);
        }
    }

    fn logout(&mut self) {
        if matches!(self.step, Step::Ready(_)) {
            self.send(Command::Logout, Step::SigningOut);
        }
    }

    fn receive_with_focus(&mut self, event: Event, tx: &mut Tx) {
        self.transition(event, Some(tx));
        match self.step {
            Step::Password { .. } => tx.focus("password", true),
            Step::Cancelled | Step::SignedOut => tx.focus("Connect", true),
            Step::Error(_) => tx.focus("Try again", true),
            _ => {}
        }
    }

    #[cfg(test)]
    fn receive(&mut self, event: Event) {
        self.transition(event, None);
    }

    fn transition(&mut self, event: Event, tx: Option<&mut Tx>) {
        // In particular, a queued QR refresh must not repopulate a cancelled screen.
        self.step = match event {
            Event::Inbox(snapshot) => {
                if let (Step::Ready(inbox), Some(tx)) = (&mut self.step, tx) {
                    inbox.update(*snapshot, tx);
                    self.queue_photo_thumbnails();
                }
                return;
            }
            Event::Cancelled => Step::Cancelled,
            Event::SignedOut => Step::SignedOut,
            Event::Error(message) => Step::Error(message),
            // The worker is already idle if the prompt crossed a pending Cancel.
            Event::NeedsCredentials if matches!(self.step, Step::Cancelling) => Step::Cancelled,
            _ if !self.can_cancel() => return,
            Event::NeedsCredentials => Step::Error(
                "This build is not configured to connect. Use a configured TeleRush build.",
            ),
            Event::Connecting => Step::Connecting,
            Event::Qr(link) => match QrCode::new(link.as_bytes()) {
                Ok(code) if code.width() + 8 <= COMPACT_QR_SIZE => Step::Scan(code),
                _ => {
                    self.cancel();
                    return;
                }
            },
            Event::Password { invalid } => Step::Password {
                edit: Box::new(TextEdit::default().secure()),
                invalid,
            },
            Event::Ready => Step::Ready(Box::default()),
        };
    }
}

const COMPACT_QR_SIZE: usize = 192;
const QR_SIZE: usize = 252;

// A four-module white quiet zone and whole-point modules on both appearances.
// The login link never becomes text, a key, or an accessibility value.
fn qr(code: &QrCode, size: usize) -> El {
    let width = code.width();
    let unit = size / (width + 8);
    let inset = (size - width * unit) / 2;
    let mut shape = Shape::new();
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                let left = (inset + x * unit) as f32;
                let top = (inset + y * unit) as f32;
                shape = shape.rect([left, top, unit as f32, unit as f32], Color::BLACK);
            }
        }
    }
    canvas(shape)
        .size(size as f32, size as f32)
        .fill(Color::WHITE)
        .label("Telegram login QR code")
}

fn view(s: &Login, cx: &mut Cx<Login>) -> El {
    let dark = s.config.appearance.is_dark(cx.system_dark());
    let (paper, ink, muted, teal, surface, divider) = if dark {
        (0x151b1b, 0xf1f5f4, 0xb1bfbd, 0x71decb, 0x202827, 0x2d3836)
    } else {
        (0xffffff, 0x192322, 0x505d5c, 0x00695f, 0xf3f6f5, 0xd6dfdd)
    };
    let scale = cx.system_text_scale() * s.config.text_scale.factor();
    let compact = cx.window_size().1 < 600.0;
    let copy = |value: &'static str, size: f32, lh: f32, weight: f32, color| {
        text(value)
            .font(TextStyle::new(size * scale, weight).lh(lh * scale))
            .color(Color::srgb(color))
            .w_full()
            .wrap()
    };
    let help = |value| copy(value, 13.0, 18.0, 400.0, muted).key("help");
    let field = |edit: &TextEdit, key: &'static str, name: &'static str| {
        let input = text_input(edit, TextStyle::new(15.0 * scale, 400.0))
            .key(key)
            .label(name)
            .single_line()
            .w_full()
            .h(44.0 * scale.max(1.0))
            .px(12.0)
            .radius(8.0)
            .fill(Color::srgb(surface))
            .border(1.0, Color::srgb(muted))
            .focus_ring(2.0, 2.0, Color::srgb(teal))
            .focus_ring_always()
            .color(Color::srgb(ink));
        if edit.is_secure() {
            input.secure()
        } else {
            input
        }
    };
    let button =
        |name: &'static str, action: fn(&mut Login, &mut Tx), primary: bool, enabled: bool| {
            let (bg, fg) = match (primary, enabled) {
                (_, false) => (surface, muted),
                (true, true) => (teal, paper),
                (false, true) => (surface, teal),
            };
            let control = row()
                .key(name)
                .role("button")
                .label(name)
                .min_h(44.0)
                .px(20.0)
                .center()
                .radius(8.0)
                .fill(Color::srgb(bg))
                .focus_ring(2.0, 2.0, Color::srgb(teal))
                .child(super::label(name, 14.0 * scale, 600.0, fg));
            if enabled {
                control
                    .focusable(true)
                    .tab_always(true)
                    .press_on_return()
                    .hover(Color::srgb(fg).alpha(0.08))
                    .on_press(action)
            } else {
                control.border(1.0, Color::srgb(divider)).disabled(true)
            }
        };
    let (title, description) = match &s.step {
        Step::Start => (
            "Sign in to Telegram",
            "TeleRush is an unofficial client. Connecting uses internet data and may sync account updates, even before you open a chat.",
        ),
        Step::Connecting => (
            "Connecting…",
            "Checking for a saved session or a new QR code.",
        ),
        Step::Scan(_) => (
            "Scan with Telegram",
            "On your phone, open Telegram > Settings > Devices > Link Desktop Device. Scan the code below.",
        ),
        Step::Password { invalid: false, .. } => (
            "Two-step verification",
            "Enter the password you set for Telegram.",
        ),
        Step::Password { invalid: true, .. } => (
            "Two-step verification",
            "That password was incorrect. Please try again.",
        ),
        Step::Checking => (
            "Checking password…",
            "Waiting for Telegram to confirm your sign-in.",
        ),
        Step::Cancelling => ("Cancelling…", "Closing the connection."),
        Step::Cancelled => (
            "Disconnected on this Mac",
            "Cancelling doesn’t end a Telegram session. Check Settings > Devices in Telegram and end any session you don’t want to keep.",
        ),
        Step::Ready(inbox) => return inbox.view(cx, s.settings()),
        Step::SigningOut => (
            "Signing out…",
            "Keep TeleRush open while it signs you out on this Mac.",
        ),
        Step::SignedOut => (
            "Signed out on this Mac",
            "Signed out locally. Check Settings > Devices in Telegram and end any remaining session.",
        ),
        Step::Error(message) => ("Couldn’t complete the request", *message),
        Step::Stopped => (
            "Connection stopped",
            "Quit TeleRush and reopen it to try again. Check Devices in Telegram to manage active sessions.",
        ),
    };
    let brand = row()
        .key("brand")
        .center_y()
        .gap(10.0 * scale)
        .child(icons::render_brand_mark(28.0 * scale))
        .child(
            rich("TeleRush", vec![Span::new(4, 8).color(Color::srgb(teal))])
                .font(TextStyle::new(18.0 * scale, 600.0))
                .color(Color::srgb(ink)),
        );
    let mut panel = col()
        .w_full()
        .max_w(380.0)
        .gap(if compact { 10.0 } else { 16.0 })
        .child(brand)
        .child(copy(title, 23.0, 30.0, 650.0, ink))
        .child(copy(description, 15.0, 21.0, 400.0, ink).live_region(rune::LiveRegion::Polite));
    let mut actions = row().key("actions").w_full().gap(12.0).flex_wrap();
    match &s.step {
        Step::Start | Step::Cancelled | Step::SignedOut => {
            panel = panel.child(help(if matches!(s.step, Step::Start) {
                "Connect to resume a saved session or sign in with your phone."
            } else {
                "Connecting again will use internet data."
            }));
            actions = actions.child(button("Connect", |s, _| s.connect(), true, true));
        }
        Step::Scan(code) => {
            let size = if compact { COMPACT_QR_SIZE } else { QR_SIZE };
            panel = panel
                .child(row().key("qr").w_full().center().child(qr(code, size)))
                .child(help("Keep this code private. It refreshes automatically."));
        }
        Step::Password { edit, .. } => {
            panel = panel
                .child(copy("Telegram password", 14.0, 19.0, 600.0, ink).key("password-label"));
            panel = panel.child(
                field(edit, "password", "Telegram password")
                    .on_edit_opt(|s: &mut Login| match &mut s.step {
                        Step::Password { edit, .. } => Some(edit.as_mut()),
                        _ => None,
                    })
                    .on_submit(|s: &mut Login, _| s.submit()),
            );
            actions = actions.child(button(
                "Sign in",
                |s, _| s.submit(),
                true,
                !edit.text.is_empty(),
            ));
        }
        Step::Error(_) => {
            actions = actions.child(button("Try again", |s, _| s.connect(), true, true));
        }
        _ => {}
    }
    if s.can_cancel() {
        actions = actions.child(button("Cancel", |s, _| s.cancel(), false, true));
    }
    let appearance_button = row()
        .key("Appearance")
        .role("button")
        .label(s.config.appearance.label())
        .min_h(44.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .fill(Color::TRANSPARENT)
        .focus_ring(2.0, 2.0, Color::srgb(teal))
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .hover(Color::srgb(ink).alpha(0.06))
        .on_press(Login::cycle_appearance)
        .child(super::label(
            s.config.appearance.label(),
            13.0 * scale,
            400.0,
            muted,
        ));
    col()
        .key("auth")
        .w_full()
        .h_full()
        .fill(Color::srgb(paper))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .padding(if compact { 16.0 } else { 32.0 })
                        .center()
                        .child(panel.child(actions)),
                ),
        )
        .child(el().w_full().h(1.0).fill(Color::srgb(divider)))
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(6.0)
                .center_y()
                .child(appearance_button),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, KeyEvent, Runtime};
    use std::sync::mpsc::{TryRecvError, channel};

    #[test]
    fn auto_connect_starts_connecting_immediately() {
        let (tx, rx) = channel();
        let state = Login::new_auto_connect(tx);
        assert!(matches!(state.step, Step::Connecting));
        assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
    }

    #[test]
    fn shutdown_allows_cleanup_but_does_not_wait_forever() {
        let (tx, rx) = channel();
        let mut s = Login::new(tx);
        s.connect();
        s.receive(Event::Ready);
        s.logout();
        s.close();
        let worker = std::thread::spawn(move || {
            assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
            assert!(matches!(rx.try_recv(), Ok(Command::Logout)));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
        });
        assert!(finish_threads(
            worker,
            std::thread::spawn(|| {}),
            Duration::from_secs(2)
        ));

        let (release, blocked) = channel();
        let worker = std::thread::spawn(move || {
            let _ = blocked.recv();
        });
        assert!(!finish_threads(
            worker,
            std::thread::spawn(|| {}),
            Duration::ZERO
        ));
        release.send(()).unwrap();
    }

    fn frame(rt: &mut Runtime<Login>) {
        rt.frame(0.016);
        assert!(
            rt.key_warnings()
                .is_some_and(|warnings| warnings.is_empty())
        );
    }

    #[test]
    fn missing_credentials_is_an_informative_non_form_error() {
        let (tx, _rx) = channel();
        let mut s = Login::new(tx);
        s.connect();
        s.receive(Event::Connecting);
        s.receive(Event::NeedsCredentials);
        assert!(matches!(s.step, Step::Error(message) if message.contains("not configured")));
        let mut rt = Runtime::new(s, view, (480.0, 640.0), Env::new(false, 1.0));
        rt.enable_key_warnings();
        frame(&mut rt);
        let tree = rt.accessibility_tree();
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value().is_some_and(|v| v.contains("not configured")))
        );
        for forbidden in ["Configure API", "API ID", "API Hash", "Save & Connect"] {
            assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(forbidden)));
        }
    }

    #[test]
    fn consent_rotation_cancel_retry_and_close() {
        let (tx, rx) = channel();
        let mut s = Login::new(tx);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        s.connect();
        assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
        s.receive(Event::Error("Set api-id and api-hash in Keychain Access."));
        assert!(matches!(s.step, Step::Error(_)));
        s.connect();
        assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
        s.receive(Event::Connecting);
        s.receive(Event::Qr("tg://login?token=fakeA".into()));
        let Step::Scan(first) = &s.step else { panic!() };
        let pixels = first.to_colors();
        s.receive(Event::Qr("tg://login?token=fakeB".into()));
        assert!(matches!(&s.step, Step::Scan(next) if next.to_colors() != pixels));
        s.cancel();
        assert!(matches!(rx.try_recv(), Ok(Command::Cancel)));
        s.receive(Event::Qr("tg://login?token=late".into()));
        assert!(matches!(s.step, Step::Cancelling));
        s.receive(Event::Cancelled);
        assert!(matches!(s.step, Step::Cancelled));
        s.connect();
        assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
        s.receive(Event::Ready);
        assert!(matches!(s.step, Step::Ready(_)));
        s.close();
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
    }

    #[test]
    fn pointer_retry_cancel_race_reconnect_and_sign_out() {
        for dark in [false, true] {
            for size in [(420.0, 480.0), (480.0, 640.0)] {
                let (tx, rx) = channel();
                let mut rt = Runtime::new(Login::new(tx), view, size, Env::new(dark, 2.0));
                rt.enable_key_warnings();
                rt.click("Connect");
                assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
                rt.update(|s, _| {
                    s.receive(Event::Error("Set api-id and api-hash in Keychain Access."))
                });
                frame(&mut rt);
                rt.click("Try again");
                assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
                rt.update(|s, _| s.receive(Event::Qr("tg://login?token=mock".into())));
                frame(&mut rt);
                rt.click("Cancel");
                assert!(matches!(rx.try_recv(), Ok(Command::Cancel)));
                assert!(rt.find("qr").is_none());
                rt.update(|s, _| s.receive(Event::Ready));
                frame(&mut rt);
                assert!(matches!(rt.state.step, Step::Cancelling));
                rt.update(|s, _| s.receive(Event::Cancelled));
                frame(&mut rt);
                assert!(matches!(rt.state.step, Step::Cancelled));
                assert!(rt.accessibility_tree().nodes.iter().any(|(_, node)| {
                    node.value()
                        .is_some_and(|v| v.contains("Check Settings > Devices in Telegram"))
                }));
                rt.click("Connect");
                assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
                rt.update(|s, _| s.receive(Event::Password { invalid: false }));
                frame(&mut rt);
                assert!(rt.find("password-label").is_some());
                rt.click("Sign in");
                assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
                rt.click("password");
                rt.key(KeyEvent::from(Key::Text("mock".into())));
                frame(&mut rt);
                rt.click("Sign in");
                assert!(matches!(rx.try_recv(), Ok(Command::Password(p)) if p == "mock"));
                rt.update(|s, _| s.receive(Event::Ready));
                frame(&mut rt);
                rt.click("Account");
                rt.click("Log out");
                assert!(matches!(rx.try_recv(), Ok(Command::Logout)));
                assert!(matches!(rt.state.step, Step::SigningOut));
                rt.update(|s, _| s.receive(Event::SignedOut));
                frame(&mut rt);
                assert!(matches!(rt.state.step, Step::SignedOut));
            }
        }
    }

    #[test]
    fn synthetic_keyboard_sign_in_and_local_logout() {
        for dark in [false, true] {
            let (tx, rx) = channel();
            let mut rt = Runtime::new(Login::new(tx), view, (480.0, 640.0), Env::new(dark, 2.0));
            rt.enable_key_warnings();
            frame(&mut rt);
            rt.update(|_, tx| tx.focus("Connect", true));
            frame(&mut rt);
            rt.key(KeyEvent::from(Key::Enter));
            frame(&mut rt);
            assert!(matches!(rx.try_recv(), Ok(Command::Connect)));
            rt.update(|s, _| s.receive(Event::Qr("tg://login?token=mockQR".into())));
            frame(&mut rt);
            assert!(matches!(rt.state.step, Step::Scan(_)));
            for (_, node) in rt.accessibility_tree().nodes {
                for value in [node.label(), node.value()].into_iter().flatten() {
                    assert!(!value.contains("mockQR"));
                }
            }
            for invalid in [false, true] {
                rt.update(|s, tx| {
                    s.receive(Event::Password { invalid });
                    tx.focus("password", true);
                });
                frame(&mut rt);
                assert!(
                    matches!(&rt.state.step, Step::Password { edit, .. } if edit.is_secure() && edit.text.is_empty())
                );
                rt.key(KeyEvent::from(Key::Text("sample-input".into())));
                frame(&mut rt);
                let tree = rt.accessibility_tree();
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, n)| n.label() == Some("Telegram password"))
                );
                for (_, n) in &tree.nodes {
                    for value in [n.value(), n.label()].into_iter().flatten() {
                        assert!(!value.contains("sample-input"));
                    }
                }
                rt.key(KeyEvent::from(Key::Enter));
                frame(&mut rt);
                assert!(matches!(rx.try_recv(), Ok(Command::Password(p)) if p == "sample-input"));
                assert!(matches!(rt.state.step, Step::Checking));
            }
            rt.update(|s, tx| {
                s.receive(Event::Ready);
                tx.focus("Account", true);
            });
            frame(&mut rt);
            rt.key(KeyEvent::from(Key::Enter));
            frame(&mut rt);
            rt.update(|_, tx| tx.focus("Log out", true));
            frame(&mut rt);
            rt.key(KeyEvent::from(Key::Enter));
            frame(&mut rt);
            assert!(matches!(rx.try_recv(), Ok(Command::Logout)));
            assert!(matches!(rt.state.step, Step::SigningOut));
            rt.update(|s, _| s.receive(Event::SignedOut));
            frame(&mut rt);
            assert!(matches!(rt.state.step, Step::SignedOut));
            assert!(rt.accessibility_tree().nodes.iter().any(|(_, n)| {
                n.value() == Some("Signed out locally. Check Settings > Devices in Telegram and end any remaining session.")
            }));
        }
    }

    #[test]
    fn appearance_toggle_preserves_password_step_and_focus() {
        let (tx, _rx) = channel();
        let mut rt = Runtime::new(Login::new(tx), view, (480.0, 640.0), Env::new(false, 1.0));
        rt.enable_key_warnings();
        rt.click("Connect");
        rt.update(|s, _| s.receive(Event::Password { invalid: false }));
        frame(&mut rt);
        rt.click("password");
        rt.key(KeyEvent::from(Key::Text("secret".into())));
        frame(&mut rt);
        assert_eq!(rt.state.config.appearance, Appearance::System);
        for expected in [Appearance::Light, Appearance::Dark, Appearance::System] {
            rt.click("Appearance");
            frame(&mut rt);
            assert_eq!(rt.state.config.appearance, expected);
            assert!(matches!(&rt.state.step, Step::Password { edit, .. } if edit.text == "secret"));
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes.iter().any(|(id, node)| {
                    *id == tree.focus && node.label() == Some(expected.label())
                })
            );
        }
    }
}
