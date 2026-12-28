//! Plugbay v2. One view model for physical and simulated devices.
use crate::{
    design_tokens::*,
    settings::Settings,
    theme::{Mode, Theme},
};
use chrono::{Datelike, Local};
use iced::{
    Alignment::Center,
    Color, Element, Font,
    Length::{Fill, FillPortion},
    Size, Subscription, Task, Theme as IcedTheme,
    font::Weight,
    keyboard,
    widget::{button, column, container, row, scrollable, space, text, text_input},
    window,
};
use plugbay_bt::{Action, Controller, PLATFORM};
use plugbay_core::{
    ActivityEvent, Command, Connection, DeviceId, DeviceModel as Model, DeviceState, Equalizer,
    NoiseControlMode as Noise, Snapshot, now,
};
use std::time::Duration;
macro_rules! icon {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/",
            $name,
            ".svg"
        )) as &'static [u8]
    };
}
mod widgets;
use widgets::*;
mod pages;
mod visuals;
use visuals::{Finish, Visuals};
type View = Element<'static, Message>;
#[derive(Debug, Clone, Copy, PartialEq)]
enum Page {
    Overview,
    Devices,
    Activity,
    Settings,
    Details,
    Add,
}
#[derive(Debug, Clone)]
enum Message {
    Loaded(Result<iced_runtime::image::Allocation, iced_runtime::image::Error>),
    Frame(iced::time::Instant),
    Finish(DeviceId, Finish),
    Motion,
    Replay(DeviceId),
    Sync(DeviceId),
    Notify(DeviceId),
    Go(Page),
    Select(DeviceId),
    Do(Action),
    Filter(u8),
    Theme,
    Sidebar,
    Demo,
    ResetDemo,
    Poll,
    Refresh,
    Changed(u64),
    Width(f32),
    Search(String),
    Find,
    Back,
}
struct App {
    visuals: Visuals,
    hub: Controller,
    state: Snapshot,
    demo: bool,
    generation: u64,
    theme: Theme,
    collapsed: bool,
    width: f32,
    page: Page,
    selected: Option<DeviceId>,
    query: String,
    filter: u8,
    poll: bool,
    notice: Option<String>,
}
pub fn run(demo: bool) -> Result<(), String> {
    iced::application(move || App::new(demo), App::update, App::view)
        .title(|a: &App| {
            if a.demo {
                "Plugbay · Режим эмулятора".to_string()
            } else {
                "Plugbay".to_string()
            }
        })
        .theme(|a: &App| match a.theme.mode {
            Mode::Dark => IcedTheme::Dark,
            Mode::Light => IcedTheme::Light,
        })
        .font(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf").as_slice())
        .default_font(Font::with_name(INTER))
        .window(window::Settings {
            size: Size::new(WIDTH, HEIGHT),
            min_size: Some(Size::new(640., 520.)),
            ..Default::default()
        })
        .subscription(App::subscription)
        .run()
        .map_err(|e| e.to_string())
}
fn watch(d: &DeviceState) -> bool {
    d.model == Model::CmfWatch2Pro
}
fn connected(d: &DeviceState) -> bool {
    d.connection == Connection::Connected
}
fn cmd(d: &DeviceState, op: Command) -> Message {
    Message::Do(Action::Request(d.id.clone(), op))
}
fn select(d: &DeviceState) -> Message {
    Message::Select(d.id.clone())
}
fn percent(value: Option<u8>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n}%"))
}
fn transport(d: &DeviceState) -> &'static str {
    match d.model {
        Model::CmfWatch2Pro => "BLE  ·  GATT FFF0",
        Model::CmfBuds2Pro => "RFCOMM  ·  SDP B172",
        _ => "RFCOMM  ·  Канал 16",
    }
}
fn when(t: u64) -> String {
    chrono::DateTime::from_timestamp(t as i64, 0).map_or_else(
        || "—".into(),
        |d| d.with_timezone(&Local).format("%H:%M").to_string(),
    )
}
fn day() -> String {
    let t = Local::now();
    let name = [
        "Понедельник",
        "Вторник",
        "Среда",
        "Четверг",
        "Пятница",
        "Суббота",
        "Воскресенье",
    ][t.weekday().num_days_from_monday() as usize];
    let month = [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ][t.month0() as usize];
    format!("{name}, {} {month}", t.day())
}
impl App {
    fn new(demo: bool) -> (Self, Task<Message>) {
        let theme = Theme::load().unwrap_or_else(|e| {
            eprintln!("plugbay: {e}");
            Theme::default()
        });
        let demo = Settings::load()
            .unwrap_or_else(|error| {
                eprintln!("plugbay: {error}");
                Settings::default()
            })
            .emulator_enabled(demo);
        let hub = Controller::spawn(demo);
        let mut app = Self {
            visuals: Visuals::default(),
            state: hub.store.snapshot(),
            hub,
            demo,
            generation: 0,
            theme,
            collapsed: false,
            width: WIDTH,
            page: Page::Overview,
            selected: None,
            query: String::new(),
            filter: 0,
            poll: true,
            notice: None,
        };
        let task = Task::batch([app.listen(), app.visuals.preload()]);
        (app, task)
    }
    fn listen(&mut self) -> Task<Message> {
        let rx = self.hub.store.subscribe();
        self.state = self.hub.store.snapshot();
        let generation = self.generation;
        Task::run(
            iced::futures::stream::unfold(rx, |mut rx| async move {
                rx.changed().await.ok()?;
                Some(((), rx))
            }),
            move |()| Message::Changed(generation),
        )
    }
    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            window::resize_events().map(|(_, size)| Message::Width(size.width)),
            keyboard::listen().filter_map(|e| match e {
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                } => Some(Message::Back),
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Character(c),
                    modifiers,
                    ..
                } if modifiers.command() && c.eq_ignore_ascii_case("k") => Some(Message::Find),
                _ => None,
            }),
        ];
        if self.poll && !self.demo {
            subscriptions.push(iced::time::every(Duration::from_secs(30)).map(|_| Message::Refresh))
        }
        if self.visuals.playing() {
            subscriptions.push(iced::time::every(Duration::from_millis(16)).map(Message::Frame));
        }
        Subscription::batch(subscriptions)
    }
    fn navigate(&mut self, page: Page) {
        self.visuals.stop();
        if page == Page::Details
            && let Some(d) = self.current()
            && d.model == Model::HuaweiFreeBuds5i
            && connected(d)
        {
            self.visuals.case_motion(d.id.clone());
        }
        self.page = page;
        self.filter = 0;
        self.query.clear();
        self.notice = None;
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(Ok(texture)) => self.visuals.textures.push(texture),
            Message::Loaded(Err(error)) => eprintln!("plugbay: {error}"),
            Message::Frame(at) => self.visuals.tick(at),
            Message::Finish(id, finish) => self.visuals.choose(id, finish),
            Message::Motion => {
                self.visuals.enabled = !self.visuals.enabled;
                self.visuals.stop();
            }
            Message::Replay(id) => self.visuals.case_motion(id),
            Message::Sync(id) => {
                return self.update(Message::Do(Action::Request(id, plugbay_bt::clock())));
            }
            Message::Notify(id) => {
                return self.update(Message::Do(Action::Request(
                    id,
                    Command::Notify(now() as u32),
                )));
            }
            Message::Theme => self.theme.toggle(),
            Message::Sidebar => self.collapsed = !self.collapsed,
            Message::Go(page) => self.navigate(page),
            Message::Filter(i) => self.filter = i,
            Message::Select(id) => {
                self.selected = Some(id);
                self.navigate(Page::Details)
            }
            Message::Back => self.navigate(if matches!(self.page, Page::Details | Page::Add) {
                Page::Devices
            } else {
                Page::Overview
            }),
            Message::Search(s) => {
                self.query = s;
                self.filter = 0;
                self.page = Page::Devices
            }
            Message::Find => {
                self.navigate(Page::Devices);
                return iced::widget::operation::focus("search");
            }
            Message::Width(w) => self.width = w,
            Message::Demo => {
                let demo = !self.demo;
                if let Err(error) = Settings::save_emulator_mode(demo) {
                    self.notice = Some(format!("Не удалось сохранить режим эмулятора: {error}"));
                    return Task::none();
                }
                self.generation += 1;
                self.selected = None;
                self.navigate(Page::Overview);
                self.demo = demo;
                self.hub = Controller::spawn(demo);
                return self.listen();
            }
            Message::ResetDemo => {
                if self.demo {
                    self.generation += 1;
                    self.selected = None;
                    self.navigate(Page::Overview);
                    self.hub = Controller::spawn(true);
                    return self.listen();
                }
            }
            Message::Changed(g) => {
                if g == self.generation {
                    let next = self.hub.store.snapshot();
                    for d in &next.devices {
                        if d.model == Model::HuaweiFreeBuds5i
                            && self
                                .state
                                .devices
                                .iter()
                                .any(|old| old.id == d.id && connected(old) != connected(d))
                        {
                            self.visuals.case_motion(d.id.clone());
                        }
                    }
                    self.state = next;
                }
            }
            Message::Poll => self.poll = !self.poll,
            Message::Refresh => {
                if !self.state.scanning
                    && !self
                        .state
                        .devices
                        .iter()
                        .any(|d| d.connection == Connection::Connecting)
                    && self.state.devices.iter().any(connected)
                {
                    let _ = self.hub.send(Action::Refresh);
                }
            }
            Message::Do(action) => {
                self.notice = self.hub.send(action).err().map(|error| {
                    if error.kind() == std::io::ErrorKind::WouldBlock {
                        "Очередь команд заполнена. Повторите действие".into()
                    } else {
                        "Обработчик Bluetooth остановлен. Перезапустите приложение".into()
                    }
                });
            }
        }
        Task::none()
    }
    fn compact(&self) -> bool {
        self.collapsed || self.width < 1110.
    }
    fn narrow(&self) -> bool {
        self.width < 940.
    }
    fn current(&self) -> Option<&DeviceState> {
        self.state
            .devices
            .iter()
            .find(|d| Some(&d.id) == self.selected.as_ref())
            .or_else(|| self.state.devices.first())
    }
    fn view(&self) -> Element<'_, Message> {
        let p = self.theme.palette();
        let mut body = column![].spacing(16).padding(24).width(Fill);
        if let Some(error) = self.notice.as_ref().or(self.state.error.as_ref()) {
            body = body.push(
                chip(txt(error, 14, p.low), fade(p.low, 0.09), 12.)
                    .padding(12)
                    .width(Fill),
            );
        }
        body = body.push(match self.page {
            Page::Overview => self.overview(p),
            Page::Devices => self.devices(p),
            Page::Details => self.details(p),
            Page::Activity => self.activity(p),
            Page::Settings => self.settings(p),
            Page::Add => self.add(p),
        });
        let main = column![self.toolbar(p), scrollable(body).height(Fill).width(Fill)]
            .width(Fill)
            .height(Fill);
        container(row![self.sidebar(p), main])
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style::default().background(p.background))
            .into()
    }
    fn sidebar(&self, p: Palette) -> View {
        let compact = self.compact();
        let width = if compact { COLLAPSED } else { SIDEBAR };
        let logo = row![typeface_logo(p), dot(p.primary, 8.)]
            .spacing(8)
            .align_y(Center);
        let mut nav = column![]
            .spacing(5)
            .padding([16, 12])
            .width(width)
            .height(Fill);
        if self.width >= 1110. {
            nav = nav.push(
                container(flat(
                    p,
                    glyph(icon!("sidebar"), 20., p.secondary),
                    Message::Sidebar,
                ))
                .align_right(Fill)
                .padding([0, 8]),
            )
        }
        if !compact {
            nav = nav.push(
                container(column![logo, bold("МАСТЕР УСТРОЙСТВ", 10, p.muted)].spacing(4)).padding(
                    iced::Padding {
                        top: 34.,
                        bottom: 20.,
                        left: 12.,
                        right: 0.,
                    },
                ),
            )
        } else {
            nav = nav.push(container(dot(p.primary, 9.)).center_x(Fill).center_y(48))
        }
        for (page, icon, name, ink) in [
            (Page::Overview, icon!("overview"), "Обзор", p.blue),
            (Page::Devices, icon!("devices"), "Устройства", p.accent),
            (Page::Activity, icon!("activity"), "Активность", p.mint),
            (Page::Settings, icon!("settings"), "Настройки", p.nearby),
        ] {
            let active = self.page == page
                || page == Page::Devices && matches!(self.page, Page::Add | Page::Details);
            let mut item = row![glyph(icon, 20., ink)].align_y(Center).spacing(12);
            if !compact {
                item = item.push(if active {
                    bold(name, 14, p.text)
                } else {
                    txt(name, 14, p.secondary)
                });
                if page == Page::Devices {
                    item = item.push(space().width(Fill)).push(digits(
                        self.state.devices.len().to_string(),
                        12,
                        p.muted,
                    ));
                }
            }
            nav = nav.push(
                press(
                    p,
                    item,
                    if active { p.action } else { Color::TRANSPARENT },
                    Message::Go(page),
                )
                .width(Fill)
                .padding([10, 12]),
            );
        }
        let mut status = row![glyph(icon!("bt"), 20., p.blue)]
            .align_y(Center)
            .spacing(10);
        if !compact {
            status = status.push(
                column![
                    txt(
                        if self.demo {
                            "Эмулятор активен"
                        } else {
                            "Bluetooth"
                        },
                        13,
                        p.secondary
                    ),
                    txt(
                        if self.demo {
                            "Виртуальные устройства"
                        } else {
                            PLATFORM
                        },
                        11,
                        p.muted
                    )
                ]
                .spacing(4),
            )
        }
        nav = nav
            .push(space().height(Fill))
            .push(chip(space(), p.border, 0.).width(Fill).height(1))
            .push(
                press(p, status, Color::TRANSPARENT, Message::Go(Page::Settings))
                    .padding([10, 12])
                    .width(Fill),
            );
        container(nav)
            .style(move |_| container::Style::default().background(p.sidebar))
            .into()
    }
    fn toolbar(&self, p: Palette) -> View {
        let mut bar = row![].spacing(12).align_y(Center);
        if !self.narrow() {
            bar = bar.push(txt(day(), 13, p.secondary))
        }
        let search = text_input(
            if cfg!(target_os = "macos") {
                "Поиск                 ⌘K"
            } else {
                "Поиск            Ctrl K"
            },
            &self.query,
        )
        .id("search")
        .size(13)
        .padding([8, 12])
        .width(172)
        .on_input(Message::Search)
        .style(move |_, status| text_input::Style {
            background: p.surface.into(),
            border: border(
                if matches!(status, text_input::Status::Focused { .. }) {
                    p.accent
                } else {
                    p.border
                },
                20.,
            ),
            icon: p.muted,
            placeholder: p.muted,
            value: p.text,
            selection: p.track,
        });
        bar = bar
            .push(space().width(Fill))
            .push(search)
            .push(if self.demo {
                chip(
                    row![dot(p.nearby, 7.), bold("ЭМУЛЯТОР", 12, p.text)]
                        .spacing(8)
                        .align_y(Center),
                    fade(p.nearby, 0.12),
                    18.,
                )
                .padding([9, 12])
                .into()
            } else {
                pill(
                    p,
                    icon!("bt"),
                    "Bluetooth",
                    false,
                    Message::Go(Page::Settings),
                )
            })
            .push(pill(
                p,
                icon!("plus"),
                "Добавить",
                true,
                Message::Go(Page::Add),
            ));
        container(bar)
            .center_y(64)
            .padding([0, 24])
            .width(Fill)
            .style(move |_| container::Style::default().background(p.sidebar))
            .into()
    }
}
fn typeface_logo(p: Palette) -> View {
    text("plugbay")
        .size(26)
        .font(Font {
            weight: Weight::Bold,
            ..Font::with_name(INTER)
        })
        .color(p.text)
        .into()
}
