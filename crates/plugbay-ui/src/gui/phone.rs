use super::*;
use iced::widget::column;
use plugbay_history::{Dashboard, Watch};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub(super) enum Event {
    Choose,
    Chosen(Option<PathBuf>),
    Loaded(Result<Dashboard, String>),
    Imported(Result<Dashboard, String>),
    Select(usize),
    Help,
    Start,
    Started(Result<plugbay_sync::Receiver, String>),
    Stop,
    Tick,
    Address(std::net::Ipv4Addr),
    CopyLink,
}

#[derive(Default)]
pub(super) struct State {
    pub dashboard: Dashboard,
    pub selected: usize,
    pub busy: bool,
    pub error: Option<String>,
    pub imported: bool,
    pub show_help: bool,
    pub receiver: Option<plugbay_sync::Receiver>,
    pub address: Option<std::net::Ipv4Addr>,
    pub revision: u64,
}

fn archive() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let root = std::env::home_dir().map(|p| p.join("Library/Application Support"));
    #[cfg(not(target_os = "macos"))]
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")));
    root.map(|p| p.join("plugbay/watch-history.sqlite3"))
        .ok_or_else(|| "Не удалось определить каталог истории".into())
}

fn stamp(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp_millis(timestamp).map_or_else(
        || "—".into(),
        |t| {
            t.with_timezone(&Local)
                .format("%d.%m.%Y · %H:%M")
                .to_string()
        },
    )
}

fn duration(seconds: u64) -> String {
    format!("{} ч {} мин", seconds / 3600, seconds / 60 % 60)
}

fn metric(p: Palette, label: &str, value: String, detail: String) -> View {
    panel(
        p,
        column![
            txt(label, 12, p.secondary),
            bold(value, 23, p.text),
            txt(detail, 11, p.muted)
        ]
        .spacing(7),
    )
    .width(Fill)
    .height(144)
    .into()
}

impl App {
    pub(super) fn load_phone(&mut self) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        self.phone.busy = true;
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| plugbay_history::load(&archive()?))
                    .await
                    .unwrap_or_else(|_| Err("Не удалось загрузить историю".into()))
            },
            |result| Message::Phone(Event::Loaded(result)),
        )
    }

    pub(super) fn update_phone(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Start if !self.demo && !self.phone.busy && self.phone.receiver.is_none() => {
                self.phone.busy = true;
                self.phone.error = None;
                return Task::perform(
                    async { plugbay_sync::Receiver::start(archive()?).await },
                    |r| Message::Phone(Event::Started(r)),
                );
            }
            Event::Started(result) if !self.demo => {
                self.phone.busy = false;
                match result {
                    Ok(receiver) => {
                        self.phone.address = receiver.addresses().first().copied();
                        self.phone.receiver = Some(receiver);
                        self.phone.revision = 0;
                    }
                    Err(error) => self.phone.error = Some(error),
                }
            }
            Event::Stop => {
                self.phone.receiver = None;
                self.phone.address = None;
            }
            Event::Address(address) => self.phone.address = Some(address),
            Event::CopyLink => {
                if let Some(receiver) = &self.phone.receiver
                    && let Some(address) = self.phone.address
                    && let Some(link) = receiver.pairing_url(address)
                {
                    return iced::clipboard::write(link);
                }
            }
            Event::Tick if !self.demo && !self.phone.busy => {
                if let Some(receiver) = &self.phone.receiver {
                    let status = receiver.status();
                    if status.revision != self.phone.revision {
                        self.phone.revision = status.revision;
                        return self.load_phone();
                    }
                }
            }
            Event::Choose if !self.demo && !self.phone.busy => {
                self.phone.busy = true;
                self.phone.error = None;
                self.phone.imported = false;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Экспериментально · история часов")
                            .add_filter(
                                "База активности Gadgetbridge",
                                &["db", "sqlite", "sqlite3"],
                            )
                            .add_filter("Plugbay / FMC Companion", &["json"])
                            .add_filter("Все файлы", &["*"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    |path| Message::Phone(Event::Chosen(path)),
                );
            }
            Event::Chosen(Some(path)) if !self.demo => {
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            plugbay_history::import(&path, &archive()?)
                        })
                        .await
                        .unwrap_or_else(|_| Err("Не удалось завершить импорт".into()))
                    },
                    |result| Message::Phone(Event::Imported(result)),
                );
            }
            Event::Imported(result) if !self.demo => self.phone.finish(result, true),
            Event::Loaded(result) if !self.demo => self.phone.finish(result, false),
            Event::Select(index) => self.phone.selected = index,
            Event::Help => self.phone.show_help = !self.phone.show_help,
            Event::Chosen(None) => self.phone.busy = false,
            _ => {}
        }
        Task::none()
    }

    pub(super) fn phone(&self, p: Palette) -> View {
        let show_help = self.phone.show_help || self.phone.dashboard.watches.is_empty();
        let mut controls = row![control(
            p,
            if self.phone.busy {
                "Подождите…"
            } else {
                "Импортировать .db / .json"
            },
            true,
            (!self.demo && !self.phone.busy).then_some(Message::Phone(Event::Choose)),
        )]
        .spacing(8);
        if !self.phone.dashboard.watches.is_empty() {
            controls = controls.push(control(
                p,
                if show_help {
                    "Скрыть инструкцию"
                } else {
                    "Как перенести историю"
                },
                false,
                Message::Phone(Event::Help),
            ));
        }
        let mut transfer = column![
            bold("Импорт файла · Gadgetbridge и Companion", 15, p.text),
            controls.wrap()
        ]
        .spacing(10);
        if show_help {
            transfer = transfer
                .push(txt("Gadgetbridge на Android: синхронизируйте часы, создайте Database export базы активности и перенесите .db на компьютер.", 13, p.text))
                .push(txt("Plugbay Companion на iPhone: прочитайте выбранный источник и сохраните JSON-файл. Его тоже можно открыть здесь.", 13, p.text));
        }
        transfer = transfer.push(txt(
            if self.demo {
                "Эмулятор: пример данных. Для импорта выключите его в настройках."
            } else {
                "История хранится на этом компьютере. Исходный файл читается без изменений."
            },
            12,
            p.muted,
        ));
        let mut content = column![
            row![
                bold("История часов", 22, p.text),
                chip(
                    txt("Экспериментально", 12, p.accent),
                    fade(p.accent, 0.10),
                    6.
                )
                .padding([5, 8])
            ]
            .spacing(12)
            .align_y(Center)
            .wrap(),
            txt(
                "Gadgetbridge на Android и Plugbay Companion на iPhone. Часы работают с телефоном.",
                14,
                p.secondary
            ),
        ]
        .spacing(14);
        if let Some(error) = &self.phone.error {
            content = content.push(
                chip(txt(error, 13, p.low), fade(p.low, 0.09), 8.)
                    .padding(12)
                    .width(Fill),
            );
        }
        if self.phone.imported {
            content = content.push(txt(
                "История сохранена на этом компьютере.",
                13,
                p.highlight,
            ));
        }
        if self.phone.dashboard.watches.len() > 1 {
            let mut choices = row![].spacing(8);
            for (index, watch) in self.phone.dashboard.watches.iter().enumerate() {
                choices = choices.push(control(
                    p,
                    &format!("{} · {}", watch.name, index + 1),
                    self.phone.selected == index,
                    Message::Phone(Event::Select(index)),
                ));
            }
            content = content.push(choices.wrap());
        }
        if let Some(watch) = self.phone.dashboard.watches.get(self.phone.selected) {
            content = content.push(self.phone_watch(p, watch));
        } else {
            content = content.push(panel(p, column![bold("История ещё не получена", 16, p.text), txt("Подключите iPhone или импортируйте файл. Здесь появятся шаги, пульс и сон с датами измерений. Заряд доступен в экспорте Gadgetbridge, если он записан.", 13, p.secondary)].spacing(8)));
        }
        content
            .push(self.phone_receiver(p))
            .push(panel(p, transfer))
            .into()
    }

    fn phone_receiver(&self, p: Palette) -> View {
        let mut body = column![
            bold("iPhone · Plugbay Companion и FMC", 16, p.text),
            txt(
                "Экспериментально · передача по локальной сети",
                12,
                p.accent
            )
        ]
        .spacing(10);
        if let Some(receiver) = &self.phone.receiver {
            let status = receiver.status();
            if let Some(phone) = status.phone {
                body = body.push(txt(format!("Подключён: {phone}"), 13, p.text));
                body = body.push(txt(
                    status.received_at.map_or_else(
                        || "Ожидание первой отправки истории с телефона".into(),
                        |t| format!("Последняя доставка: {}", stamp(t)),
                    ),
                    12,
                    p.secondary,
                ));
            } else if status.expired {
                body = body.push(txt(
                    "Код истёк. Выключите приёмник и включите его снова.",
                    13,
                    p.secondary,
                ));
            } else if let Some(address) = self.phone.address {
                let addresses =
                    iced::widget::pick_list(receiver.addresses().to_vec(), Some(address), |a| {
                        Message::Phone(Event::Address(a))
                    });
                body = body.push(
                    row![txt("Адрес компьютера", 12, p.secondary), addresses]
                        .spacing(12)
                        .align_y(Center),
                );
                if let Some(url) = receiver.pairing_url(address)
                    && let Ok(code) = qrcode::QrCode::new(url.as_bytes())
                {
                    let svg = code
                        .render::<qrcode::render::svg::Color>()
                        .min_dimensions(230, 230)
                        .build();
                    body = body.push(
                        iced::widget::svg(iced::widget::svg::Handle::from_memory(svg.into_bytes()))
                            .width(230)
                            .height(230),
                    );
                }
                body = body.push(txt("Откройте Plugbay Companion на iPhone → Сканировать QR. Код действует 5 минут; отправка — по кнопке в приложении телефона.", 12, p.secondary));
                body = body.push(control(
                    p,
                    "Скопировать ссылку подключения",
                    false,
                    Message::Phone(Event::CopyLink),
                ));
            }
            if let Some(error) = status.error {
                body = body.push(txt(error, 13, p.low));
            }
            body = body.push(control(
                p,
                "Выключить приёмник",
                false,
                Message::Phone(Event::Stop),
            ));
        } else {
            body = body.push(txt("Включите приёмник и сканируйте QR в приложении телефона. История доступна из выбранного источника Apple Health. В FMC нужен модуль Plugbay из исходников проекта.", 13, p.secondary));
            body = body.push(control(
                p,
                "Подключить телефон",
                true,
                (!self.demo && !self.phone.busy).then_some(Message::Phone(Event::Start)),
            ));
        }
        panel(p, body).into()
    }

    fn phone_watch(&self, p: Palette, watch: &Watch) -> View {
        let reading = |value: Option<plugbay_history::Reading>, suffix: &str| {
            value.map_or_else(|| "Нет данных".into(), |v| format!("{}{suffix}", v.value))
        };
        let time = |value: Option<plugbay_history::Reading>| {
            value.map_or_else(|| "В экспорте нет измерения".into(), |v| stamp(v.timestamp))
        };
        let steps = metric(
            p,
            if watch.phone_days {
                "Шаги · за день"
            } else {
                "Шаги · счётчик"
            },
            reading(watch.steps, ""),
            time(watch.steps),
        );
        let pulse = metric(
            p,
            "Пульс",
            reading(watch.heart_rate, " уд/мин"),
            time(watch.heart_rate),
        );
        let sleep = metric(
            p,
            "Сон · записанные стадии",
            watch
                .sleep
                .as_ref()
                .and_then(|s| s.recorded_seconds)
                .map_or_else(|| "Нет данных".into(), duration),
            watch.sleep.as_ref().map_or_else(
                || "В экспорте нет сессии сна".into(),
                |s| format!("{}\nдо {}", stamp(s.start), stamp(s.end)),
            ),
        );
        let battery = metric(p, "Заряд", reading(watch.battery, "%"), time(watch.battery));
        let metrics: View = if self.narrow() {
            column![
                row![steps, pulse].spacing(12),
                row![sleep, battery].spacing(12)
            ]
            .spacing(12)
            .into()
        } else {
            row![steps, pulse, sleep, battery].spacing(12).into()
        };
        let mut days = column![
            row![
                container(bold("Дата", 12, p.secondary)).width(Fill),
                container(bold("Счётчик шагов", 12, p.secondary)).width(Fill),
                container(bold("Последний пульс", 12, p.secondary)).width(Fill)
            ]
            .spacing(8)
        ]
        .spacing(9);
        for day in watch.days.iter().rev() {
            days = days.push(rule(p)).push(
                row![
                    container(txt(&day.date, 13, p.text)).width(Fill),
                    container(txt(
                        day.steps.map_or_else(|| "—".into(), |v| v.to_string()),
                        13,
                        p.text
                    ))
                    .width(Fill),
                    container(txt(
                        day.heart_rate
                            .map_or_else(|| "—".into(), |v| format!("{v} уд/мин")),
                        13,
                        p.text
                    ))
                    .width(Fill)
                ]
                .spacing(8),
            );
        }
        let mut body = column![
            bold(&watch.name, 17, p.text),
            txt(format!("{} · получено {} · последнее измерение {}", watch.source, stamp(watch.imported_at), stamp(watch.latest_measurement)), 12, p.secondary),
            metrics,
            bold("7 дней до последнего измерения", 15, p.text),
            txt(if watch.phone_days { "Шаги — дневной итог выбранного источника, рассчитанный на телефоне. Даты шагов — по календарю телефона; время измерений — по часовому поясу компьютера. Пустые данные не стирают прежнюю историю." } else { "Шаги — последнее показание накопительного счётчика за день. Даты — в часовом поясе компьютера. Это сохранённая история, а не текущая связь с часами." }, 12, p.muted),
            panel(p, days),
        ].spacing(12);
        if watch.skipped > 0 {
            body = body.push(txt(
                format!(
                    "Пропущено некорректных или неизвестных измерений: {}",
                    watch.skipped
                ),
                12,
                p.muted,
            ));
        }
        body.into()
    }
}

impl State {
    fn finish(&mut self, result: Result<Dashboard, String>, imported: bool) {
        self.busy = false;
        match result {
            Ok(dashboard) => {
                self.dashboard = dashboard;
                self.selected = self
                    .selected
                    .min(self.dashboard.watches.len().saturating_sub(1));
                self.error = None;
                self.imported = imported;
            }
            Err(error) => {
                self.error = Some(error);
                self.imported = false;
            }
        }
    }
    pub(super) fn demo() -> Self {
        use plugbay_history::{Day, Reading, Sleep};
        let now = chrono::Utc::now().timestamp_millis();
        let reading = |value| {
            Some(Reading {
                timestamp: now - 3_600_000,
                value,
            })
        };
        let days = [6420, 5180, 9040, 7300, 4110, 8640, 7820]
            .into_iter()
            .enumerate()
            .map(|(index, steps)| Day {
                date: (chrono::Local::now().date_naive() - chrono::Days::new(6 - index as u64))
                    .to_string(),
                steps: Some(steps),
                heart_rate: Some(64 + index as u32),
            })
            .collect();
        Self {
            dashboard: Dashboard {
                experimental: true,
                watches: vec![Watch {
                    name: "CMF Watch Pro 2 · пример".into(),
                    source: "Gadgetbridge".into(),
                    phone_days: false,
                    imported_at: now,
                    latest_measurement: now - 3_600_000,
                    steps: reading(7820),
                    heart_rate: reading(70),
                    battery: reading(68),
                    sleep: Some(Sleep {
                        start: now - 40_000_000,
                        end: now - 12_000_000,
                        recorded_seconds: Some(25_800),
                    }),
                    days,
                    records: 750,
                    skipped: 0,
                }],
            },
            ..Self::default()
        }
    }
}
