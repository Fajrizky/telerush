use super::*;

fn auth(name: &str) -> Value {
    json!({"@type":"updateAuthorizationState","authorization_state":{"@type":name}})
}

fn start() -> State {
    let mut state = State::new(json!({"@type":"setTdlibParameters"}));
    assert!(matches!(
        state.update(&auth("authorizationStateWaitTdlibParameters")),
        Ok(Action::Send(v)) if v["@type"] == "setTdlibParameters"
    ));
    state
}

#[test]
fn disconnect_drains_only_in_flight_logout_with_original_deadline() {
    let (tx, inbox) = mpsc::channel();
    drop(tx);
    let mut state = start();
    assert!(matches!(
        state.poll(&inbox, || unreachable!()),
        Ok(Action::Finish(Event::Cancelled))
    ));
    let mut state = start();
    assert!(state.update(&auth("authorizationStateReady")).is_ok());
    assert!(matches!(state.command(Command::Logout), Action::Send(_)));
    let deadline = state.deadline;
    assert!(deadline.is_some());
    let mut received = false;
    assert!(matches!(
        state.poll(&inbox, || {
            received = true;
            Ok(None)
        }),
        Ok(Action::Ignore)
    ));
    assert!(received);
    assert!(matches!(
        state.poll(&inbox, || Ok(Some(json!({"@type":"ok","@extra":"logout"})))),
        Ok(Action::Ignore)
    ));
    assert_eq!(state.deadline, deadline);
    assert!(matches!(
        state.poll(&inbox, || Ok(Some(auth("authorizationStateClosed")))),
        Ok(Action::Finish(Event::SignedOut))
    ));
}

#[test]
fn credential_format() {
    let hash = "aB09".repeat(8);
    assert!(validate_credentials(" 2147483647\n", &format!(" {hash} ")).is_ok());
    for id in ["", "0", "-1", "+1", "１２", "1 2", "2147483648"] {
        assert!(validate_credentials(id, &hash).is_err());
    }
    for bad in ["a".repeat(31), "a".repeat(33), "g".repeat(32)] {
        assert!(validate_credentials("1", &bad).is_err());
    }
}

#[test]
fn save_before_connect_and_stop_on_invalid_denied_or_cancelled() {
    for case in ["invalid", "denied", "cancel", "success"] {
        let (tx, inbox) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let hash = "a".repeat(32);
        let id = if case == "invalid" { "+1" } else { " 1 " };
        let command = Command::SaveAndConnect {
            id: id.into(),
            hash: format!(" {hash} "),
        };
        std::thread::scope(|scope| {
            let writes = std::cell::Cell::new(0);
            let cancel = std::cell::Cell::new((case == "cancel").then(|| tx.clone()));
            let write = |account: &str, bytes: &[u8]| {
                assert_eq!(account, "api-credentials");
                assert!(bytes == format!("1:{hash}").as_bytes());
                writes.set(writes.get() + 1);
                match case {
                    "denied" => Err("denied"),
                    "cancel" => cancel
                        .take()
                        .unwrap()
                        .send(Command::Cancel)
                        .map_err(|_| FAILED),
                    "success" => Ok(()),
                    _ => unreachable!(),
                }
            };
            scope.spawn(move || {
                assert!(tx.send(command).is_ok());
                assert!(matches!(rx.recv(), Ok(Event::Connecting)));
                match case {
                    "invalid" => assert!(matches!(rx.recv(), Ok(Event::Error(_)))),
                    "denied" => assert!(matches!(rx.recv(), Ok(Event::Error("denied")))),
                    "cancel" => assert!(matches!(rx.recv(), Ok(Event::Cancelled))),
                    _ => assert!(matches!(rx.recv(), Ok(Event::Ready))),
                }
            });
            worker(
                inbox,
                events,
                |_| unreachable!(),
                write,
                |_| Ok(()),
                |_, _, api| {
                    assert_eq!(case, "success");
                    assert_eq!(writes.get(), 1);
                    assert!(api.0 == 1 && api.1 == hash);
                    Ok(Event::Ready)
                },
            );
            assert_eq!(writes.get(), usize::from(case != "invalid"));
        });
    }
}

#[test]
fn requires_connect_and_retries_after_failure() {
    let (tx, inbox) = mpsc::channel();
    let (events, rx) = mpsc::channel();
    for command in [
        Command::Logout,
        Command::Cancel,
        Command::Password(String::new()),
    ] {
        assert!(tx.send(command).is_ok());
    }
    let handle = std::thread::spawn(move || {
        let mut attempts = 0;
        let read = |account: &str| {
            assert_eq!(account, "api-credentials");
            Ok(Some(format!("1:{}", "a".repeat(32)).into_bytes()))
        };
        worker(
            inbox,
            events,
            read,
            |_, _| unreachable!(),
            |_| Ok(()),
            |_, _, _| {
                attempts += 1;
                Err(FAILED)
            },
        );
        attempts
    });
    for _ in 0..2 {
        assert!(tx.send(Command::Connect).is_ok());
        assert!(matches!(rx.recv(), Ok(Event::Connecting)));
        assert!(matches!(rx.recv(), Ok(Event::Error(FAILED))));
    }
    drop(tx);
    assert_eq!(handle.join().unwrap(), 2);
}

#[test]
fn cleanup_runs_only_after_confirmed_signed_out_and_can_fail() {
    for (connect_result, delete_result, expected) in [
        (Ok(Event::SignedOut), Ok(()), Event::SignedOut),
        (
            Ok(Event::SignedOut),
            Err("denied"),
            Event::Error(CLEANUP_FAILED),
        ),
        (Err(LOGOUT_FAILED), Ok(()), Event::Error(LOGOUT_FAILED)),
    ] {
        let (tx, inbox) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let deleted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let marker = deleted.clone();
        let result = std::cell::RefCell::new(Some(connect_result));
        let cleanup_result = delete_result;
        let handle = std::thread::spawn(move || {
            worker(
                inbox,
                events,
                |_| Ok(Some(format!("1:{}", "a".repeat(32)).into_bytes())),
                |_, _| unreachable!(),
                move |account| {
                    assert_eq!(account, "database-key");
                    marker.store(true, std::sync::atomic::Ordering::SeqCst);
                    cleanup_result
                },
                move |_, _, _| result.borrow_mut().take().unwrap(),
            )
        });
        tx.send(Command::Connect).unwrap();
        assert!(matches!(rx.recv(), Ok(Event::Connecting)));
        assert!(
            matches!(rx.recv(), Ok(ref event) if std::mem::discriminant(event) == std::mem::discriminant(&expected))
        );
        assert_eq!(
            deleted.load(std::sync::atomic::Ordering::SeqCst),
            !matches!(expected, Event::Error(LOGOUT_FAILED))
        );
        drop(tx);
        handle.join().unwrap();
    }
}

#[test]
fn distinguish_missing_from_denied() {
    for denied in [false, true] {
        let (tx, inbox) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            worker(
                inbox,
                events,
                |_| if denied { Err("denied") } else { Ok(None) },
                |_, _| unreachable!(),
                |_| Ok(()),
                |_, _, _| unreachable!(),
            );
        });
        assert!(tx.send(Command::Connect).is_ok());
        assert!(matches!(rx.recv(), Ok(Event::Connecting)));
        if denied {
            assert!(matches!(rx.recv(), Ok(Event::Error("denied"))));
        } else {
            assert!(
                matches!(rx.recv(), Ok(Event::Error(message)) if message.contains("not configured"))
            );
        }
        drop(tx);
        handle.join().unwrap();
    }
}

#[test]
fn disconnected_window_does_not_start_a_session() {
    let (tx, inbox) = mpsc::channel();
    let (events, rx) = mpsc::channel();
    drop(rx);
    assert!(tx.send(Command::Connect).is_ok());
    drop(tx);
    worker(
        inbox,
        events,
        |_| unreachable!(),
        |_, _| unreachable!(),
        |_| Ok(()),
        |_, _, _| unreachable!(),
    );
}

#[test]
fn rotating_qr_and_two_factor() {
    let mut state = start();
    assert!(matches!(
        state.update(&auth("authorizationStateWaitPhoneNumber")),
        Ok(Action::Send(v)) if v["@type"] == "requestQrCodeAuthentication"
    ));
    for token in ["first", "next-_"] {
        let link = format!("tg://login?token={token}");
        let mut qr = auth("authorizationStateWaitOtherDeviceConfirmation");
        qr["authorization_state"]["link"] = json!(link);
        assert!(matches!(state.update(&qr), Ok(Action::Notify(Event::Qr(s))) if s == link));
    }
    assert!(matches!(
        state.update(&auth("authorizationStateWaitPassword")),
        Ok(Action::Notify(Event::Password { invalid: false }))
    ));
    let submit = |state: &mut State| {
        assert!(
            matches!(state.command(Command::Password("synthetic".into())),
            Action::Send(v) if v["@type"] == "checkAuthenticationPassword")
        );
        assert!(matches!(
            state.command(Command::Password(String::new())),
            Action::Ignore
        ));
    };
    submit(&mut state);
    assert!(matches!(
        state.update(&json!({
            "@type":"error","@extra":"password","message":"PASSWORD_HASH_INVALID"
        })),
        Ok(Action::Notify(Event::Password { invalid: true }))
    ));
    submit(&mut state);
    assert!(matches!(
        state.update(&json!({"@type":"ok","@extra":"password"})),
        Ok(Action::Ignore)
    ));
    assert!(matches!(
        state.update(&auth("authorizationStateReady")),
        Ok(Action::Notify(Event::Ready))
    ));
}

#[test]
fn cancel_does_not_revoke() {
    let mut state = start();
    assert!(matches!(state.command(Command::Logout), Action::Ignore));
    assert!(matches!(
        state.command(Command::Cancel),
        Action::Finish(Event::Cancelled)
    ));
}

#[test]
fn restored_session_requires_logout_ack_and_closed() {
    for confirmed in [false, true] {
        let mut state = start();
        assert!(matches!(
            state.update(&auth("authorizationStateReady")),
            Ok(Action::Notify(Event::Ready))
        ));
        assert!(
            matches!(state.command(Command::Logout), Action::Send(v) if v["@type"] == "logOut")
        );
        assert!(matches!(
            state.update(&auth("authorizationStateLoggingOut")),
            Ok(Action::Ignore)
        ));
        let tag = if confirmed { "logout" } else { "params" };
        assert!(matches!(
            state.update(&json!({"@type":"ok","@extra":tag})),
            Ok(Action::Ignore)
        ));
        let result = state.update(&auth("authorizationStateClosed"));
        if confirmed {
            assert!(matches!(result, Ok(Action::Finish(Event::SignedOut))));
        } else {
            assert!(matches!(result, Err(LOGOUT_FAILED)));
        }
    }
}

#[test]
fn ignore_unrelated_updates_and_redact_errors() {
    let mut state = start();
    assert!(matches!(
        state.update(&json!({"@type":"updateNewMessage"})),
        Ok(Action::Ignore)
    ));
    assert!(matches!(
        state.update(&json!({"@type":"error","message":"untrusted"})),
        Err(FAILED)
    ));
    assert!(matches!(
        state.update(&auth("authorizationStateWaitEmailCode")),
        Err(UNSUPPORTED)
    ));
    let mut qr = auth("authorizationStateWaitOtherDeviceConfirmation");
    qr["authorization_state"]["link"] = json!("https://example.invalid");
    assert!(matches!(state.update(&qr), Err(FAILED)));
}

#[test]
fn inbox_needs_authorization_and_late_replies_do_not_break_logout() {
    let mut state = start();
    state.command(Command::Messaging(Request::MoreChats));
    assert!(state.engine.take_requests().is_empty());
    assert!(matches!(
        state.update(&auth("authorizationStateReady")),
        Ok(Action::Notify(Event::Ready))
    ));
    let initial = state.engine.take_requests();
    assert!(initial.iter().any(|v| v["@type"] == "loadChats"));
    for request in initial {
        assert!(
            request["@extra"]
                .as_str()
                .is_some_and(|tag| tag.starts_with("msg:"))
        );
    }
    let late = json!({"@type":"error","code":400,"@extra":"msg:unknown"});
    assert!(matches!(state.update(&late), Ok(Action::Ignore)));
    assert!(matches!(state.command(Command::Logout), Action::Send(_)));
    state.command(Command::Messaging(Request::MoreChats));
    assert!(state.engine.take_requests().is_empty());
    assert!(matches!(state.update(&late), Ok(Action::Ignore)));
    assert!(matches!(
        state.update(&json!({"@type":"error","@extra":"logout"})),
        Err(LOGOUT_FAILED)
    ));
}

#[test]
fn restored_session_routes_real_time_updates_and_send_replies_to_the_same_inbox() {
    let mut state = start();
    let chat = 42;
    let open = || Command::Messaging(Request::Open(chat));
    state.command(open());
    assert!(state.engine.take_requests().is_empty());
    let position = json!({"list":{"@type":"chatListMain"},"order":"9007199254740993"});
    let metadata = json!({
        "@type":"updateNewChat",
        "chat":{
            "@type":"chat","id":chat,"title":"Fixture",
            "type":{"@type":"chatTypePrivate","user_id":chat},
            "permissions":{"can_send_basic_messages":true},
            "positions":[position],"unread_count":1
        }
    });
    state.update(&metadata).unwrap();
    assert!(state.engine.take_requests().is_empty());
    assert!(matches!(
        state.update(&auth("authorizationStateReady")),
        Ok(Action::Notify(Event::Ready))
    ));
    state.command(open());
    let calls = state.engine.take_requests();
    let history = calls
        .iter()
        .find(|v| v["@type"] == "getChatHistory")
        .unwrap();
    assert_eq!(history["chat_id"], chat);
    let message = |id, text: &str, outgoing| {
        json!({
            "@type":"message","chat_id":chat,"id":id,"date":1,
            "is_outgoing":outgoing,"sender_id":{"@type":"messageSenderUser","user_id":chat},
            "content":{"@type":"messageText","text":{"@type":"formattedText","text":text}}
        })
    };
    state
        .update(&json!({
            "@type":"messages","@extra":history["@extra"],"total_count":1,
            "messages":[message(1048576,"First",false)]
        }))
        .unwrap();
    let incoming = json!({
        "@type":"updateNewMessage","message":message(2097152,"Second",false)
    });
    state.update(&incoming).unwrap();
    state.update(&incoming).unwrap();
    state.command(Command::Messaging(Request::Send {
        chat,
        text: "Third".into(),
    }));
    let calls = state.engine.take_requests();
    let mut sends = calls.iter().filter(|v| v["@type"] == "sendMessage");
    let send = sends.next().unwrap();
    assert!(sends.next().is_none());
    assert_eq!(send["chat_id"], chat);
    assert_eq!(send["input_message_content"]["text"]["text"], "Third");
    let mut sent = message(3145728, "Third", true);
    sent["@extra"] = send["@extra"].clone();
    state.update(&sent).unwrap();
    state.engine.tick();
    let inbox = state.engine.snapshot().unwrap();
    assert_eq!(inbox.active, Some(chat));
    assert_eq!(
        inbox
            .messages
            .iter()
            .map(|m| m.text.as_ref())
            .collect::<Vec<_>>(),
        ["First", "Second", "Third"]
    );
}
