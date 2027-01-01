//! Plugbay v2. One view model for physical and simulated devices.
use crate::{
    design_tokens::*,
    settings::Settings,
    theme::{Mode, Theme},
};
use chrono::Local;
use iced::{
    Alignment::Center,
    Color, Element, Font,
    Length::Fill,
    Point, Size, Subscription, Task, Theme as IcedTheme,
    font::Weight,
    keyboard, mouse,
    widget::{button, column, container, row, scrollable, space, text, text_input},
    window,
};
use plugbay_bt::{Action, Controller, MockScenario, PLATFORM};
use plugbay_core::{
    ActivityEvent, Command, Connection, DeviceId, DeviceModel as Model, DeviceState, Equalizer,
    NoiseControlMode as Noise, NoiseTuning, Snapshot, now,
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
mod actions;
mod browse;
mod controls;
mod model;
mod pages;
mod phone;
mod visuals;
use actions::Pending;
use browse::{Browse, Category, ConnectionFilter, Sort};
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
    Phone,
}
#[derive(Debug, Clone)]
enum Message {
    #[cfg(target_os = "macos")]
    Menu(crate::macos::Request),
    #[cfg(target_os = "macos")]
    MenuCompleted(u64, u64, bool, Option<String>),
    #[cfg(target_os = "macos")]
    CopyAudioDriverCommand,
    Phone(phone::Event),
    Grab(Point),
    Drag(Point),
    Release,
    ResetView(DeviceId),
    Software,
    Completed(u64, Action, Option<String>),
    Preview(DeviceId, usize, u8),
    CommitLevel,
    PreviewAnc(DeviceId, u8),
    CommitAnc,
    OpenResult,
    #[cfg(feature = "capture")]
    Capture(capture::Step),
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
    Category(Category),
    ConnectionFilter(ConnectionFilter),
    Sort(Sort),
    Theme,
    Sidebar,
    Demo,
    ResetDemo,
    Poll,
    Refresh,
    Changed(u64),
    Width(f32),
    Search(String),
    ResetFilters,
    Find,
    Back,
}
struct App {
    #[cfg(target_os = "macos")]
    menu: Option<crate::macos::MenuBar>,
    #[cfg(target_os = "macos")]
    audio_owned: bool,
    phone: phone::State,
    visuals: Visuals,
    pending: Pending,
    settings: Settings,
    #[cfg(feature = "capture")]
    poster: Option<Color>,
    preview: Option<(DeviceId, usize, u8)>,
    anc_preview: Option<(DeviceId, u8)>,
    scanned: bool,
    parent: Page,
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
    browse: Browse,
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
            #[cfg(target_os = "macos")]
            platform_specific: window::settings::PlatformSpecific {
                title_hidden: true,
                titlebar_transparent: true,
                fullsize_content_view: true,
            },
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
fn transport(d: &DeviceState) -> String {
    use plugbay_core::Protocol::*;
    match d.model.protocol() {
        Watch => "BLE  ·  GATT FFF0".into(),
        NtLink(product) => format!("RFCOMM  ·  NT Link {product}"),
        MdrV1 => "RFCOMM  ·  Sony MDR v1".into(),
        MdrV2 => "RFCOMM  ·  Sony MDR v2".into(),
        Huawei(port) => format!("RFCOMM  ·  Канал {port}"),
        GalaxyStandard | GalaxyNew => "RFCOMM  ·  Galaxy Buds".into(),
        Soundcore => "RFCOMM  ·  Soundcore".into(),
        HeyMelody => "RFCOMM  ·  HeyMelody".into(),
        Realme => "RFCOMM  ·  realme Link".into(),
        Rcsp => "RFCOMM  ·  RCSP".into(),
        EarFun => "RFCOMM  ·  EarFun".into(),
        Bose => "RFCOMM  ·  Bose BMAP".into(),
        Jbl => "BLE  ·  JBL".into(),
        Tozo => "BLE  ·  TOZO".into(),
        UsbHid => "USB HID  ·  HeadsetControl".into(),
        Reserved => "—".into(),
    }
}
fn when(t: u64) -> String {
    chrono::DateTime::from_timestamp(t as i64, 0).map_or_else(
        || "—".into(),
        |d| d.with_timezone(&Local).format("%H:%M").to_string(),
    )
}
#[cfg(feature = "capture")]
mod capture;
impl App {
    fn new(demo: bool) -> (Self, Task<Message>) {
        let mut theme = Theme::load().unwrap_or_else(|e| {
            eprintln!("plugbay: {e}");
            Theme::default()
        });
        let settings = Settings::load().unwrap_or_else(|error| {
            eprintln!("plugbay: {error}");
            Settings::default()
        });
        let demo = settings.emulator_enabled(demo);
        if let Some(mode) = settings.theme {
            theme.mode = mode;
        }
        let mut visuals = Visuals::default();
        visuals.enabled = !settings.reduce_motion;
        let hub = Controller::spawn(demo);
        #[cfg(target_os = "macos")]
        let (menu, menu_task) = match crate::macos::MenuBar::start() {
            Ok((menu, requests)) => (
                Some(menu),
                Task::run(
                    iced::futures::stream::unfold(requests, |mut requests| async move {
                        requests.recv().await.map(|request| (request, requests))
                    }),
                    Message::Menu,
                ),
            ),
            Err(error) => {
                eprintln!("plugbay: Menu Bar: {error}");
                (None, Task::none())
            }
        };
        let mut app = Self {
            #[cfg(target_os = "macos")]
            menu,
            #[cfg(target_os = "macos")]
            audio_owned: false,
            phone: if demo {
                phone::State::demo()
            } else {
                phone::State::default()
            },
            visuals,
            settings,
            #[cfg(feature = "capture")]
            poster: None,
            pending: Pending::default(),
            preview: None,
            anc_preview: None,
            scanned: false,
            parent: Page::Overview,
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
            browse: Browse::default(),
            poll: !settings.disable_polling,
            notice: None,
        };
        let task = Task::batch([app.listen(), app.load_phone()]);
        let task = if !demo {
            Task::batch([task, app.update(Message::Do(Action::Scan))])
        } else {
            task
        };
        #[cfg(target_os = "macos")]
        let task = {
            app.publish_menu();
            Task::batch([task, menu_task])
        };
        #[cfg(feature = "capture")]
        let task = Task::batch([task, capture::start()]);
        (app, task)
    }
    fn listen(&mut self) -> Task<Message> {
        let rx = self.hub.store.subscribe();
        self.state = self.hub.store.snapshot();
        #[cfg(target_os = "macos")]
        self.publish_menu();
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
        if self.phone.receiver.is_some() && !self.demo {
            subscriptions.push(
                iced::time::every(Duration::from_secs(1))
                    .map(|_| Message::Phone(phone::Event::Tick)),
            );
        }
        if self.visuals.playing() {
            subscriptions.push(window::frames().map(Message::Frame));
        }
        if self.visuals.drag.is_some() {
            subscriptions.push(iced::event::listen_raw(|e, _, _| match e {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Message::Drag(position))
                }
                iced::Event::Mouse(
                    mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft,
                )
                | iced::Event::Window(window::Event::Unfocused) => Some(Message::Release),
                _ => None,
            }));
        }
        Subscription::batch(subscriptions)
    }
    fn navigate(&mut self, page: Page) -> Task<Message> {
        let preserve_search = (self.page == Page::Devices
            || (self.page == Page::Details && self.parent == Page::Devices))
            && matches!(page, Page::Devices | Page::Details);
        if !matches!(self.page, Page::Details | Page::Add)
            && matches!(page, Page::Details | Page::Add)
        {
            self.parent = self.page;
        }
        self.visuals.stop();
        self.preview = None;
        self.anc_preview = None;
        if page == Page::Details
            && let Some(d) = self.current()
            && connected(d)
        {
            self.visuals.connection(d.id.clone(), true);
        }
        self.page = page;
        self.filter = 0;
        if !preserve_search {
            self.query.clear();
        }
        self.notice = None;
        iced::widget::operation::snap_to("content", scrollable::RelativeOffset::START)
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            #[cfg(target_os = "macos")]
            Message::Menu(request) => {
                if request.generation != self.generation {
                    if let Some(menu) = &self.menu {
                        menu.reply(request.request, Some("Режим приложения изменился".into()));
                    }
                    return Task::none();
                }
                if request.action == "audio_owner" {
                    self.audio_owned = request.enabled.unwrap_or(true);
                    return Task::none();
                }
                if request.action == "open" {
                    if let Some(menu) = &self.menu {
                        menu.reply(request.request, None);
                    }
                    return window::latest().and_then(window::gain_focus);
                }
                let action = request
                    .action(&self.state)
                    .and_then(|action| {
                        crate::macos::audio::validate_codec_action(
                            &action,
                            &self.state,
                            self.demo,
                            self.audio_owned,
                        )?;
                        Ok(action)
                    })
                    .and_then(|action| self.hub.send(action).map_err(|error| error.to_string()));
                match action {
                    Ok(done) => {
                        let releasing = request.action == "release";
                        if releasing {
                            self.audio_owned = true;
                        }
                        return Task::perform(
                            async move {
                                match done.await {
                                    Ok(Ok(())) => None,
                                    Ok(Err(error)) => Some(error.message()),
                                    Err(_) => Some("Обработчик устройств остановлен".into()),
                                }
                            },
                            move |error| {
                                Message::MenuCompleted(
                                    request.generation,
                                    request.request,
                                    releasing,
                                    error,
                                )
                            },
                        );
                    }
                    Err(error) => {
                        if let Some(menu) = &self.menu {
                            menu.reply(request.request, Some(error));
                        }
                    }
                }
            }
            #[cfg(target_os = "macos")]
            Message::MenuCompleted(generation, request, releasing, error) => {
                if releasing && error.is_some() {
                    self.audio_owned = false;
                }
                if let Some(menu) = &self.menu {
                    menu.reply(
                        request,
                        if generation == self.generation {
                            error
                        } else {
                            Some("Режим приложения изменился".into())
                        },
                    );
                }
                return self.update(Message::Changed(self.generation));
            }
            #[cfg(target_os = "macos")]
            Message::CopyAudioDriverCommand => {
                return iced::clipboard::write(crate::macos::audio::INSTALL_COMMAND.to_owned());
            }
            Message::Phone(event) => return self.update_phone(event),
            #[cfg(feature = "capture")]
            Message::Capture(step) => return self.capture(step),
            Message::Grab(pos) => self.visuals.grab(pos),
            Message::Drag(pos) => self.visuals.turn(pos),
            Message::Release => self.visuals.drag = None,
            Message::ResetView(id) => self.visuals.reset(id),
            Message::Software => {
                self.visuals.software = true;
                self.visuals.stop();
            }
            Message::Preview(id, index, level) => {
                if !self
                    .pending
                    .blocks(&Action::Level(id.clone(), index, level))
                {
                    self.preview = Some((id, index, level));
                }
            }
            Message::OpenResult => {
                if let Some(first) = self.browse.select(&self.state.devices, &self.query).first() {
                    return self.update(select(first));
                }
            }
            Message::PreviewAnc(id, level) => self.anc_preview = Some((id, level)),
            Message::CommitAnc => {
                if let Some((id, level)) = self.anc_preview.take() {
                    return self.update(Message::Do(Action::Request(
                        id,
                        Command::Tune(NoiseTuning::Anc(level)),
                    )));
                }
            }
            Message::CommitLevel => {
                if let Some((id, index, level)) = self.preview.take() {
                    return self.update(Message::Do(Action::Level(id, index, level)));
                }
            }
            Message::Completed(g, action, failure) => {
                if g == self.generation {
                    self.pending.complete(&action);
                    if matches!(action, Action::Scan) {
                        self.scanned = failure.is_none();
                    }
                    if failure.is_some() && self.state.error.is_none() {
                        self.notice = failure;
                    }
                    return self.update(Message::Changed(g));
                }
            }
            Message::Frame(at) => self.visuals.tick(at),
            Message::Finish(id, finish) => self.visuals.choose(id, finish),
            Message::Motion => {
                self.visuals.enabled = !self.visuals.enabled;
                self.settings.reduce_motion = !self.visuals.enabled;
                self.save_settings();
                self.visuals.stop();
            }
            Message::Replay(id) => self.visuals.replay(id),
            Message::Sync(id) => {
                return self.update(Message::Do(Action::Request(id, plugbay_bt::clock())));
            }
            Message::Notify(id) => {
                return self.update(Message::Do(Action::Request(
                    id,
                    Command::Notify(now() as u32),
                )));
            }
            Message::Theme => {
                self.theme.toggle();
                self.settings.theme = Some(self.theme.mode);
                self.save_settings();
            }
            Message::Sidebar => self.collapsed = !self.collapsed,
            Message::Go(page) => return self.navigate(page),
            Message::Filter(i) => self.filter = i,
            Message::Category(category) => {
                self.browse.category = category;
                return iced::widget::operation::snap_to(
                    "content",
                    scrollable::RelativeOffset::START,
                );
            }
            Message::ConnectionFilter(connection) => {
                self.browse.connection = connection;
                return iced::widget::operation::snap_to(
                    "content",
                    scrollable::RelativeOffset::START,
                );
            }
            Message::Sort(sort) => {
                self.browse.sort = sort;
                return iced::widget::operation::snap_to(
                    "content",
                    scrollable::RelativeOffset::START,
                );
            }
            Message::Select(id) => {
                if self.page == Page::Details && self.selected.as_ref() == Some(&id) {
                    return Task::none();
                }
                self.selected = Some(id);
                return self.navigate(Page::Details);
            }
            Message::Back => {
                return self.navigate(if matches!(self.page, Page::Details | Page::Add) {
                    self.parent
                } else {
                    Page::Overview
                });
            }
            Message::Search(s) => {
                self.visuals.stop();
                self.anc_preview = None;
                self.query = s;
                self.filter = 0;
                self.page = Page::Devices;
                return iced::widget::operation::snap_to(
                    "content",
                    scrollable::RelativeOffset::START,
                );
            }
            Message::ResetFilters => {
                self.query.clear();
                self.filter = 0;
                self.browse.reset_filters();
                self.page = Page::Devices;
                self.visuals.stop();
                return iced::widget::operation::snap_to(
                    "content",
                    scrollable::RelativeOffset::START,
                )
                .chain(iced::widget::operation::focus("search"));
            }
            Message::Find => {
                return self
                    .navigate(Page::Devices)
                    .chain(iced::widget::operation::focus("search"));
            }
            Message::Width(w) => self.width = w,
            Message::Demo => {
                if self.phone.busy || (!self.demo && self.pending.any()) {
                    self.notice = Some("Дождитесь завершения операции с устройством".into());
                    return Task::none();
                }
                let demo = !self.demo;
                let settings = Settings {
                    emulator_mode: demo,
                    ..self.settings
                };
                if let Err(error) = settings.save() {
                    self.notice = Some(format!("Не удалось сохранить режим эмулятора: {error}"));
                    return Task::none();
                }
                self.pending = Pending::default();
                self.generation += 1;
                self.selected = None;
                self.visuals.clear_finishes();
                let navigation = self.navigate(Page::Overview);
                self.settings = settings;
                self.demo = demo;
                self.scanned = false;
                self.phone = if demo {
                    phone::State::demo()
                } else {
                    phone::State::default()
                };
                self.hub = Controller::spawn(demo);
                return Task::batch([self.listen(), navigation, self.load_phone()]);
            }
            Message::ResetDemo => {
                if self.demo {
                    self.pending = Pending::default();
                    self.generation += 1;
                    self.selected = None;
                    self.visuals.clear_finishes();
                    let navigation = self.navigate(Page::Overview);
                    self.hub = Controller::spawn(true);
                    return Task::batch([self.listen(), navigation]);
                }
            }
            Message::Changed(g) => {
                if g == self.generation {
                    let next = self.hub.store.snapshot();
                    for d in &next.devices {
                        if matches!(self.page, Page::Overview | Page::Details)
                            && self.current().is_some_and(|current| current.id == d.id)
                            && self
                                .state
                                .devices
                                .iter()
                                .any(|old| old.id == d.id && connected(old) != connected(d))
                        {
                            self.visuals.connection(d.id.clone(), connected(d));
                        }
                    }
                    self.visuals.telemetry(&self.state, &next);
                    self.state = next;
                    #[cfg(target_os = "macos")]
                    self.publish_menu();
                }
            }
            Message::Poll => {
                self.poll = !self.poll;
                self.settings.disable_polling = !self.poll;
                self.save_settings();
            }
            Message::Refresh => {
                if !self.state.scanning
                    && !self
                        .state
                        .devices
                        .iter()
                        .any(|d| d.connection == Connection::Connecting)
                    && self.state.devices.iter().any(connected)
                {
                    return self.update(Message::Do(Action::Refresh));
                }
            }
            Message::Do(action) => {
                #[cfg(target_os = "macos")]
                if let Err(error) = crate::macos::audio::validate_codec_action(
                    &action,
                    &self.state,
                    self.demo,
                    self.audio_owned,
                ) {
                    self.notice = Some(error);
                    return Task::none();
                }
                if self.pending.blocks(&action) {
                    return Task::none();
                }
                let generation = self.generation;
                match self.hub.send(action.clone()) {
                    Ok(done) => {
                        self.notice = None;
                        self.pending.begin(&action);
                        return Task::perform(
                            async move {
                                let failure = match done.await {
                                    Ok(Ok(())) => None,
                                    Ok(Err(err)) => Some(err.message()),
                                    Err(_) => Some(
                                        "Обработчик устройств остановлен. Перезапустите Plugbay"
                                            .into(),
                                    ),
                                };
                                tokio::time::sleep(Duration::from_millis(360)).await;
                                (action, failure)
                            },
                            move |(a, failure)| Message::Completed(generation, a, failure),
                        );
                    }
                    Err(error) => {
                        self.notice = Some(
                            if error.kind() == std::io::ErrorKind::WouldBlock {
                                "Очередь команд заполнена. Повторите действие"
                            } else {
                                "Обработчик устройств остановлен. Перезапустите приложение"
                            }
                            .into(),
                        )
                    }
                }
            }
        }
        Task::none()
    }
    #[cfg(target_os = "macos")]
    fn publish_menu(&self) {
        if let Some(menu) = &self.menu {
            menu.publish(&self.state, self.demo, self.generation);
        }
    }
    fn save_settings(&mut self) {
        if let Err(error) = self.settings.save() {
            self.notice = Some(format!("Не удалось сохранить настройки: {error}"));
        }
    }
    fn compact(&self) -> bool {
        self.collapsed || self.width < 960.
    }
    fn content_width(&self) -> f32 {
        self.width - if self.compact() { COLLAPSED } else { SIDEBAR } - 1.
    }
    fn narrow(&self) -> bool {
        self.content_width() < 750.
    }
    fn current(&self) -> Option<&DeviceState> {
        self.state
            .devices
            .iter()
            .find(|d| Some(&d.id) == self.selected.as_ref())
            .or_else(|| {
                self.state
                    .devices
                    .iter()
                    .find(|d| connected(d) && d.model == Model::RedmiBuds8Pro)
            })
            .or_else(|| self.state.devices.iter().find(|d| connected(d)))
            .or_else(|| self.state.devices.first())
    }
    fn view(&self) -> Element<'_, Message> {
        #[cfg(feature = "capture")]
        if let Some(bg) = self.poster
            && let Some(device) = self.current()
        {
            return container(self.visuals.art(device, 500., false))
                .center(Fill)
                .style(move |_| container::Style::default().background(bg))
                .into();
        }
        let p = self.theme.palette();
        let inset = if self.narrow() { 16 } else { 24 };
        let mut body = column![].spacing(16).padding(inset).width(Fill);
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
            Page::Phone => self.phone(p),
        });
        let main = column![
            self.toolbar(p),
            scrollable(body)
                .id("content")
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(5)
                        .scroller_width(5)
                        .margin(2)
                ))
                .height(Fill)
                .width(Fill)
        ]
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
        let mut nav = column![]
            .spacing(3)
            .padding([0., if compact { (COLLAPSED - 46.) / 2. } else { 10. }])
            .height(Fill)
            .width(if compact { COLLAPSED } else { SIDEBAR });
        let mut top = row![space().width(Fill)].align_y(Center);
        if !compact {
            top = top.push(flat(
                p,
                glyph(icon!("sidebar"), 20., p.secondary),
                Message::Sidebar,
            ));
        }
        nav = nav.push(container(top).center_y(56).padding([0, 4]));
        if !compact {
            nav = nav.push(
                container(
                    row![
                        chip(glyph(icon!("sound"), 21., p.on_primary), p.primary, 9.).padding(5),
                        bold("Plugbay", 21, p.text)
                    ]
                    .align_y(Center)
                    .spacing(10),
                )
                .padding([11, 10]),
            );
        }
        let entry = |icon: View, caption: &str, active, msg, device: bool| {
            let mut content = row![icon].spacing(9).align_y(Center);
            if !compact {
                content = content.push(if active {
                    bold(caption, 13, p.accent)
                } else {
                    txt(caption, 13, p.text)
                });
            }
            let button = press(
                p,
                content,
                if active {
                    p.selection
                } else {
                    Color::TRANSPARENT
                },
                msg,
            )
            .padding(if device { [4, 5] } else { [8, 10] })
            .width(Fill);
            if compact {
                iced::widget::tooltip(
                    button,
                    chip(txt(caption, 12, p.text), p.action, 5.).padding(6),
                    iced::widget::tooltip::Position::Right,
                )
                .into()
            } else {
                View::from(button)
            }
        };
        for (page, data, name) in [
            (Page::Overview, icon!("overview"), "Обзор"),
            (Page::Devices, icon!("devices"), "Устройства"),
            (Page::Activity, icon!("activity"), "Активность"),
            (Page::Phone, icon!("watch"), "С телефона"),
        ] {
            nav = nav.push(entry(
                glyph(
                    data,
                    19.,
                    if self.page == page {
                        p.accent
                    } else {
                        p.secondary
                    },
                ),
                name,
                self.page == page,
                Message::Go(page),
                false,
            ));
        }
        if !self.state.devices.is_empty() {
            nav = nav.push(space().height(14));
            if !compact {
                nav = nav.push(container(bold("Мои устройства", 12, p.muted)).padding([6, 10]));
            }
            // Reserve a gutter *outside* the buttons, including in the icon rail.
            let mut list = column![].spacing(3).padding(iced::Padding::ZERO.right(6));
            for d in &self.state.devices {
                let title = d.name.trim_start_matches("HUAWEI ");
                let thumbnail = model::Art::from(d.model).poster(self.visuals.finish(d));
                list = list.push(entry(
                    iced::widget::image(thumbnail.clone())
                        .width(28)
                        .height(28)
                        .opacity(if connected(d) { 1. } else { 0.55_f32 })
                        .into(),
                    title,
                    self.page == Page::Details && self.selected.as_ref() == Some(&d.id),
                    select(d),
                    true,
                ));
            }
            nav = nav.push(
                scrollable(list)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(3).scroller_width(3),
                    ))
                    .width(Fill)
                    .height(Fill),
            );
        } else {
            nav = nav.push(space().height(Fill));
        }
        nav = nav
            .push(entry(
                glyph(icon!("settings"), 19., p.secondary),
                "Настройки",
                self.page == Page::Settings,
                Message::Go(Page::Settings),
                false,
            ))
            .push(space().height(6))
            .push(rule(p));
        let mut status = row![glyph(icon!("bt"), 19., p.accent)]
            .align_y(Center)
            .spacing(9);
        if !compact {
            status = status.push(txt(
                if self.demo {
                    "Эмулятор"
                } else {
                    "Bluetooth и USB"
                },
                13,
                p.secondary,
            ));
        }
        nav = nav
            .push(
                press(p, status, Color::TRANSPARENT, Message::Go(Page::Settings))
                    .width(Fill)
                    .padding([11, 12]),
            )
            .push(space().height(6));
        row![
            container(nav).style(move |_| container::Style::default().background(p.sidebar)),
            chip(space(), p.border, 0.).width(1).height(Fill)
        ]
        .into()
    }
    fn toolbar(&self, p: Palette) -> View {
        let mut bar = row![].align_y(Center).spacing(10);
        if self.compact() && self.width >= 960. {
            bar = bar.push(flat(
                p,
                glyph(icon!("sidebar"), 20., p.secondary),
                Message::Sidebar,
            ));
        }
        if matches!(self.page, Page::Details | Page::Add) {
            bar = bar.push(flat(
                p,
                glyph(icon!("back"), 20., p.secondary),
                Message::Back,
            ));
        }
        let title = match self.page {
            Page::Overview => "Обзор",
            Page::Devices => "Устройства",
            Page::Activity => "Активность",
            Page::Settings => "Настройки",
            Page::Add => "Добавить устройство",
            Page::Details => "Устройство",
            Page::Phone => "Часы с телефона",
        };
        bar = bar.push(bold(title, 17, p.text)).push(space().width(Fill));
        if self.demo {
            bar = bar.push(
                press(
                    p,
                    row![
                        dot(p.nearby, 6.),
                        txt(
                            if self.narrow() {
                                "Эмулятор"
                            } else {
                                "Эмулятор · тестовые данные"
                            },
                            12,
                            p.nearby
                        )
                    ]
                    .align_y(Center)
                    .spacing(7),
                    fade(p.nearby, 0.09),
                    Message::Go(Page::Add),
                )
                .padding([6, 9]),
            );
        }
        let search = text_input("Поиск устройств", &self.query)
            .id("search")
            .size(13)
            .padding([5, 2])
            .width(Fill)
            .on_input(Message::Search)
            .on_submit(Message::OpenResult)
            .style(move |_, status| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::Border::default().rounded(4.).width(1.).color(
                    if matches!(status, text_input::Status::Focused { .. }) {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    },
                ),
                icon: p.muted,
                placeholder: p.muted,
                value: p.text,
                selection: fade(p.accent, 0.32),
            });
        let mut field = row![glyph(icon!("search"), 15., p.muted), search]
            .spacing(5)
            .align_y(Center);
        if self.query.is_empty() {
            field = field.push(txt(
                if cfg!(target_os = "macos") {
                    "⌘K"
                } else {
                    "Ctrl K"
                },
                11,
                p.muted,
            ));
        } else {
            field = field.push(flat(
                p,
                glyph(icon!("clear"), 14., p.secondary),
                Message::Search(String::new()),
            ));
        }
        bar = bar.push(
            chip(field, p.well, 8.)
                .width(if self.narrow() { 182 } else { 208 })
                .padding([1, 8]),
        );
        if self.page != Page::Add {
            bar = bar.push(flat(
                p,
                glyph(icon!("plus"), 20., p.text),
                Message::Go(Page::Add),
            ));
        }
        column![
            container(bar)
                .center_y(56)
                .padding([0, if self.narrow() { 12 } else { 20 }])
                .width(Fill),
            rule(p)
        ]
        .into()
    }
}
