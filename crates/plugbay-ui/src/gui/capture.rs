//! Optional maintainer tool. PLUGBAY_CAPTURE=<directory> with --features capture
//! and --mock exercises the real window, without modifying user settings.
use super::*;
use iced::window::{Id, Screenshot};
use std::path::PathBuf;
#[derive(Clone, Debug)]
pub(super) enum Step {
    Show(Id, usize),
    Prepare(Id, usize),
    Save(Id, usize, Screenshot),
    Written(Id, usize, String, Result<(), String>),
}
const SCREENS: &[(&str, Page, &str, Mode)] = &[
    (
        "realme-air8-pro",
        Page::Details,
        "realme-buds-air-8-pro",
        Mode::Dark,
    ),
    (
        "realme-controls",
        Page::Details,
        "realme-buds-air-8-pro",
        Mode::Dark,
    ),
    (
        "redmi-buds-8-pro",
        Page::Details,
        "redmi-buds-8-pro",
        Mode::Dark,
    ),
    (
        "compact-redmi",
        Page::Details,
        "redmi-buds-8-pro",
        Mode::Light,
    ),
    ("phone", Page::Phone, "watch", Mode::Light),
    ("phone-dark", Page::Phone, "watch", Mode::Dark),
    ("compact-phone", Page::Phone, "watch", Mode::Light),
    ("phone-empty", Page::Phone, "watch", Mode::Light),
    ("phone-error", Page::Phone, "watch", Mode::Dark),
    ("overview", Page::Overview, "redmi-buds-8-pro", Mode::Dark),
    ("freebuds-5i", Page::Details, "freebuds", Mode::Light),
    ("cmf-watch-pro-2", Page::Details, "watch", Mode::Dark),
    ("cmf-buds-pro-2", Page::Details, "cmf", Mode::Light),
    ("sony-xm5", Page::Details, "xm5", Mode::Dark),
    ("nothing-ear-2", Page::Details, "ear2", Mode::Dark),
    ("nothing-ear-a", Page::Details, "ear-a", Mode::Light),
    ("nothing-ear", Page::Details, "ear", Mode::Light),
    ("soundcore-q20i", Page::Details, "q20i", Mode::Light),
    (
        "soundcore-space-one",
        Page::Details,
        "space-one",
        Mode::Dark,
    ),
    ("settings", Page::Settings, "freebuds", Mode::Light),
    ("devices", Page::Devices, "freebuds", Mode::Light),
    ("devices-filtered", Page::Devices, "q20i", Mode::Dark),
    ("compact-devices", Page::Devices, "q20i", Mode::Light),
    ("activity", Page::Activity, "freebuds", Mode::Dark),
    ("add", Page::Add, "freebuds", Mode::Light),
    ("compact", Page::Details, "freebuds", Mode::Dark),
    ("compact-cmf", Page::Details, "cmf", Mode::Light),
    ("compact-watch", Page::Details, "watch", Mode::Dark),
    ("compact-add", Page::Add, "cmf", Mode::Light),
    ("compact-overview", Page::Overview, "cmf", Mode::Dark),
    ("medium-cmf", Page::Details, "cmf", Mode::Dark),
    ("sidebar-watch", Page::Details, "watch", Mode::Light),
    ("empty-search", Page::Devices, "freebuds", Mode::Light),
    (
        "compact-empty-search",
        Page::Devices,
        "freebuds",
        Mode::Dark,
    ),
    ("emulator-controls", Page::Details, "freebuds", Mode::Light),
    ("emulator-waiting", Page::Details, "freebuds", Mode::Dark),
    (
        "emulator-disconnected",
        Page::Details,
        "freebuds",
        Mode::Light,
    ),
    (
        "emulator-reconnected",
        Page::Details,
        "freebuds",
        Mode::Dark,
    ),
];
const POSTERS: &[(&str, &str, Finish)] = &[
    ("redmi-blue", "redmi-buds-8-pro", Finish::Glacier),
    ("redmi-black", "redmi-buds-8-pro", Finish::Obsidian),
    ("redmi-white", "redmi-buds-8-pro", Finish::Cloud),
    ("freebuds", "freebuds", Finish::Graphite),
    ("cmf", "cmf", Finish::Graphite),
    ("sony", "xm5", Finish::Graphite),
    ("ear2", "ear2", Finish::Graphite),
    ("ear-a", "ear-a", Finish::Graphite),
    ("ear", "ear", Finish::Graphite),
    ("cmf-pair", "cmf-pro", Finish::Graphite),
    ("galaxy", "buds2-pro", Finish::Graphite),
    ("blade", "buds3-pro", Finish::Graphite),
    ("buds", "liberty-5", Finish::Graphite),
    ("neckband", "freelace-pro", Finish::Graphite),
    ("clip", "freeclip", Finish::Graphite),
    ("headset", "q30", Finish::Graphite),
    ("watch-graphite", "watch", Finish::Graphite),
    ("watch-ash", "watch", Finish::Ash),
    ("watch-orange", "watch", Finish::Orange),
];
const REDMI_POSES: &[(&str, f32, f32)] = &[
    ("redmi-closed", 0., 0.),
    ("redmi-seated", 0.36, 0.),
    ("redmi-lift", 0.65, 0.),
    ("redmi-open", 1., 0.),
    ("redmi-left", 1., -80.),
    ("redmi-right", 1., 65.),
];
const CMF_POSES: &[(&str, f32, f32)] = &[
    ("cmf-closed", 0., 0.),
    ("cmf-seated", 0.31, 0.),
    ("cmf-lift", 0.57, 0.),
    ("cmf-closing", 0.81, -26.),
    ("cmf-open", 1., 0.),
    ("cmf-side", 1., 70.),
];
// Freeze the actual widget at hinge positions and orbit angles for geometry QA.
const LID_POSES: &[(&str, f32, f32)] = &[
    ("freebuds-closed", 0., 0.),
    ("freebuds-opening", 0.18, 0.),
    ("freebuds-lid-open", 0.45, 0.),
    ("freebuds-open", 1., 0.),
    ("freebuds-left", 1., -35.),
    ("freebuds-right", 1., 35.),
];
fn directory() -> Option<PathBuf> {
    std::env::var_os("PLUGBAY_CAPTURE").map(PathBuf::from)
}
pub(super) fn start() -> Task<Message> {
    if directory().is_none() {
        return Task::none();
    }
    Task::future(async { tokio::time::sleep(Duration::from_millis(500)).await })
        .then(|()| window::oldest())
        .and_then(|id| Task::done(Message::Capture(Step::Show(id, 0))))
}
impl App {
    pub(super) fn capture(&mut self, step: Step) -> Task<Message> {
        if !self.demo {
            return Task::none();
        }
        let posters = std::env::var_os("PLUGBAY_POSTERS").is_some();
        let shots = std::env::var_os("PLUGBAY_LID_POSES");
        let poses = shots.is_some();
        let (subject, sequence) = match shots.as_deref().and_then(|s| s.to_str()) {
            Some("cmf") => ("cmf", CMF_POSES),
            Some("redmi") => ("redmi-buds-8-pro", REDMI_POSES),
            _ => ("freebuds", LID_POSES),
        };
        match step {
            Step::Show(id, i) => {
                if posters
                    && let Some(&(name, ..)) = POSTERS.get(i / 2)
                    && let Ok(prefix) = std::env::var("PLUGBAY_POSTER_PREFIX")
                    && !name.starts_with(&prefix)
                {
                    return Task::done(Message::Capture(Step::Show(id, i + 2)));
                }
                if !posters
                    && !poses
                    && let Some((name, ..)) = SCREENS.get(i)
                    && let Ok(filter) = std::env::var("PLUGBAY_CAPTURE_SCREENS")
                    && !filter.split(',').any(|part| part == *name)
                {
                    return Task::done(Message::Capture(Step::Show(id, i + 1)));
                }
                let (page, model, theme, finish) = if poses {
                    let Some(&(_, phase, angle)) = sequence.get(i) else {
                        return iced::exit();
                    };
                    self.visuals.enabled = false;
                    self.visuals.capture_pose = Some((phase, angle));
                    (Page::Details, subject, Mode::Light, Finish::Graphite)
                } else if posters {
                    let Some(&(_, model, finish)) = POSTERS.get(i / 2) else {
                        return iced::exit();
                    };
                    self.poster = Some(if i % 2 == 0 {
                        Color::BLACK
                    } else {
                        Color::WHITE
                    });
                    self.visuals.enabled = false;
                    (Page::Details, model, Mode::Light, finish)
                } else {
                    let Some(&(_, page, model, theme)) = SCREENS.get(i) else {
                        return iced::exit();
                    };
                    (page, model, theme, Finish::Orange)
                };
                self.theme.mode = theme;
                self.browse = Browse::default();
                self.query.clear();
                let selected = DeviceId(format!("mock-{model}"));
                self.selected = Some(selected.clone());
                self.visuals.stop();
                if model == "watch" || (posters && model == "redmi-buds-8-pro") {
                    self.visuals.choose(selected, finish);
                }
                let mut navigation = self.navigate(page);
                let name = if posters || poses { "" } else { SCREENS[i].0 };
                if page == Page::Phone {
                    self.phone = phone::State::demo();
                    if name == "phone-empty" {
                        self.phone.dashboard.watches.clear();
                    }
                    if name == "phone-error" {
                        self.phone.error = Some(
                            "Нужен Database export Gadgetbridge (.db), а не ZIP или файл настроек"
                                .into(),
                        );
                    }
                }
                if name == "devices-filtered" {
                    navigation = navigation
                        .chain(self.update(Message::Category(Category::Audio)))
                        .chain(self.update(Message::ConnectionFilter(ConnectionFilter::Connected)))
                        .chain(self.update(Message::Sort(Sort::Name)))
                        .chain(self.update(Message::Search("Soundcore".into())));
                } else if name == "compact-devices" {
                    navigation = navigation.chain(self.update(Message::Sort(Sort::Battery)));
                }
                if name.ends_with("empty-search") {
                    self.query = "несуществующее устройство".into();
                }
                let size = if name.starts_with("compact") {
                    Size::new(640., 520.)
                } else if name == "medium-cmf" {
                    Size::new(835., 520.)
                } else if name == "sidebar-watch" {
                    Size::new(960., 520.)
                } else {
                    Size::new(WIDTH, HEIGHT)
                };
                navigation.chain(window::resize(id, size)).chain(
                    Task::future(async { tokio::time::sleep(Duration::from_millis(150)).await })
                        .map(move |()| Message::Capture(Step::Prepare(id, i))),
                )
            }
            Step::Prepare(id, i) => {
                let name = if posters || poses { "" } else { SCREENS[i].0 };
                let scroll = if matches!(
                    name,
                    "emulator-controls" | "emulator-waiting" | "realme-controls"
                ) {
                    iced::widget::operation::snap_to_end("content")
                } else {
                    Task::none()
                };
                let screenshot = Task::future(async move {
                    tokio::time::sleep(Duration::from_millis(
                        if posters || name == "emulator-waiting" {
                            420
                        } else {
                            1100
                        },
                    ))
                    .await
                })
                .then(move |()| window::screenshot(id))
                .map(move |s| Message::Capture(Step::Save(id, i, s)));
                let target = DeviceId("mock-freebuds".into());
                match name {
                    "emulator-waiting" => Task::batch([
                        self.update(Message::Do(Action::Simulate(
                            target,
                            MockScenario::SlowResponse,
                        ))),
                        scroll.chain(screenshot),
                    ]),
                    "emulator-disconnected" => self
                        .update(Message::Do(Action::Simulate(
                            target,
                            MockScenario::Disconnect,
                        )))
                        .chain(scroll)
                        .chain(screenshot),
                    "emulator-reconnected" => self
                        .update(Message::Do(Action::Connect(target)))
                        .chain(scroll)
                        .chain(screenshot),
                    _ => scroll.chain(screenshot),
                }
            }
            Step::Save(id, i, shot) => {
                let Some(dest) = directory() else {
                    return iced::exit();
                };
                let name = if poses {
                    sequence[i].0.to_string()
                } else if posters {
                    format!("{}-{}", POSTERS[i / 2].0, i % 2)
                } else {
                    SCREENS[i].0.to_string()
                };
                let output = dest.join(format!(
                    "{name}-{}x{}.rgba",
                    shot.size.width, shot.size.height
                ));
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
                            std::fs::write(output, &shot.rgba).map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    move |result| Message::Capture(Step::Written(id, i, name.clone(), result)),
                )
            }
            Step::Written(id, i, name, result) => {
                if let Err(error) = result {
                    eprintln!("Capture failed: {error}");
                    return iced::exit();
                }
                eprintln!("Captured {name}");
                if name == "emulator-waiting" {
                    Task::future(async { tokio::time::sleep(Duration::from_secs(2)).await })
                        .map(move |()| Message::Capture(Step::Show(id, i + 1)))
                } else {
                    Task::done(Message::Capture(Step::Show(id, i + 1)))
                }
            }
        }
    }
}
