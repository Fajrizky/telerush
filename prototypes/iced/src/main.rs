mod history;
#[path = "../../../native/tdlib/probe.rs"]
mod probe;

use history::History;
use iced::widget::{
    Id, Space, button, column, container, operation, row, scrollable, text, text_input,
};
use iced::{Color, Element, Fill, Task, color};
use telerush_fixtures::{CHAT_COUNT, chat_title};

fn main() -> iced::Result {
    probe::before_gui();
    iced::application(App::new, App::update, App::view)
        .title("TeleRush · Iced")
        .theme(iced::Theme::Light)
        .window(iced::window::Settings {
            size: iced::Size::new(1000., 700.),
            min_size: Some(iced::Size::new(740., 480.)),
            ..Default::default()
        })
        .run()
}

const INK: Color = color!(0x173f40);
const TEAL: Color = color!(0x006e64);
const MIST: Color = color!(0xf1f6f4);
const MINT: Color = color!(0xc6f3df);
const ROW: f32 = 46.;
const THREAD: &str = "history";

struct App {
    history: Option<History>,
    visible: std::ops::Range<usize>,
}

#[derive(Clone, Debug)]
enum Message {
    List(scrollable::Viewport),
    Open(usize),
    Page(usize),
    Draft(String),
    Send,
}

impl App {
    fn new() -> Self {
        Self {
            history: (!std::env::args_os().any(|arg| arg == "--empty")).then(History::default),
            visible: 0..80,
        }
    }

    fn update(&mut self, event: Message) -> Task<Message> {
        let Some(history) = &mut self.history else {
            return Task::none();
        };
        match event {
            Message::List(view) => {
                let top = (view.absolute_offset().y / ROW) as usize;
                let count = (view.bounds().height / ROW).ceil() as usize;
                self.visible = top.saturating_sub(12)..(top + count + 12).min(CHAT_COUNT);
                return Task::none();
            }
            Message::Open(chat) => history.open(chat),
            Message::Page(page) => history.page = page,
            Message::Draft(value) => {
                history.draft = value;
                return Task::none();
            }
            Message::Send => history.send(),
        }
        operation::snap_to(Id::new(THREAD), scrollable::RelativeOffset::START)
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(history) = &self.history else {
            return Space::new().width(Fill).height(Fill).into();
        };
        let mut chats = column![Space::new().height(ROW * self.visible.start as f32)];
        for chat in self.visible.clone() {
            let selected = chat == history.chat;
            chats = chats.push(
                button(text(chat_title(chat)).size(15))
                    .padding([12, 18])
                    .width(Fill)
                    .height(ROW)
                    .style(move |_, status| button::Style {
                        background: Some(
                            if selected {
                                MINT
                            } else if matches!(status, button::Status::Hovered) {
                                MIST
                            } else {
                                Color::WHITE
                            }
                            .into(),
                        ),
                        text_color: if selected { TEAL } else { INK },
                        ..Default::default()
                    })
                    .on_press(Message::Open(chat)),
            );
        }
        let chats = chats.push(Space::new().height(ROW * (CHAT_COUNT - self.visible.end) as f32));
        let sidebar = column![
            container(
                column![
                    text("TeleRush").size(25).color(TEAL),
                    text("1,000 chats   ·   Offline demo").size(12).color(INK)
                ]
                .spacing(3)
            )
            .padding(18),
            scrollable(chats).height(Fill).on_scroll(Message::List)
        ]
        .width(215);

        let range = history.range();
        let header = row![
            column![
                text(chat_title(history.chat)).size(22).color(INK),
                text(format!(
                    "{}–{} of {}",
                    range.start + 1,
                    range.end,
                    history.total()
                ))
                .size(13)
                .color(TEAL),
            ]
            .spacing(4)
            .width(Fill),
            button("Older")
                .style(button::text)
                .on_press_maybe((range.start > 0).then_some(Message::Page(history.page + 1))),
            button("Newer")
                .style(button::text)
                .on_press_maybe(history.page.checked_sub(1).map(Message::Page)),
            button("Latest")
                .style(button::secondary)
                .on_press(Message::Page(0)),
        ]
        .spacing(6)
        .align_y(iced::Center);
        let mut messages = column![].spacing(7).padding(12).width(Fill);
        for (sent, body) in history.rows() {
            let bubble = container(
                text(body)
                    .size(15)
                    .shaping(text::Shaping::Advanced)
                    .color(INK),
            )
            .max_width(490)
            .padding([10, 14])
            .style(move |_| container::Style {
                background: Some(if sent { MINT } else { Color::WHITE }.into()),
                border: iced::border::rounded(14),
                ..Default::default()
            });
            messages = messages.push(container(bubble).width(Fill).align_x(if sent {
                iced::Right
            } else {
                iced::Left
            }));
        }
        let thread = scrollable(messages)
            .anchor_bottom()
            .id(Id::new(THREAD))
            .height(Fill)
            .width(Fill);
        let send = (!history.draft.trim().is_empty()).then_some(Message::Send);
        let composer = row![
            text_input("Write a local message…", &history.draft)
                .on_input(Message::Draft)
                .on_submit_maybe(send.clone())
                .padding(12),
            button("Send")
                .padding([12, 20])
                .on_press_maybe(send)
                .style(|theme, status| {
                    let mut style = button::primary(theme, status);
                    if !matches!(status, button::Status::Disabled) {
                        style.background = Some(
                            if matches!(status, button::Status::Hovered) {
                                INK
                            } else {
                                TEAL
                            }
                            .into(),
                        );
                        style.text_color = Color::WHITE;
                    }
                    style
                }),
        ]
        .spacing(10);
        let conversation = container(column![header, thread, composer].spacing(14))
            .width(Fill)
            .height(Fill)
            .padding(18)
            .style(|_| container::background(MIST));
        row![sidebar, conversation].into()
    }
}
