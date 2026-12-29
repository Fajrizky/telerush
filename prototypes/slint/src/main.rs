mod history;
#[path = "../../../native/tdlib/probe.rs"]
mod probe;

use history::History;
use slint::{ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};
use telerush_fixtures::{chat_title, CHAT_COUNT};

slint::slint! {
    import { Button, LineEdit, ListView, ScrollView } from "std-widgets.slint";

    export component EmptyWindow inherits Window {
        title: "TeleRush · Slint";
        preferred-width: 1000px;
        preferred-height: 700px;
        background: #f3f5f8;
    }

    export struct Row {
        body: string,
        mine: bool,
    }

    export component Demo inherits Window {
        title: "TeleRush · Slint";
        preferred-width: 1000px;
        preferred-height: 700px;
        min-width: 760px;
        min-height: 480px;
        background: #f3f5f8;
        default-font-size: 14px;

        in property <[string]> chats;
        in property <[Row]> rows;
        in property <int> active;
        in property <string> range-label;
        in property <bool> has-older;
        in property <bool> has-newer;
        callback open-chat(int);
        callback page(bool);
        callback send(string) -> bool;

        public function position(at-end: bool) {
            stream.content-y = at-end ? min(0px, stream.visible-height - stream.content-height) : 0px;
        }
        function submit() {
            if (root.send(composer.text)) {
                composer.text = "";
                composer.focus();
            }
        }

        HorizontalLayout {
            Rectangle {
                width: 218px;
                background: #142c3c;
                VerticalLayout {
                    Rectangle {
                        height: 72px;
                        HorizontalLayout {
                            padding-left: 20px;
                            padding-right: 16px;
                            Text { text: "TeleRush"; font-size: 23px; font-weight: 700; color: white; }
                            Text { text: "LOCAL"; font-size: 11px; letter-spacing: 1px; color: #80e2cd; horizontal-alignment: right; }
                        }
                    }
                    ListView {
                        for label[i] in root.chats: Rectangle {
                            height: 48px;
                            background: i == root.active ? #225261 : hit.has-hover ? #1b4052 : transparent;
                            Rectangle {
                                width: 4px;
                                background: i == root.active ? #80e2cd : transparent;
                            }
                            Text {
                                x: 20px;
                                text: label;
                                color: i == root.active ? white : #c3d4df;
                                font-weight: i == root.active ? 700 : 400;
                            }
                            hit := TouchArea {
                                mouse-cursor: pointer;
                                clicked => {
                                    if (root.active != i) { composer.text = ""; }
                                    root.open-chat(i);
                                }
                            }
                        }
                    }
                }
            }
            VerticalLayout {
                Rectangle {
                    height: 72px;
                    background: white;
                    HorizontalLayout {
                        padding: 16px;
                        spacing: 8px;
                        VerticalLayout {
                            Text { text: root.chats[root.active]; color: #142c3c; font-size: 18px; font-weight: 700; }
                            Text { text: root.range-label; color: #54697a; font-size: 12px; }
                        }
                        Button { text: "Older"; enabled: root.has-older; clicked => { root.page(true); } }
                        Button { text: "Newer"; enabled: root.has-newer; clicked => { root.page(false); } }
                    }
                }
                stream := ScrollView {
                    content-width: self.visible-width;
                    VerticalLayout {
                        padding: 16px;
                        spacing: 8px;
                        for row in root.rows: HorizontalLayout {
                            Rectangle { min-width: row.mine ? 48px : 0px; horizontal-stretch: row.mine ? 1 : 0; }
                            Rectangle {
                                background: row.mine ? #bceee0 : white;
                                border-radius: 12px;
                                HorizontalLayout {
                                    padding: 12px;
                                    Text {
                                        text: row.body;
                                        color: #142c3c;
                                        wrap: word-wrap;
                                    }
                                }
                            }
                            Rectangle { min-width: row.mine ? 0px : 48px; horizontal-stretch: row.mine ? 0 : 1; }
                        }
                    }
                }
                Rectangle {
                    height: 70px;
                    background: white;
                    HorizontalLayout {
                        padding: 16px;
                        spacing: 12px;
                        composer := LineEdit {
                            placeholder-text: "Write a local message";
                            accepted => { root.submit(); }
                        }
                        Button {
                            text: "Send";
                            primary: true;
                            enabled: composer.text != "";
                            clicked => { root.submit(); }
                        }
                    }
                }
            }
        }
    }
}

fn model<T: Clone + 'static>(values: impl Iterator<Item = T>) -> ModelRc<T> {
    Rc::new(VecModel::from(values.collect::<Vec<_>>())).into()
}

fn refresh(ui: &Demo, history: &History, at_end: bool) {
    ui.set_active(history.chat as i32);
    ui.set_has_older(history.start() > 0);
    ui.set_has_newer(history.back > 0);
    ui.set_range_label(
        format!(
            "{}–{} of {}",
            history.start() + 1,
            history.total() - history.back,
            history.total()
        )
        .into(),
    );
    ui.set_rows(model(history.rows().map(|(body, mine)| Row {
        body: body.into(),
        mine,
    })));
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_position(at_end);
        }
    });
}

fn run_demo() -> Result<(), slint::PlatformError> {
    let ui = Demo::new()?;
    let state = Rc::new(RefCell::new(History::default()));
    ui.set_chats(model((0..CHAT_COUNT).map(|i| chat_title(i).into())));
    refresh(&ui, &state.borrow(), true);

    let history = state.clone();
    let weak = ui.as_weak();
    ui.on_open_chat(move |chat| {
        let mut h = history.borrow_mut();
        h.open(chat as usize);
        refresh(&weak.unwrap(), &h, true);
    });
    let history = state.clone();
    let weak = ui.as_weak();
    ui.on_page(move |older| {
        let mut h = history.borrow_mut();
        if older {
            h.older();
        } else {
            h.newer();
        }
        refresh(&weak.unwrap(), &h, older);
    });
    let weak = ui.as_weak();
    ui.on_send(move |text| {
        let mut h = state.borrow_mut();
        let sent = h.append(&text);
        if sent {
            refresh(&weak.unwrap(), &h, true);
        }
        sent
    });
    ui.run()
}

fn main() -> Result<(), slint::PlatformError> {
    probe::before_gui();
    if std::env::args_os().skip(1).any(|arg| arg == "--empty") {
        return EmptyWindow::new()?.run();
    }
    run_demo()
}
