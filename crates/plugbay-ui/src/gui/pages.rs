use super::*;
use iced::widget::column;
fn title(p: Palette, name: &str, right: impl Into<View>) -> View {
    row![bold(name, 24, p.text), space().width(Fill), right.into()]
        .align_y(Center)
        .into()
}
fn section(p: Palette, name: &str, page: Page) -> View {
    row![
        bold(name, 17, p.text),
        space().width(Fill),
        flat(
            p,
            row![
                txt("Все", 13, p.accent),
                glyph(icon!("chevron"), 14., p.accent)
            ]
            .align_y(Center)
            .spacing(4),
            Message::Go(page)
        )
    ]
    .align_y(Center)
    .into()
}
fn kind(d: &DeviceState) -> &'static [u8] {
    if watch(d) {
        icon!("watch")
    } else {
        icon!("buds")
    }
}
fn tint(p: Palette, d: &DeviceState) -> Color {
    match d.model {
        Model::CmfWatch2Pro => p.nearby,
        Model::CmfBuds2Pro => p.iris,
        _ => p.accent,
    }
}
fn cells(d: &DeviceState) -> Vec<(&'static str, Option<u8>)> {
    let b = &d.battery;
    if watch(d) {
        vec![("Заряд", b.device)]
    } else {
        vec![("Левый", b.left), ("Правый", b.right), ("Кейс", b.case)]
    }
}
fn stats(p: Palette, d: &DeviceState, compact: bool) -> View {
    let mut values = row![].spacing(if compact { 10 } else { 20 });
    for (label, value) in cells(d) {
        let name = match (compact, label) {
            (true, "Левый") => "L",
            (true, "Правый") => "R",
            _ => label,
        };
        values = values.push(battery(
            p,
            name,
            value,
            if compact && !watch(d) { 9 } else { 16 },
            compact,
        ))
    }
    values.into()
}
fn connect(p: Palette, d: &DeviceState) -> View {
    if d.connection == Connection::Connecting {
        chip(
            bold("Подключение…", 13, p.nearby),
            fade(p.nearby, 0.12),
            18.,
        )
        .padding([8, 14])
        .into()
    } else if connected(d) {
        pill(
            p,
            icon!("power"),
            "Отключить",
            false,
            Message::Do(Action::Disconnect(d.id.clone())),
        )
    } else {
        pill(
            p,
            icon!("bt"),
            "Подключить",
            true,
            Message::Do(Action::Connect(d.id.clone())),
        )
    }
}
fn item(
    p: Palette,
    icon: &'static [u8],
    color: Color,
    label: &str,
    sub: &str,
    msg: Message,
) -> View {
    let child = row![
        tile(icon, color),
        column![bold(label, 14, p.text), txt(sub, 12, p.secondary)].spacing(4),
        space().width(Fill),
        glyph(icon!("chevron"), 16., p.muted)
    ]
    .spacing(12)
    .align_y(Center);
    press(p, child, Color::TRANSPARENT, msg)
        .padding([10, 4])
        .width(Fill)
        .into()
}
fn connection(d: &DeviceState) -> &'static str {
    match d.connection {
        Connection::Connecting => "Подключение…",
        Connection::Connected => "Подключены",
        Connection::Disconnected => "Отключены",
        Connection::Nearby => "Рядом",
    }
}
fn device_row(p: Palette, d: &DeviceState) -> View {
    let line = row![
        tile(kind(d), tint(p, d)),
        column![bold(&d.name, 14, p.text), txt(connection(d), 12, p.muted)].spacing(5),
        space().width(Fill),
        glyph(icon!("battery"), 19., p.highlight),
        digits(percent(d.battery.device), 13, p.text),
        glyph(icon!("chevron"), 16., p.muted)
    ]
    .spacing(10)
    .align_y(Center);
    press(p, line, Color::TRANSPARENT, select(d))
        .padding([9, 4])
        .width(Fill)
        .into()
}
impl App {
    fn split(&self, a: impl Into<View>, b: impl Into<View>) -> View {
        if self.narrow() {
            column![a.into(), b.into()].spacing(16).into()
        } else {
            row![a.into(), b.into()].spacing(16).into()
        }
    }
    fn empty(&self, p: Palette) -> View {
        let (heading, sub) = if self.state.scanning {
            (
                "Поиск устройств…",
                "Проверяем Bluetooth и сопряжённые наушники",
            )
        } else if self.demo {
            ("Запуск эмулятора…", "Подготовка виртуальных устройств")
        } else {
            (
                "Подключите устройство",
                "Сопрягите наушники в системе или включите часы рядом с компьютером",
            )
        };
        let mut content = column![
            tile(icon!("radar"), p.blue),
            bold(heading, 22, p.text),
            txt(sub, 14, p.secondary)
        ]
        .spacing(18)
        .align_x(Center);
        if !self.demo && !self.state.scanning {
            content = content.push(pill(
                p,
                icon!("search"),
                "Начать поиск",
                true,
                Message::Do(Action::Scan),
            ));
        }
        hero(p, content).center_x(Fill).center_y(350).into()
    }
    pub(super) fn overview(&self, p: Palette) -> View {
        let Some(d) = self.current() else {
            return self.empty(p);
        };
        let heading = title(
            p,
            "Обзор",
            pill(p, icon!("radar"), "Найти устройство", false, Message::Find),
        );
        let mut right = column![
            row![bold(&d.name, 23, p.text), space().width(Fill), badge(p, d)].align_y(Center),
            row![
                glyph(icon!("sound"), 17., p.accent),
                txt(transport(d), 13, p.secondary)
            ]
            .spacing(8)
            .align_y(Center),
            space().height(2),
            stats(p, d, false)
        ]
        .spacing(14)
        .width(Fill);
        if connected(d) && !watch(d) {
            right = right.push(
                row![
                    txt("Управление шумом", 13, p.secondary),
                    space().width(12),
                    anc(p, d, false)
                ]
                .align_y(Center),
            );
        }
        let mut foot = row![].align_y(Center).spacing(10);
        if self.demo && connected(d) {
            foot = foot
                .push(glyph(icon!("battery"), 22., p.secondary))
                .push(txt(
                    if watch(d) { "Часы" } else { "Левый" },
                    12,
                    p.secondary,
                ))
                .push(gauge(p, d, 0))
                .push(digits(
                    percent(d.battery.left.or(d.battery.device)),
                    12,
                    p.secondary,
                ))
        } else {
            foot = foot.push(connect(p, d)).push(space().width(Fill))
        }
        right = right.push(
            foot.push(space().width(14)).push(flat(
                p,
                row![
                    txt("Подробнее", 13, p.secondary),
                    glyph(icon!("chevron"), 16., p.muted)
                ]
                .spacing(8)
                .align_y(Center),
                select(d),
            )),
        );
        let picture = press(
            p,
            self.visuals.art(d, if self.narrow() { 178. } else { 232. }),
            Color::TRANSPARENT,
            select(d),
        )
        .width(if self.narrow() { Fill } else { FillPortion(2) })
        .padding(0);
        let feature = if self.narrow() {
            hero(p, column![picture, right].spacing(14))
        } else {
            hero(
                p,
                row![picture, container(right).width(FillPortion(3))]
                    .spacing(22)
                    .align_y(Center),
            )
        }
        .padding([16, 24]);
        let mut body = column![heading, feature].spacing(16);
        if connected(d) && !watch(d) {
            let mut cards = Vec::new();
            for (title, subtitle, icon, color, mode) in [
                (
                    "Фокус на работе",
                    "Шумоподавление",
                    icon!("radar"),
                    p.accent,
                    Noise::On,
                ),
                (
                    "Разговор",
                    "Прозрачность",
                    icon!("sound"),
                    p.blue,
                    Noise::Transparency,
                ),
                (
                    "Обычный режим",
                    "Отключить ANC",
                    icon!("power"),
                    p.iris,
                    Noise::Off,
                ),
            ] {
                cards.push(
                    panel(
                        p,
                        item(p, icon, color, title, subtitle, cmd(d, Command::Anc(mode))),
                    )
                    .padding([12, 14])
                    .into(),
                );
            }
            body = body
                .push(bold("Умные сценарии", 17, p.text))
                .push(self.grid(cards));
        }
        let mut others = column![section(p, "Другие устройства", Page::Devices)].spacing(8);
        for other in self
            .state
            .devices
            .iter()
            .filter(|other| other.id != d.id)
            .take(2)
        {
            others = others.push(device_row(p, other))
        }
        if self.state.devices.len() < 2 {
            others = others.push(item(
                p,
                icon!("plus"),
                p.accent,
                "Добавить устройство",
                "Поиск поблизости",
                Message::Go(Page::Add),
            ))
        }
        body.push(self.split(panel(p, others).padding(18), self.recent(p, 2)))
            .into()
    }
    fn grid(&self, cards: Vec<View>) -> View {
        let mut grid = column![].spacing(16);
        let mut line = row![].spacing(16);
        let count = if self.narrow() { 1 } else { 3 };
        let n = cards.len();
        for (i, card) in cards.into_iter().enumerate() {
            line = line.push(card);
            if (i + 1) % count == 0 || i + 1 == n {
                grid = grid.push(line);
                line = row![].spacing(16)
            }
        }
        grid.into()
    }
    fn card(&self, p: Palette, d: &DeviceState) -> View {
        let top = row![
            tile(kind(d), tint(p, d)),
            space().width(Fill),
            badge(p, d),
            glyph(icon!("chevron"), 16., p.muted)
        ]
        .spacing(7)
        .align_y(Center);
        let name = column![
            top,
            self.visuals.art(d, 94.),
            bold(&d.name, 17, p.text),
            txt(transport(d), 12, p.muted)
        ]
        .spacing(8);
        let mut card = column![
            press(p, name, Color::TRANSPARENT, select(d))
                .width(Fill)
                .padding(0),
            space().height(Fill),
            stats(p, d, true)
        ]
        .spacing(16);
        card = card.push(if connected(d) && !watch(d) {
            anc(p, d, true)
        } else {
            connect(p, d)
        });
        panel(p, card).padding(16).height(342).into()
    }
    pub(super) fn devices(&self, p: Palette) -> View {
        let mut body = column![title(
            p,
            "Устройства",
            container(segments(
                p,
                ["Все", "Наушники", "Часы"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, s)| (s, i == self.filter as usize, Message::Filter(i as u8)))
                    .collect()
            ))
            .width(316)
        )]
        .spacing(16);
        if self.state.devices.is_empty() {
            return body.push(self.empty(p)).into();
        }
        body = body.push(
            panel(
                p,
                row![
                    glyph(icon!("bt"), 20., p.blue),
                    bold(
                        if self.demo {
                            "Виртуальная сеть"
                        } else {
                            "Bluetooth"
                        },
                        14,
                        p.text
                    ),
                    dot(p.online, 6.),
                    space().width(Fill),
                    txt(
                        if self.demo {
                            "Виртуальная сеть · Emulator Mode"
                        } else {
                            "Bluetooth · реальный режим"
                        },
                        13,
                        p.secondary
                    )
                ]
                .spacing(12)
                .align_y(Center),
            )
            .padding([15, 18]),
        );
        let cards: Vec<View> = self
            .state
            .devices
            .iter()
            .filter(|d| {
                (self.filter == 0 || self.filter == 1 + u8::from(watch(d)))
                    && d.name
                        .to_lowercase()
                        .contains(&self.query.trim().to_lowercase())
            })
            .map(|d| self.card(p, d))
            .collect();
        if cards.is_empty() {
            body = body.push(txt(
                "Нет совпадений. Измените запрос или фильтр",
                14,
                p.muted,
            ))
        } else {
            body = body.push(self.grid(cards))
        }
        let actions = column![
            bold("Быстрые действия", 17, p.text),
            item(
                p,
                icon!("bt"),
                p.blue,
                "Параметры связи",
                "Транспорт и эмуляция",
                Message::Go(Page::Settings)
            ),
            item(
                p,
                icon!("plus"),
                p.mint,
                "Добавить устройство",
                "Поиск поблизости",
                Message::Go(Page::Add)
            )
        ]
        .spacing(8);
        body.push(self.split(self.recent(p, 2), panel(p, actions).padding(18)))
            .into()
    }
    pub(super) fn details(&self, p: Palette) -> View {
        let Some(d) = self.current() else {
            return self.empty(p);
        };
        let heading = row![
            flat(
                p,
                glyph(icon!("back"), 22., p.secondary),
                Message::Go(Page::Devices)
            ),
            glyph(kind(d), 24., tint(p, d)),
            bold(&d.name, 22, p.text),
            space().width(Fill),
            connect(p, d)
        ]
        .spacing(10)
        .align_y(Center);
        let art = self.visuals.art(d, if self.narrow() { 180. } else { 268. });
        let art: View =
            if self.visuals.enabled && d.model == Model::HuaweiFreeBuds5i && connected(d) {
                press(p, art, Color::TRANSPARENT, Message::Replay(d.id.clone()))
                    .padding(0)
                    .width(Fill)
                    .into()
            } else {
                art
            };
        let mut meter = column![art].spacing(18);
        if watch(d) {
            meter = meter.push(self.visuals.choices(p, d));
        }
        meter = meter.push(stats(p, d, false));
        if self.demo && connected(d) {
            meter = meter.push(bold("Заряд в эмуляторе", 15, p.text));
            for (index, (label, _)) in cells(d).into_iter().enumerate() {
                meter = meter.push(
                    row![
                        container(txt(label, 13, p.secondary)).width(68),
                        gauge(p, d, index)
                    ]
                    .align_y(Center),
                )
            }
        }
        let status = column![
            row![
                bold("Соединение", 17, p.text),
                space().width(Fill),
                badge(p, d)
            ]
            .align_y(Center),
            row![
                glyph(icon!("bt"), 18., p.blue),
                txt(transport(d), 14, p.secondary)
            ]
            .spacing(8)
            .align_y(Center),
            txt(
                if self.demo {
                    "Виртуальное устройство"
                } else {
                    PLATFORM
                },
                13,
                p.muted
            )
        ]
        .spacing(14);
        let mut tools = column![panel(p, status)].spacing(16).width(Fill);
        if connected(d) {
            if d.capabilities.anc {
                tools = tools.push(panel(
                    p,
                    column![bold("Управление шумом", 17, p.text), anc(p, d, false)].spacing(16),
                ))
            }
            if d.capabilities.equalizer {
                let presets = [
                    ("Стандарт", Equalizer::Default),
                    ("Басы", Equalizer::Bass),
                    ("Высокие", Equalizer::Treble),
                ];
                let opts = presets
                    .into_iter()
                    .map(|(s, n)| (s, d.eq == Some(n), cmd(d, Command::Eq(n))))
                    .collect();
                let mut eq = column![bold("Эквалайзер", 17, p.text), segments(p, opts)].spacing(16);
                if let Some(preset) = d.eq {
                    eq = eq.push(curve(p, preset))
                }
                tools = tools.push(panel(p, eq));
            }
            if watch(d) {
                tools = tools.push(panel(
                    p,
                    column![
                        bold("Управление часами", 17, p.text),
                        item(
                            p,
                            icon!("watch"),
                            p.iris,
                            "Синхронизировать время",
                            "Время и часовой пояс компьютера",
                            Message::Sync(d.id.clone())
                        ),
                        item(
                            p,
                            icon!("activity"),
                            p.blue,
                            "Тестовое уведомление",
                            "Отправить «Plugbay · Test»",
                            Message::Notify(d.id.clone())
                        )
                    ]
                    .spacing(12),
                ));
            }
            tools = tools.push(
                panel(
                    p,
                    row![
                        glyph(icon!("battery"), 20., p.highlight),
                        txt(
                            format!("Обновлено в {}", when(d.last_sync.unwrap_or(0))),
                            13,
                            p.secondary
                        ),
                        space().width(Fill),
                        pill(
                            p,
                            icon!("radar"),
                            "Обновить",
                            false,
                            cmd(d, Command::Battery)
                        )
                    ]
                    .spacing(9)
                    .align_y(Center),
                )
                .padding(14),
            );
        }
        column![heading, self.split(hero(p, meter), tools)]
            .spacing(16)
            .into()
    }
    pub(super) fn settings(&self, p: Palette) -> View {
        let setting = |s: &str, sub: &str, on, msg| {
            row![
                column![bold(s, 14, p.text), txt(sub, 12, p.secondary)]
                    .spacing(6)
                    .width(Fill),
                toggle(p, on, msg)
            ]
            .align_y(Center)
            .spacing(12)
        };
        let mut options = column![
            bold("Общие", 17, p.text),
            setting(
                "Тёмная тема",
                "Оформление текущего окна",
                self.theme.mode == Mode::Dark,
                Message::Theme
            ),
            setting(
                "Анимация устройств",
                "Открытие кейса и смена цвета часов",
                self.visuals.enabled,
                Message::Motion
            )
        ]
        .spacing(28);
        if !self.demo {
            options = options.push(setting(
                "Обновлять показания",
                "Раз в 30 секунд",
                self.poll,
                Message::Poll,
            ))
        }
        let info=column![bold("Транспорт",17,p.text),txt(if self.demo{"Локальный эмулятор"}else{PLATFORM},14,p.secondary),txt(if self.demo{"Виртуальные устройства работают без доступа к Bluetooth. При повторном запуске настройки сбрасываются."}else{"Наушники: Bluetooth Classic. Часы: BLE GATT. Для подключения часов подтвердите сопряжение на их экране."},14,p.muted),pill(p,icon!("devices"),"Устройства",false,Message::Go(Page::Devices))].spacing(18);
        let virtual_devices = column![
            row![
                dot(p.nearby, 6.),
                txt(
                    "HUAWEI FreeBuds 5i · заряд, ANC, эквалайзер",
                    12,
                    p.secondary
                )
            ]
            .spacing(8)
            .align_y(Center),
            row![
                dot(p.mint, 6.),
                txt("CMF Buds Pro 2 · заряд, ANC, эквалайзер", 12, p.secondary)
            ]
            .spacing(8)
            .align_y(Center),
            row![
                dot(p.iris, 6.),
                txt(
                    "CMF Watch Pro 2 · заряд, цвета корпуса и события",
                    12,
                    p.secondary
                )
            ]
            .spacing(8)
            .align_y(Center)
        ]
        .spacing(7);
        let mut emulator = column![
            row![
                column![
                    bold("Режим эмулятора", 15, p.text),
                    txt(
                        "Локальный симулятор с синтетическими показаниями для разработки, проверки интерфейса и скриншотов.",
                        13,
                        p.secondary
                    )
                ]
                .spacing(8)
                .width(Fill),
                toggle(p, self.demo, Message::Demo)
            ]
            .spacing(16)
            .align_y(Center),
            txt(
                "Режим нужен для разработки, проверки интерфейса и анимаций, а также скриншотов без Bluetooth-оборудования. Команды остаются локальными и не отправляются настоящим устройствам. Для обычного использования оставьте режим выключенным.",
                13,
                p.muted
            ),
            virtual_devices,
            txt(
                if self.demo {
                    "Сейчас активны все три виртуальных устройства. Состояние можно сбросить отдельно."
                } else {
                    "При включении появятся FreeBuds 5i, Watch Pro 2 и Buds Pro 2. Изначально режим выключен; CLI-флаг --mock включает его при запуске для скриптов."
                },
                12,
                p.secondary
            )
        ]
        .spacing(14);
        if self.demo {
            emulator = emulator.push(pill(
                p,
                icon!("power"),
                "Сбросить состояние эмулятора",
                false,
                Message::ResetDemo,
            ));
        }
        let emulator = panel(
            p,
            column![bold("Разработка и проверка", 17, p.text), emulator].spacing(16),
        );
        column![
            title(
                p,
                "Настройки",
                txt(
                    concat!("Plugbay   ·   ", env!("CARGO_PKG_VERSION")),
                    13,
                    p.muted
                )
            ),
            self.split(panel(p, options), panel(p, info)),
            emulator
        ]
        .spacing(20)
        .into()
    }
    pub(super) fn add(&self, p: Palette) -> View {
        let mut page = column![title(
            p,
            "Добавить устройство",
            flat(
                p,
                txt("К устройствам", 13, p.accent),
                Message::Go(Page::Devices)
            )
        )]
        .spacing(16);
        if self.demo {
            page=page.push(panel(p,column![bold("Доступны три виртуальных устройства",17,p.text),txt("Чтобы найти физическое устройство, переключитесь на Bluetooth и запустите поиск.",14,p.secondary),pill(p,icon!("bt"),"Перейти к Bluetooth",false,Message::Demo)].spacing(14)))
        } else if self.state.scanning {
            page = page.push(txt("Поиск устройств…", 14, p.secondary));
        } else {
            page=page.push(panel(p,column![bold("Поиск поблизости",17,p.text),txt("Сначала выполните сопряжение наушников в системе. Подключение часов запускает сопряжение и синхронизацию времени.",14,p.secondary),pill(p,icon!("search"),"Начать поиск",true,Message::Do(Action::Scan))].spacing(14)))
        }
        for d in &self.state.devices {
            page = page.push(
                panel(
                    p,
                    row![container(device_row(p, d)).width(Fill), connect(p, d)]
                        .spacing(12)
                        .align_y(Center),
                )
                .padding([8, 16]),
            )
        }
        page.into()
    }
    fn events(&self, p: Palette, limit: usize, filter: u8) -> View {
        let mut list = column![].spacing(8);
        let mut count = 0;
        for e in &self.state.activity {
            let (id, category, heading, icon, ink) = match &e.event {
                ActivityEvent::Connection { id, state } => (
                    Some(id),
                    1,
                    match state {
                        Connection::Connected => "Устройство подключено",
                        Connection::Connecting => "Подключение…",
                        Connection::Nearby => "Устройство рядом",
                        Connection::Disconnected => "Соединение закрыто",
                    }
                    .into(),
                    icon!("arrow"),
                    p.accent,
                ),
                ActivityEvent::ConnectionStep { id, label } => {
                    (Some(id), 1, label.clone(), icon!("bt"), p.blue)
                }
                ActivityEvent::Battery { id, battery } => (
                    Some(id),
                    2,
                    format!("Заряд · {}", percent(battery.device)),
                    icon!("battery"),
                    p.mint,
                ),
                ActivityEvent::NoiseControl { id, mode } => (
                    Some(id),
                    3,
                    match mode {
                        Noise::On => "Шумоподавление включено",
                        Noise::Off => "Шумоподавление выключено",
                        Noise::Transparency => "Режим прозрачности",
                    }
                    .into(),
                    icon!("sound"),
                    p.blue,
                ),
                ActivityEvent::Setting { id, label } => {
                    (Some(id), 3, label.clone(), icon!("sliders"), p.iris)
                }
                ActivityEvent::System { label } => (None, 3, label.clone(), icon!("info"), p.blue),
                ActivityEvent::Bluetooth { enabled } => (
                    None,
                    3,
                    if *enabled {
                        "Bluetooth включён"
                    } else {
                        "Bluetooth выключен"
                    }
                    .into(),
                    icon!("bt"),
                    p.blue,
                ),
            };
            if filter != 0 && category != filter {
                continue;
            }
            let d = self.state.devices.iter().find(|d| Some(&d.id) == id);
            let name = d.map_or("Plugbay", |d| d.name.as_str());
            let line = row![
                tile(icon, ink),
                column![txt(heading, 14, p.text), txt(name, 12, p.muted)]
                    .spacing(4)
                    .width(Fill),
                digits(when(e.time), 12, p.muted),
                glyph(icon!("chevron"), 16., p.muted)
            ]
            .spacing(12)
            .align_y(Center);
            list = list.push(
                press(
                    p,
                    line,
                    Color::TRANSPARENT,
                    d.map_or(Message::Go(Page::Settings), select),
                )
                .padding([9, 4])
                .width(Fill),
            );
            count += 1;
            if count == limit {
                break;
            }
        }
        if count == 0 {
            list = list.push(txt("Пока нет событий", 14, p.muted))
        }
        list.into()
    }
    fn recent(&self, p: Palette, n: usize) -> View {
        panel(
            p,
            column![
                section(p, "Последние события", Page::Activity),
                self.events(p, n, 0)
            ]
            .spacing(8),
        )
        .padding(18)
        .into()
    }
    pub(super) fn activity(&self, p: Palette) -> View {
        let opts = ["Все", "Подключения", "Заряд", "Система"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| (s, i == self.filter as usize, Message::Filter(i as u8)))
            .collect();
        column![
            title(p, "Активность", txt("Текущий сеанс", 13, p.secondary)),
            container(segments(p, opts)).max_width(560),
            panel(p, self.events(p, 100, self.filter))
        ]
        .spacing(18)
        .into()
    }
}
/// Schematic preset shape, not device telemetry or a measured frequency response.
fn curve(p: Palette, eq: Equalizer) -> View {
    let points = match eq {
        Equalizer::Default => [34, 34, 34, 34, 34, 34],
        Equalizer::Bass => [13, 15, 29, 36, 37, 38],
        Equalizer::Treble => [38, 37, 36, 29, 15, 13],
    };
    let mut bars = row![].spacing(4);
    for (i, y) in points.into_iter().enumerate() {
        bars = bars.push(
            column![
                space().height(y as f32),
                chip(space(), p.highlight, 3.).width(Fill).height(4),
                space().height((50 - y) as f32),
                digits(["60", "250", "1k", "3k", "8k", "16k"][i], 11, p.muted)
            ]
            .align_x(Center)
            .width(Fill),
        )
    }
    chip(bars, p.well, 12.).padding(14).width(Fill).into()
}
