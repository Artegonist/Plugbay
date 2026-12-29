use super::*;
use iced::widget::column;

fn cells(d: &DeviceState) -> Vec<(&'static str, Option<u8>)> {
    let b = &d.battery;
    match d.model {
        Model::CmfWatch2Pro | Model::SonyXm5 => vec![("Заряд", b.device)],
        _ => vec![("Левый", b.left), ("Правый", b.right), ("Кейс", b.case)],
    }
}
fn section(p: Palette, name: &str, right: impl Into<View>) -> View {
    row![bold(name, 15, p.text), space().width(Fill), right.into()]
        .align_y(Center)
        .into()
}
fn line(p: Palette, label: &str, detail: &str, action: impl Into<View>) -> View {
    let mut caption = column![txt(label, 14, p.text)].spacing(4).width(Fill);
    if !detail.is_empty() {
        caption = caption.push(txt(detail, 12, p.muted));
    }
    row![caption, action.into()]
        .align_y(Center)
        .spacing(12)
        .into()
}
fn group(p: Palette, rows: Vec<View>) -> View {
    let mut content = column![].spacing(12);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            content = content.push(rule(p));
        }
        content = content.push(r);
    }
    panel(p, content).into()
}
impl App {
    fn connect(&self, p: Palette, d: &DeviceState) -> View {
        let busy = self.pending.blocks(&Action::Connect(d.id.clone()));
        if d.connection == Connection::Connecting {
            return control(p, "Подключение…", false, None);
        }
        let (title, action) = if connected(d) {
            ("Отключить", Action::Disconnect(d.id.clone()))
        } else {
            ("Подключить", Action::Connect(d.id.clone()))
        };
        control(
            p,
            title,
            !connected(d),
            (!busy).then_some(Message::Do(action)),
        )
    }
    fn card(&self, p: Palette, d: &DeviceState, add: bool) -> View {
        let mut info = column![bold(&d.name, 14, p.text)].spacing(4).width(Fill);
        if add || self.narrow() {
            info = info.push(badge(p, d));
        }
        let mut content = row![container(self.visuals.art(d, 48., false)).width(64), info]
            .spacing(12)
            .align_y(Center);
        if !add {
            if !self.narrow() {
                content = content.push(container(badge(p, d)).width(160));
            }
            content = content.push(
                container(if connected(d) {
                    charge(p, d.battery.device)
                } else {
                    txt("—", 13, p.muted)
                })
                .width(78),
            );
        }
        content = content.push(glyph(icon!("chevron"), 16., p.muted));
        let open = press(p, content, Color::TRANSPARENT, select(d))
            .width(Fill)
            .padding([6, 8]);
        if add {
            row![open, self.connect(p, d)]
                .spacing(12)
                .align_y(Center)
                .into()
        } else {
            open.into()
        }
    }
    fn device_list<'a>(
        &self,
        p: Palette,
        items: impl Iterator<Item = &'a DeviceState>,
        add: bool,
    ) -> View {
        let mut list = column![];
        for (i, d) in items.enumerate() {
            if i != 0 {
                list = list.push(rule(p));
            }
            list = list.push(self.card(p, d, add));
        }
        panel(p, list).padding([3, 12]).into()
    }
    fn empty(&self, p: Palette) -> View {
        let searching = self.state.scanning || self.pending.blocks(&Action::Scan);
        let (heading, sub) = if searching {
            (
                "Поиск устройств…",
                "Проверяем сопряжённые наушники и часы поблизости.",
            )
        } else if self.demo {
            ("Запуск эмулятора…", "Готовим виртуальные устройства.")
        } else {
            (
                "Подключите устройство",
                "Сначала подключите наушники в настройках Bluetooth или положите часы рядом с компьютером.",
            )
        };
        let mut content = column![
            glyph(icon!("radar"), 52., p.accent),
            bold(heading, 22, p.text),
            text(sub).size(14).color(p.secondary).align_x(Center)
        ]
        .spacing(16)
        .align_x(Center)
        .max_width(370);
        if !searching && !self.demo {
            content = content
                .push(control(p, "Начать поиск", true, Message::Do(Action::Scan)))
                .push(flat(
                    p,
                    txt("Попробовать эмулятор", 13, p.accent),
                    Message::Demo,
                ));
        }
        container(content).center_x(Fill).center_y(402).into()
    }
    fn levels(&self, p: Palette, d: &DeviceState) -> View {
        let mut bar = row![].spacing(15);
        for (label, value) in cells(d) {
            bar = bar.push(
                column![txt(label, 12, p.muted), charge(p, value)]
                    .width(Fill)
                    .spacing(6),
            );
        }
        bar.into()
    }
    fn controls(&self, p: Palette, d: &DeviceState, detail: bool) -> View {
        let title = if detail {
            row![badge(p, d), space().width(Fill), self.connect(p, d)].align_y(Center)
        } else {
            row![badge(p, d)]
        };
        let mut content = column![
            column![
                bold(&d.name, if self.narrow() { 22 } else { 24 }, p.text),
                title
            ]
            .spacing(8)
        ]
        .spacing(20)
        .width(Fill);
        if connected(d) {
            content = content.push(self.levels(p, d));
            if d.capabilities.anc {
                let busy = self
                    .pending
                    .blocks(&Action::Request(d.id.clone(), Command::ReadAnc));
                let choices = [
                    ("Подавление", Noise::On),
                    ("Прозрачность", Noise::Transparency),
                    ("Выкл.", Noise::Off),
                ];
                content = content.push(
                    column![
                        bold("Управление шумом", 13, p.text),
                        segments(
                            p,
                            choices
                                .into_iter()
                                .map(|(name, mode)| (
                                    name,
                                    Some(mode) == d.anc,
                                    cmd(d, Command::Anc(mode))
                                ))
                                .collect(),
                            busy
                        )
                    ]
                    .spacing(8),
                );
            }
            if d.capabilities.equalizer {
                let busy = self
                    .pending
                    .blocks(&Action::Request(d.id.clone(), Command::ReadEq));
                let modes: &[(&str, Equalizer)] = if d.model == Model::CmfBuds2Pro {
                    &[
                        ("Dirac", Equalizer::Dirac),
                        ("Поп", Equalizer::Pop),
                        ("Рок", Equalizer::Rock),
                        ("Классика", Equalizer::Classical),
                        ("Электроника", Equalizer::Electronic),
                        ("Вокал", Equalizer::Vocals),
                    ]
                } else {
                    &[
                        (
                            if d.model == Model::SonyXm5 {
                                "Выкл."
                            } else {
                                "Стандарт"
                            },
                            Equalizer::Default,
                        ),
                        ("Басы", Equalizer::Bass),
                        ("Высокие", Equalizer::Treble),
                    ]
                };
                let mut presets = column![bold("Эквалайзер", 13, p.text)].spacing(8);
                for group in modes.chunks(3) {
                    presets = presets.push(segments(
                        p,
                        group
                            .iter()
                            .map(|&(s, n)| (s, Some(n) == d.eq, cmd(d, Command::Eq(n))))
                            .collect(),
                        busy,
                    ));
                }
                content = content.push(presets);
            }
            if watch(d) {
                content = content.push(
                    column![bold("Цвет ремешка", 13, p.text), self.visuals.choices(p, d)]
                        .spacing(8),
                );
                if detail {
                    let sync = self
                        .pending
                        .blocks(&Action::Request(d.id.clone(), plugbay_bt::clock()));
                    let notify = self
                        .pending
                        .blocks(&Action::Request(d.id.clone(), Command::Notify(0)));
                    content = content.push(
                        row![
                            control(
                                p,
                                "Сверить время",
                                false,
                                (!sync).then(|| Message::Sync(d.id.clone()))
                            ),
                            control(
                                p,
                                "Тест уведомления",
                                false,
                                (!notify).then(|| Message::Notify(d.id.clone()))
                            )
                        ]
                        .spacing(10),
                    );
                }
            }
        } else if !self.demo {
            content = content.push(txt(
                "Подключите устройство, чтобы получить заряд и настройки.",
                14,
                p.secondary,
            ));
        } else {
            content = content.push(txt(
                "Подключите виртуальное устройство, чтобы продолжить проверку.",
                13,
                p.secondary,
            ));
        }
        if !detail {
            content = content.push(
                row![
                    self.connect(p, d),
                    space().width(Fill),
                    flat(
                        p,
                        row![
                            txt("Подробнее", 13, p.accent),
                            glyph(icon!("chevron"), 14., p.accent)
                        ]
                        .spacing(4)
                        .align_y(Center),
                        select(d)
                    )
                ]
                .align_y(Center),
            );
        }
        content.into()
    }
    fn showcase(&self, p: Palette, d: &DeviceState, detail: bool) -> View {
        let size = if self.narrow() {
            128.
        } else if detail {
            304.
        } else {
            302.
        };
        let mut left = column![self.visuals.art(d, size, detail)]
            .align_x(Center)
            .spacing(8);
        if detail && !self.visuals.software {
            let turned = self.visuals.angle.abs() > 0.1;
            let hint = row![
                glyph(icon!("turn"), 18., p.muted),
                txt(
                    if self.narrow() {
                        "Поворот мышью"
                    } else {
                        "Потяните для поворота"
                    },
                    12,
                    p.muted
                )
            ]
            .align_y(Center)
            .spacing(7);
            let mut action = None;
            if turned || self.visuals.enabled && connected(d) {
                let enabled = !self.visuals.playing();
                let msg = if turned {
                    Message::ResetView(d.id.clone())
                } else {
                    Message::Replay(d.id.clone())
                };
                action = Some(
                    press(
                        p,
                        row![
                            glyph(
                                icon!("rotate"),
                                14.,
                                if enabled { p.accent } else { p.muted }
                            ),
                            txt(
                                if turned {
                                    "Сбросить"
                                } else {
                                    "Повторить"
                                },
                                12,
                                if enabled { p.accent } else { p.muted }
                            )
                        ]
                        .align_y(Center)
                        .spacing(5),
                        Color::TRANSPARENT,
                        enabled.then_some(msg),
                    )
                    .padding([6, 8]),
                );
            }
            let actions: View = if self.narrow() {
                let mut layout = column![hint].align_x(Center).spacing(2);
                if let Some(action) = action {
                    layout = layout.push(action);
                }
                layout.into()
            } else {
                let mut layout = row![hint].align_y(Center);
                if let Some(action) = action {
                    layout = layout.push(action);
                }
                container(layout).center_y(30).into()
            };
            left = left.push(actions);
        }
        let controls = self.controls(p, d, detail);
        if self.narrow() {
            row![left.width(140), container(controls).width(Fill)]
                .spacing(16)
                .align_y(Center)
                .into()
        } else {
            row![
                left.width(FillPortion(10)),
                container(controls).width(FillPortion(11))
            ]
            .spacing(26)
            .align_y(Center)
            .into()
        }
    }
    pub(super) fn overview(&self, p: Palette) -> View {
        let Some(d) = self.current() else {
            return self.empty(p);
        };
        let mut body = column![self.showcase(p, d, false), space().height(5)].spacing(16);
        if self.state.devices.len() > 1 {
            body = body
                .push(section(
                    p,
                    "Другие устройства",
                    flat(
                        p,
                        txt("Все устройства", 13, p.accent),
                        Message::Go(Page::Devices),
                    ),
                ))
                .push(
                    self.device_list(
                        p,
                        self.state
                            .devices
                            .iter()
                            .filter(|other| other.id != d.id)
                            .take(3),
                        false,
                    ),
                );
        } else {
            body = body
                .push(section(
                    p,
                    "Последние события",
                    flat(
                        p,
                        txt("Все события", 13, p.accent),
                        Message::Go(Page::Activity),
                    ),
                ))
                .push(panel(p, self.events(p, 3, 0)));
        }
        body.into()
    }
    pub(super) fn devices(&self, p: Palette) -> View {
        if self.state.devices.is_empty() {
            return self.empty(p);
        }
        let filter = segments(
            p,
            ["Все", "Наушники", "Часы"]
                .into_iter()
                .enumerate()
                .map(|(i, s)| (s, i == self.filter as usize, Message::Filter(i as u8)))
                .collect(),
            false,
        );
        let q = self.query.trim().to_lowercase();
        let mut devices = self
            .state
            .devices
            .iter()
            .filter(|d| {
                (self.filter == 0 || self.filter == 1 + u8::from(watch(d)))
                    && d.name.to_lowercase().contains(&q)
            })
            .peekable();
        let results = if devices.peek().is_none() {
            container(
                column![
                    glyph(icon!("search"), 32., p.muted),
                    bold("Ничего не найдено", 16, p.text),
                    txt(
                        "Попробуйте изменить запрос или сбросить поиск и фильтр.",
                        13,
                        p.muted
                    ),
                    control(p, "Сбросить поиск и фильтр", false, Message::ResetFilters)
                ]
                .spacing(12)
                .align_x(Center),
            )
            .center_x(Fill)
            .center_y(180)
            .into()
        } else {
            self.device_list(p, devices, false)
        };
        column![
            row![
                container(filter).width(306),
                space().width(Fill),
                control(p, "Добавить", true, Message::Go(Page::Add))
            ]
            .align_y(Center),
            results
        ]
        .spacing(18)
        .into()
    }
    pub(super) fn details(&self, p: Palette) -> View {
        let Some(d) = self.current() else {
            return self.empty(p);
        };
        let mut info = vec![line(
            p,
            "Подключение",
            if self.demo {
                "Локальный эмулятор"
            } else {
                PLATFORM
            },
            txt(transport(d), 13, p.secondary),
        )];
        if connected(d) {
            let busy = self
                .pending
                .blocks(&Action::Request(d.id.clone(), Command::Battery));
            info.push(line(
                p,
                "Показания",
                &d.last_sync
                    .map(|time| format!("Обновлено в {}", when(time)))
                    .unwrap_or_default(),
                control(
                    p,
                    if busy {
                        "Обновление…"
                    } else {
                        "Обновить"
                    },
                    false,
                    (!busy).then(|| cmd(d, Command::Battery)),
                ),
            ));
        }
        let mut body = column![self.showcase(p, d, true), group(p, info)].spacing(22);
        if self.demo && connected(d) {
            let busy = self.pending.blocks(&Action::Level(d.id.clone(), 0, 0));
            let mut bars = row![].spacing(25);
            for (i, (label, value)) in cells(d).into_iter().enumerate() {
                let value = self
                    .preview
                    .as_ref()
                    .filter(|(id, n, _)| *n == i && id == &d.id)
                    .map(|(_, _, v)| *v)
                    .or(value);
                bars = bars.push(
                    column![
                        row![
                            txt(label, 13, p.secondary),
                            space().width(Fill),
                            txt(percent(value), 13, p.text)
                        ],
                        if busy {
                            container(txt("Ожидаем ответ…", 12, p.muted))
                                .height(16)
                                .into()
                        } else {
                            gauge(p, d, i, value)
                        }
                    ]
                    .width(Fill)
                    .spacing(7),
                );
            }
            body = body
                .push(column![bold("Заряд в эмуляторе", 14, p.text), panel(p, bars)].spacing(10));
        }
        if self.demo {
            body = body.push(self.emulator_scenarios(p, d));
        }
        body.into()
    }
    fn emulator_scenarios(&self, p: Palette, d: &DeviceState) -> View {
        let checking = self.pending.simulating(&d.id);
        let busy = self
            .pending
            .blocks(&Action::Simulate(d.id.clone(), MockScenario::SlowResponse));
        let mut content = column![txt(
            if checking {
                "Ожидаем ответ виртуального устройства. Управление им временно недоступно."
            } else if connected(d) {
                "Задержка сохраняет соединение. После таймаута или разрыва подключите устройство снова."
            } else {
                "Соединение закрыто. Подключите устройство снова, чтобы продолжить проверку."
            },
            13,
            p.secondary
        )]
        .spacing(12);
        if connected(d) {
            let mut actions = row![].spacing(8);
            for (title, scenario) in [
                ("Задержка 2 с", MockScenario::SlowResponse),
                ("Таймаут", MockScenario::Timeout),
                ("Разрыв связи", MockScenario::Disconnect),
            ] {
                actions = actions.push(control(
                    p,
                    title,
                    false,
                    (!busy).then(|| Message::Do(Action::Simulate(d.id.clone(), scenario))),
                ));
            }
            content = content.push(actions);
        } else {
            content = content.push(self.connect(p, d));
        }
        column![bold("Сценарии эмулятора", 14, p.text), panel(p, content)]
            .spacing(10)
            .into()
    }
    pub(super) fn settings(&self, p: Palette) -> View {
        let mut general = vec![line(
            p,
            "Тёмная тема",
            "",
            toggle(p, self.theme.mode == Mode::Dark, Message::Theme),
        )];
        if self.visuals.software {
            general.push(line(
                p,
                "Модели устройств",
                "Для поворота и анимации нужен графический ускоритель.",
                txt("Статичные", 13, p.muted),
            ));
        } else {
            general.push(line(
                p,
                "Анимация устройств",
                "Открывать кейс и плавно менять ракурс",
                toggle(p, self.visuals.enabled, Message::Motion),
            ));
        }
        if !self.demo {
            general.push(line(
                p,
                "Обновлять показания",
                "Каждые 30 секунд",
                toggle(p, self.poll, Message::Poll),
            ));
        }
        let mut mode = vec![line(
            p,
            "Режим эмулятора",
            "Семь виртуальных устройств без доступа к Bluetooth. Выбор сохранится после перезапуска.",
            toggle(p, self.demo, Message::Demo),
        )];
        if self.demo {
            mode.push(line(
                p,
                "Сбросить показания",
                "Вернуть исходный заряд и настройки устройств",
                control(p, "Сбросить", false, Message::ResetDemo),
            ));
        }
        column![
            bold("Общие", 15, p.text),
            group(p, general),
            space().height(4),
            bold("Устройства", 15, p.text),
            group(p, mode),
            line(
                p,
                "Plugbay",
                PLATFORM,
                txt(env!("CARGO_PKG_VERSION"), 12, p.muted)
            )
        ]
        .spacing(14)
        .into()
    }
    pub(super) fn add(&self, p: Palette) -> View {
        let searching = self.state.scanning || self.pending.blocks(&Action::Scan);
        let line = if self.demo {
            line(
                p,
                "Эмулятор включён",
                "Для поиска реальных устройств переключитесь на Bluetooth.",
                control(p, "Включить Bluetooth-режим", false, Message::Demo),
            )
        } else {
            line(
                p,
                "Поиск поблизости",
                "Сопрягите наушники в системе. При подключении часов подтвердите запрос на их экране.",
                control(
                    p,
                    if searching {
                        "Идёт поиск…"
                    } else {
                        "Начать поиск"
                    },
                    true,
                    (!searching).then_some(Message::Do(Action::Scan)),
                ),
            )
        };
        let mut body = column![panel(p, line)].spacing(18);
        if !self.state.devices.is_empty() {
            body = body.push(self.device_list(p, self.state.devices.iter(), true));
        }
        body.into()
    }
    pub(super) fn activity(&self, p: Palette) -> View {
        let filters = ["Все", "Подключения", "Заряд", "Настройки"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| (s, i == self.filter as usize, Message::Filter(i as u8)))
            .collect();
        column![
            container(segments(p, filters, false)).max_width(506),
            panel(p, self.events(p, 100, self.filter))
        ]
        .spacing(16)
        .into()
    }
    fn events(&self, p: Palette, limit: usize, filter: u8) -> View {
        let mut list = column![].spacing(3);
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
            if count > 0 {
                list = list.push(rule(p));
            }
            let line = row![
                glyph(icon, 18., ink),
                column![txt(heading, 14, p.text), txt(name, 12, p.muted)]
                    .spacing(4)
                    .width(Fill),
                txt(when(e.time), 12, p.muted),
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
}
