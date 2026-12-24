//! Предпросмотр главного экрана в исходной сетке Figma.
use crate::design_tokens::{
    FONT_FAMILY, Palette, TypeStyle, layout as l, radius, typography as ty,
};
use crate::theme::{Mode, Theme};
use iced::widget::{Stack, button, column, container, pin, row, scrollable, space, svg, text};
use iced::{
    Background, Border, Color, Element, Font, Length::Fill, Size, Task, Theme as IcedTheme,
};
use plugbay_bt::MockTransport;
use plugbay_core::{Connection, DeviceModel, DeviceState, NoiseControlMode, Snapshot};

#[derive(Debug, Clone, Copy)]
enum Message {
    ToggleSidebar,
    ToggleTheme,
    Overview,
    Details(usize),
    Anc(NoiseControlMode),
    Changed,
}

type View = Element<'static, Message>;

struct Preview {
    transport: MockTransport,
    state: Snapshot,
    theme: Theme,
    collapsed: bool,
    selected: Option<usize>,
}

pub fn run(transport: MockTransport) -> Result<(), String> {
    let theme = Theme::load().unwrap_or_else(|err| {
        eprintln!("plugbay: {err}. Использую тему Figma.");
        Theme::default()
    });
    iced::application(
        move || Preview::new(transport.clone(), theme),
        Preview::update,
        Preview::view,
    )
    .title("Plugbay · Демонстрация")
    .theme(|app: &Preview| match app.theme.mode {
        Mode::Dark => IcedTheme::Dark,
        Mode::Light => IcedTheme::Light,
    })
    .default_font(Font::with_name(FONT_FAMILY))
    .window_size(Size::new(l::WINDOW_WIDTH, l::WINDOW_HEIGHT))
    .run()
    .map_err(|e| e.to_string())
}

impl Preview {
    fn new(transport: MockTransport, theme: Theme) -> (Self, Task<Message>) {
        // watch объединяет быстрые изменения: каждый сигнал читает последний снимок.
        let updates = transport.store.subscribe();
        let events = iced::futures::stream::unfold(updates, |mut rx| async move {
            rx.changed().await.ok()?;
            Some(((), rx))
        });
        let state = transport.store.snapshot();
        (
            Self {
                transport,
                state,
                theme,
                collapsed: false,
                selected: None,
            },
            Task::run(events, |()| Message::Changed),
        )
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::ToggleSidebar => self.collapsed = !self.collapsed,
            Message::ToggleTheme => self.theme.toggle(),
            Message::Overview => self.selected = None,
            Message::Details(index) => self.selected = Some(index),
            Message::Anc(mode) => {
                if let Err(err) = self.transport.set_anc(mode) {
                    eprintln!("plugbay: {err}");
                }
            }
            Message::Changed => self.state = self.transport.store.snapshot(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.theme.palette();
        let sidebar = if self.collapsed {
            l::NAV_COLLAPSED
        } else {
            l::SIDEBAR
        };
        let device = self.selected.and_then(|i| self.state.devices.get(i));
        let body = if let Some(d) = device {
            details(p, d)
        } else {
            overview(p, &self.state)
        };
        let content = row![
            nav(p, self.collapsed, device.is_some(), self.state.bluetooth),
            space().width(l::CONTENT_LEFT),
            body,
            space().width(l::CONTENT_RIGHT)
        ]
        .width(sidebar + l::CONTENT_LEFT + l::CONTENT_WIDTH + l::CONTENT_RIGHT)
        .height(l::WINDOW_HEIGHT);
        container(
            scrollable(content)
                .direction(scrollable::Direction::Both {
                    horizontal: Default::default(),
                    vertical: Default::default(),
                })
                .width(Fill)
                .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style::default().background(p.background))
        .into()
    }
}

fn label(s: impl Into<String>, style: TypeStyle, color: Color) -> View {
    text(s.into())
        .font(style.font())
        .size(style.size)
        .color(color)
        .into()
}

fn tile(
    child: impl Into<View>,
    w: f32,
    h: f32,
    r: f32,
    fill: Color,
    stroke: Option<Color>,
) -> View {
    container(child)
        .width(w)
        .height(h)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: stroke.unwrap_or(Color::TRANSPARENT),
                width: if stroke.is_some() { l::STROKE } else { 0.0 },
                radius: r.into(),
            },
            ..Default::default()
        })
        .into()
}

fn icon(data: &'static [u8], size: f32, tint: Color) -> View {
    svg(svg::Handle::from_memory(data))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(tint) })
        .into()
}

fn click(child: impl Into<View>, msg: Message) -> View {
    button(child)
        .padding(0)
        .style(|_, _| button::Style {
            text_color: Color::WHITE,
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

fn at(x: f32, y: f32, child: impl Into<View>) -> View {
    pin(child).x(x).y(y).width(Fill).height(Fill).into()
}

fn scene(w: f32, h: f32, items: Vec<View>) -> View {
    Stack::with_children(items).width(w).height(h).into()
}

fn action(title: &str, w: f32, h: f32, fill: Color, ink: Color, msg: Message) -> View {
    click(
        tile(
            container(label(title, ty::MEDIUM_12, ink))
                .center_x(Fill)
                .center_y(Fill),
            w,
            h,
            radius::BUTTON,
            fill,
            None,
        ),
        msg,
    )
}

fn nav(p: Palette, collapsed: bool, detail: bool, bluetooth: bool) -> View {
    let width = if collapsed {
        l::NAV_COLLAPSED
    } else {
        l::SIDEBAR
    };
    let mut items = vec![at(
        if collapsed { 21.0 } else { l::BRAND_INSET },
        28.0,
        click(
            label(
                if collapsed { "PB" } else { "plugbay" },
                if collapsed {
                    ty::SEMIBOLD_13
                } else {
                    ty::BOLD_22
                },
                p.text,
            ),
            Message::ToggleSidebar,
        ),
    )];
    if !collapsed {
        items.extend([
            at(29., 58., label("CONNECTED DEVICES", ty::MEDIUM_9, p.muted)),
            at(28., 112., label("ПРОСТРАНСТВО", ty::MEDIUM_9, p.muted)),
        ]);
    }
    let entries: [(&str, &[u8]); 4] = [
        ("Обзор", include_bytes!("../assets/overview.svg")),
        ("Устройства", include_bytes!("../assets/devices.svg")),
        ("Активность", include_bytes!("../assets/activity.svg")),
        ("Настройки", include_bytes!("../assets/settings.svg")),
    ];
    for (i, (name, path)) in entries.into_iter().enumerate() {
        let selected = i == usize::from(detail);
        let (x, w, h, y) = if collapsed {
            (8., 56., 40., 114. + 48. * i as f32)
        } else if detail {
            (
                l::NAV_INSET,
                206.,
                l::NAV_ITEM_HEIGHT,
                136. + l::NAV_ITEM_STEP * i as f32,
            )
        } else {
            (l::NAV_INSET, 206., 42., [136., 186., 228., 270.][i])
        };
        let ink = if selected {
            if collapsed { p.nav_label } else { p.text }
        } else {
            p.muted
        };
        let mut entry = vec![at(
            if collapsed { 18. } else { 14. },
            10.,
            icon(path, l::NAV_ICON, ink),
        )];
        if !collapsed {
            entry.push(at(
                40.,
                12.,
                label(
                    name,
                    if selected {
                        ty::MEDIUM_13
                    } else {
                        ty::REGULAR_13
                    },
                    ink,
                ),
            ));
        }
        let fill = if selected {
            if collapsed { p.nav_active } else { p.selection }
        } else {
            Color::TRANSPARENT
        };
        let item = tile(scene(w, h, entry), w, h, radius::NAV_ITEM, fill, None);
        items.push(at(
            x,
            y,
            match i {
                0 => click(item, Message::Overview),
                1 => click(item, Message::Details(0)),
                _ => item,
            },
        ));
    }
    if collapsed {
        items.push(at(
            25.,
            757.,
            click(
                icon(include_bytes!("../assets/expand.svg"), 22., p.nav_muted),
                Message::ToggleSidebar,
            ),
        ));
        items.push(at(
            50.,
            763.,
            tile(space(), 8., 8., radius::DOT, p.online, None),
        ));
    } else {
        let os = if cfg!(target_os = "macos") {
            "macOS"
        } else {
            "Linux"
        };
        let status = if bluetooth {
            "включён"
        } else {
            "выключен"
        };
        items.push(at(
            16.,
            742.,
            click(
                tile(
                    scene(
                        206.,
                        58.,
                        vec![
                            at(14., 9., label("СИСТЕМА", ty::MEDIUM_9, p.muted)),
                            at(
                                14.,
                                28.,
                                label(format!("{os} · Bluetooth {status}"), ty::REGULAR_10, p.text),
                            ),
                            at(
                                175.,
                                19.,
                                icon(include_bytes!("../assets/collapse.svg"), 20., p.muted),
                            ),
                        ],
                    ),
                    206.,
                    58.,
                    radius::BUTTON,
                    p.system,
                    Some(p.border),
                ),
                Message::ToggleSidebar,
            ),
        ));
    }
    tile(
        scene(width, l::WINDOW_HEIGHT, items),
        width,
        l::WINDOW_HEIGHT,
        0.,
        if collapsed {
            p.nav_background
        } else {
            p.sidebar
        },
        None,
    )
}

fn charge(p: Palette, level: Option<u8>, w: f32, h: f32) -> View {
    let mut items = vec![tile(space(), w, h, radius::BATTERY, p.track, None)];
    if let Some(n @ 1..=100) = level {
        items.push(tile(
            space(),
            (w * f32::from(n) / 100.).round(),
            h,
            radius::BATTERY,
            p.highlight,
            None,
        ));
    }
    scene(w, h, items)
}
fn percent(value: Option<u8>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n}%"))
}
fn card(p: Palette, d: &DeviceState, index: usize) -> View {
    let (name, sub) = match d.model {
        DeviceModel::HuaweiFreeBuds5i => ("HUAWEI FreeBuds 5i", "FreeBuds 5i"),
        DeviceModel::CmfBuds2Pro => ("CMF Buds 2 Pro", "Беспроводные наушники"),
        DeviceModel::CmfWatch2Pro => ("CMF Watch 2 Pro", "Умные часы"),
    };
    let (status, dot, tint, x) = match d.connection {
        Connection::Connected => ("Подключены", p.online, p.online_icon, 208.),
        Connection::Nearby => ("Рядом", p.nearby, p.nearby_icon, 201.),
        Connection::Disconnected => ("Не подключены", p.offline, p.offline_icon, 201.),
    };
    let data: &[u8] = if d.model == DeviceModel::CmfWatch2Pro {
        include_bytes!("../assets/watch.svg")
    } else {
        include_bytes!("../assets/headphones.svg")
    };
    let pad = l::CARD_INSET;
    let content = scene(
        l::CARD_WIDTH,
        l::CARD_HEIGHT,
        vec![
            at(
                pad,
                pad,
                tile(
                    container(icon(data, l::DEVICE_GLYPH, tint))
                        .center_x(Fill)
                        .center_y(Fill),
                    l::DEVICE_ICON,
                    l::DEVICE_ICON,
                    radius::ICON,
                    p.icon_background,
                    None,
                ),
            ),
            at(
                x,
                26.,
                tile(
                    space(),
                    l::CONNECTION_DOT,
                    l::CONNECTION_DOT,
                    radius::DOT,
                    dot,
                    None,
                ),
            ),
            at(
                x + 10.,
                23.,
                label(
                    status,
                    ty::MEDIUM_9,
                    if d.connection == Connection::Connected {
                        p.highlight
                    } else {
                        p.muted
                    },
                ),
            ),
            at(pad, 83., label(name, ty::MEDIUM_15, p.text)),
            at(pad, 106., label(sub, ty::REGULAR_10, p.muted)),
            at(pad, 151., label("ЗАРЯД", ty::MEDIUM_8, p.muted)),
            at(
                255.,
                149.,
                label(percent(d.battery.device), ty::MEDIUM_10, p.text),
            ),
            at(
                pad,
                174.,
                charge(p, d.battery.device, l::BATTERY_WIDTH, l::BATTERY_HEIGHT),
            ),
            at(
                pad,
                196.,
                label("Настроить устройство  →", ty::MEDIUM_9, p.text),
            ),
        ],
    );
    click(
        tile(
            content,
            l::CARD_WIDTH,
            l::CARD_HEIGHT,
            radius::CARD,
            p.surface,
            Some(p.border),
        ),
        Message::Details(index),
    )
}

fn overview(p: Palette, state: &Snapshot) -> View {
    let cards = iced::widget::Row::with_children(
        state.devices.iter().enumerate().map(|(i, d)| card(p, d, i)),
    )
    .spacing(l::CARD_GAP);
    let status = if state.bluetooth {
        "Bluetooth активен"
    } else {
        "Bluetooth выключен"
    };
    let banner = tile(
        scene(
            l::CONTENT_WIDTH,
            l::BANNER_HEIGHT,
            vec![
                at(
                    18.,
                    18.,
                    tile(
                        space(),
                        l::STATUS_DOT,
                        l::STATUS_DOT,
                        radius::DOT,
                        if state.bluetooth {
                            p.highlight
                        } else {
                            p.offline
                        },
                        None,
                    ),
                ),
                at(38., 13., label(status, ty::MEDIUM_12, p.text)),
                at(
                    164.,
                    13.,
                    label("Поиск новых устройств выключен", ty::REGULAR_11, p.muted),
                ),
            ],
        ),
        l::CONTENT_WIDTH,
        l::BANNER_HEIGHT,
        radius::BUTTON,
        p.banner,
        Some(p.banner_border),
    );
    let mut activity = vec![
        at(
            l::PANEL_INSET,
            23.,
            label("НЕДАВНЯЯ АКТИВНОСТЬ", ty::MEDIUM_9, p.muted),
        ),
        at(
            l::PANEL_INSET,
            120.,
            tile(space(), 596., 1., 0., p.border, None),
        ),
    ];
    for (i, (symbol, event, time)) in [
        ("↗", "FreeBuds подключены", "Сегодня, 12:42"),
        ("◉", "Bluetooth включён", "Сегодня, 12:36"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 58. + i as f32 * l::EVENT_STEP;
        activity.extend([
            at(
                l::PANEL_INSET,
                y,
                tile(
                    container(label(symbol, ty::MEDIUM_14, p.highlight))
                        .center_x(Fill)
                        .center_y(Fill),
                    30.,
                    30.,
                    radius::NAV_ITEM,
                    p.icon_background,
                    None,
                ),
            ),
            at(66., y + 2., label(event, ty::MEDIUM_11, p.text)),
            at(66., y + 22., label(time, ty::REGULAR_9, p.muted)),
        ]);
    }
    let left = tile(
        scene(l::PANEL_LEFT, l::PANEL_HEIGHT, activity),
        l::PANEL_LEFT,
        l::PANEL_HEIGHT,
        radius::CARD,
        p.surface,
        Some(p.border),
    );
    let quick = |data: &'static [u8], name: &str| {
        tile(
            scene(
                278.,
                l::QUICK_HEIGHT,
                vec![
                    at(20., 15., icon(data, 18., p.action_icon)),
                    at(48., 17., label(name, ty::MEDIUM_11, p.text)),
                ],
            ),
            278.,
            l::QUICK_HEIGHT,
            radius::BUTTON,
            p.action,
            None,
        )
    };
    let right = tile(
        scene(
            l::PANEL_RIGHT,
            l::PANEL_HEIGHT,
            vec![
                at(
                    l::PANEL_INSET,
                    23.,
                    label("БЫСТРЫЕ ДЕЙСТВИЯ", ty::MEDIUM_9, p.muted),
                ),
                at(
                    18.,
                    52.,
                    quick(include_bytes!("../assets/find.svg"), "Найти устройства"),
                ),
                at(
                    18.,
                    118.,
                    quick(
                        include_bytes!("../assets/bluetooth.svg"),
                        "Параметры Bluetooth",
                    ),
                ),
                at(
                    l::PANEL_INSET,
                    200.,
                    label(
                        "Уровень заряда обновляется при подключении.",
                        ty::REGULAR_9,
                        p.muted,
                    ),
                ),
            ],
        ),
        l::PANEL_RIGHT,
        l::PANEL_HEIGHT,
        radius::CARD,
        p.surface,
        Some(p.border),
    );
    scene(
        l::CONTENT_WIDTH,
        l::WINDOW_HEIGHT,
        vec![
            at(
                0.,
                l::CONTENT_TOP,
                label("Среда, 24 декабря", ty::REGULAR_11, p.muted),
            ),
            at(0., 55., label("Устройства", ty::BOLD_28, p.text)),
            at(
                0.,
                94.,
                label(
                    "Состояние ваших устройств и быстрый доступ к настройкам.",
                    ty::REGULAR_12,
                    p.muted,
                ),
            ),
            at(
                810.,
                42.,
                tile(
                    scene(
                        l::ADD_WIDTH,
                        l::ADD_HEIGHT,
                        vec![at(
                            33.,
                            11.,
                            label("+  Добавить", ty::MEDIUM_12, p.on_primary),
                        )],
                    ),
                    l::ADD_WIDTH,
                    l::ADD_HEIGHT,
                    radius::BUTTON,
                    p.primary,
                    None,
                ),
            ),
            at(0., l::BODY_TOP, banner),
            at(0., 211., label("ВАШИ УСТРОЙСТВА", ty::MEDIUM_9, p.muted)),
            at(
                898.,
                211.,
                label(
                    format!("{} устройства", state.devices.len()),
                    ty::REGULAR_10,
                    p.muted,
                ),
            ),
            at(0., 236., cards),
            at(0., 488., row![left, right].spacing(l::PANEL_GAP)),
            at(
                0.,
                780.,
                action(
                    "Сменить тему",
                    136.,
                    30.,
                    p.action,
                    p.text,
                    Message::ToggleTheme,
                ),
            ),
        ],
    )
}

fn details(p: Palette, d: &DeviceState) -> View {
    let b = &d.battery;
    let mut info = column![label(d.model.name(), ty::BOLD_19, p.text)].spacing(12);
    for (name, level) in [
        ("Устройство", b.device),
        ("Левый", b.left),
        ("Правый", b.right),
        ("Зарядный кейс", b.case),
    ] {
        if level.is_some() {
            info = info
                .push(label(
                    format!("{name}    {}", percent(level)),
                    ty::REGULAR_11,
                    p.text,
                ))
                .push(charge(
                    p,
                    level,
                    l::DETAIL_BATTERY_WIDTH,
                    l::DETAIL_BATTERY_HEIGHT,
                ));
        }
    }
    if b == &Default::default() {
        info = info.push(label("Заряд неизвестен", ty::REGULAR_11, p.muted));
    }
    let mut controls = column![label("ШУМОПОДАВЛЕНИЕ", ty::MEDIUM_9, p.muted)].spacing(12);
    if let Some(current) = d.anc.filter(|_| d.connection == Connection::Connected) {
        for (mode, title) in [
            (NoiseControlMode::On, "Включено"),
            (NoiseControlMode::Transparency, "Прозрачность"),
            (NoiseControlMode::Off, "Выключено"),
        ] {
            let (fill, ink) = if mode == current {
                (p.primary, p.on_primary)
            } else {
                (p.action, p.text)
            };
            controls = controls.push(action(title, 276., 48., fill, ink, Message::Anc(mode)));
        }
    } else {
        controls = controls.push(label("Недоступно", ty::REGULAR_11, p.muted));
    }
    scene(
        l::CONTENT_WIDTH,
        l::WINDOW_HEIGHT,
        vec![
            at(
                0.,
                l::CONTENT_TOP,
                click(
                    label("← УСТРОЙСТВА", ty::REGULAR_11, p.muted),
                    Message::Overview,
                ),
            ),
            at(0., 55., label(d.model.name(), ty::BOLD_28, p.text)),
            at(
                0.,
                94.,
                label(
                    "Демонстрационные данные · Изменения действуют до закрытия окна.",
                    ty::REGULAR_12,
                    p.muted,
                ),
            ),
            at(
                0.,
                l::BODY_TOP,
                tile(
                    container(info).padding(l::DETAIL_INSET),
                    l::DETAIL_WIDTH,
                    l::DETAIL_HEIGHT,
                    radius::CARD,
                    p.surface,
                    Some(p.border),
                ),
            ),
            at(
                l::DETAIL_WIDTH + l::PANEL_GAP,
                l::BODY_TOP,
                tile(
                    container(controls).padding(l::DETAIL_INSET),
                    l::DETAIL_ACTIONS,
                    l::DETAIL_HEIGHT,
                    radius::CARD,
                    p.surface,
                    Some(p.border),
                ),
            ),
        ],
    )
}
