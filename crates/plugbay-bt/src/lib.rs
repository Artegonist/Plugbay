//! Host sessions, a bounded worker for iced, and interchangeable wire transports.
pub mod adapter;
mod error;
#[cfg(feature = "native")]
mod hid;
mod mock;
mod power;
use power::SuspendTime;
#[cfg(feature = "native")]
mod radio;
pub use error::TransportError;
pub use mock::{MockScenario, MockTransport};
use plugbay_core::Protocol;
use plugbay_core::{
    ActivityEvent as Event, BatteryInfo, Command, Connection, DeviceId, DeviceModel as Model,
    DeviceState, Report, Snapshot, Store, now,
};
use plugbay_protocols::drivers::{Buds, FreeBuds, Watch};
pub use plugbay_protocols::{DeviceDriver, Transport};
#[cfg(feature = "native")]
pub use radio::PLATFORM;
/// One native adapter for explicit, headless hardware diagnostics on its owning thread.
#[cfg(feature = "native")]
pub fn native_adapter() -> impl adapter::RadioAdapter {
    radio::Radio::default()
}
use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, TransportError>;

pub fn clock() -> Command {
    let t = chrono::Local::now();
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&(t.timestamp() as i32).to_be_bytes());
    bytes[4..].copy_from_slice(&(t.offset().local_minus_utc() * 1000).to_be_bytes());
    Command::Sync(bytes)
}

enum Link {
    Virtual(MockTransport),
    Native(Box<dyn Transport>),
}
impl Link {
    fn transport(&mut self) -> &mut dyn Transport {
        match self {
            Self::Virtual(m) => m,
            Self::Native(t) => t.as_mut(),
        }
    }
}
/// Keep the budget separate from the mutable link so native waits can re-check it.
struct Budget<'a> {
    deadline: Instant,
    attempt: Option<&'a Cancellation>,
    suspend: SuspendTime,
}
impl Budget<'_> {
    fn remaining(&self) -> io::Result<Duration> {
        self.remaining_at(Instant::now(), SuspendTime::sample())
    }
    fn remaining_at(&self, now: Instant, current: SuspendTime) -> io::Result<Duration> {
        Cancellation::check(self.attempt)?;
        if self.suspend.resumed(current) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.deadline
            .checked_duration_since(now)
            .filter(|d| !d.is_zero())
            .ok_or(io::ErrorKind::TimedOut.into())
    }
}
struct Exchange<'a> {
    link: &'a mut dyn Transport,
    budget: Budget<'a>,
}
impl<'a> Exchange<'a> {
    fn new(link: &'a mut dyn Transport, attempt: Option<&'a Cancellation>, seconds: u64) -> Self {
        Self {
            link,
            budget: Budget {
                deadline: Instant::now() + Duration::from_secs(seconds),
                attempt,
                suspend: SuspendTime::sample(),
            },
        }
    }
}
impl Transport for Exchange<'_> {
    fn deadline(&self) -> Option<Instant> {
        Some(self.budget.deadline)
    }
    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        let budget = &self.budget;
        self.link.write_with(frame, &|| budget.remaining())?;
        budget.remaining().map(drop)
    }
    fn read(&mut self) -> io::Result<Vec<u8>> {
        let budget = &self.budget;
        let reply = self.link.read_with(&|| budget.remaining())?;
        budget.remaining()?;
        Ok(reply)
    }
    fn settle(&mut self, delay: Duration) {
        if let Ok(remaining) = self.budget.remaining() {
            self.link.settle(delay.min(remaining));
        }
    }
}

struct Session {
    link: Link,
    driver: Box<dyn DeviceDriver>,
    usb: bool,
    suspend: SuspendTime,
}
impl Session {
    fn new(
        model: Model,
        mut link: Link,
        mut step: impl FnMut(&str),
        attempt: Option<&Cancellation>,
    ) -> Result<Self> {
        // Pairing can require a physical confirmation lasting up to a minute.
        let budget = if model.protocol() == Protocol::Watch {
            90
        } else {
            20
        };
        let mut exchange = Exchange::new(link.transport(), attempt, budget);
        let driver: Box<dyn DeviceDriver> = match model.protocol() {
            Protocol::Huawei(_) => Box::new(FreeBuds(model)),
            Protocol::MdrV1 => {
                step("Чтение версии Sony MDR v1");
                Box::new(plugbay_protocols::sony::Xm5::open_v1(&mut exchange)?)
            }
            Protocol::MdrV2 => {
                step("Чтение функций Sony MDR v2");
                Box::new(plugbay_protocols::sony::Xm5::open_for(
                    &mut exchange,
                    model,
                )?)
            }
            Protocol::NtLink(_) => {
                let mut buds = Buds::new(model);
                buds.activate(&mut exchange)?;
                Box::new(buds)
            }
            Protocol::GalaxyStandard | Protocol::GalaxyNew => {
                Box::new(plugbay_protocols::galaxy::Galaxy(model))
            }
            Protocol::Soundcore => Box::new(plugbay_protocols::soundcore::profile(model)?),
            Protocol::HeyMelody | Protocol::Rcsp | Protocol::EarFun => {
                Box::new(plugbay_protocols::earbuds::Earbuds::new(model)?)
            }
            Protocol::Realme => {
                step("Чтение функций realme Link");
                Box::new(plugbay_protocols::realme::Buds::open(model, &mut exchange)?)
            }
            Protocol::Bose => Box::new(plugbay_protocols::bose::Bmap::open(model, &mut exchange)?),
            Protocol::Jbl | Protocol::Tozo => Box::new(plugbay_protocols::gatt::Headphones::open(
                model,
                &mut exchange,
            )?),
            #[cfg(feature = "native")]
            Protocol::UsbHid => Box::new(hid::Battery),
            Protocol::Watch => {
                step("Сопряжение: подтвердите запрос на часах");
                let mut watch = Watch::pair(&mut exchange, rand::random())?;
                step("Синхронизация времени");
                watch.execute(&mut exchange, clock())?;
                Box::new(watch)
            }
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        let suspend = exchange.budget.suspend;
        Ok(Self {
            link,
            driver,
            usb: model == Model::UsbHeadset,
            suspend,
        })
    }
    fn request(&mut self, op: Command, attempt: Option<&Cancellation>) -> Result<Report> {
        if !self.driver.capabilities().supports(op) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let mut exchange = Exchange::new(self.link.transport(), attempt, 15);
        // A multi-device Refresh can span suspend between two wire operations.
        // USB sessions survive sleep, but an in-flight HID query must still stop.
        if !self.usb {
            exchange.budget.suspend = self.suspend;
        }
        self.driver.execute(&mut exchange, op).map_err(|e| {
            if self.usb {
                TransportError::Usb(e)
            } else {
                e.into()
            }
        })
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Connect(DeviceId),
    Disconnect(DeviceId),
    Request(DeviceId, Command),
    /// Change one virtual cell without replaying stale readings from the UI.
    Level(DeviceId, usize, u8),
    /// Exercise one connected virtual peer; native transports reject this action.
    Simulate(DeviceId, MockScenario),
    Scan,
    Refresh,
}

struct Retry {
    failures: u8,
    until: Instant,
}
impl Retry {
    fn delay(failures: u8, jitter: u8) -> Duration {
        // Cap the wait on the single radio worker at one second, including jitter.
        let base = 100_u64 << failures.saturating_sub(1).min(3);
        Duration::from_millis(base + base * u64::from(jitter) / (4 * 255))
    }
}

pub struct DeviceManager {
    pub snapshot: Snapshot,
    scan_warning: Option<(&'static str, TransportError)>,
    sessions: HashMap<DeviceId, Session>,
    last_battery: HashMap<DeviceId, (Model, BatteryInfo)>,
    battery_cache: Option<plugbay_history::BatteryCache>,
    retries: HashMap<DeviceId, Retry>,
    demo: bool,
    cancellation: Option<Arc<Cancellation>>,
    suspend: SuspendTime,
    radio: Option<Box<dyn adapter::RadioAdapter>>,
}
impl DeviceManager {
    /// Supply an OS adapter or a test double. Never registers virtual peers.
    pub fn with_adapter(radio: impl adapter::RadioAdapter + 'static) -> Self {
        Self {
            radio: Some(Box::new(radio)),
            ..Self::empty(false)
        }
    }
    fn empty(demo: bool) -> Self {
        Self {
            snapshot: Snapshot::default(),
            scan_warning: None,
            sessions: HashMap::new(),
            last_battery: HashMap::new(),
            battery_cache: None,
            retries: HashMap::new(),
            demo,
            cancellation: None,
            suspend: SuspendTime::sample(),
            radio: None,
        }
    }
    pub fn new(demo: bool) -> Result<Self> {
        let mut hub = Self::empty(demo);
        #[cfg(feature = "native")]
        if !demo {
            hub.radio = Some(Box::new(radio::Radio::default()));
        }
        if !demo {
            hub.battery_cache = plugbay_history::BatteryCache::default_path()
                .map(plugbay_history::BatteryCache::new);
        }
        if demo {
            hub.snapshot.bluetooth = true;
            hub.snapshot.log(Event::System {
                label: "Эмулятор запущен".into(),
            });
            for &(slug, model) in Model::CATALOG {
                let id = DeviceId(format!("mock-{slug}"));
                hub.register(id.clone(), model);
                hub.connect(&id, &|_| {})?;
            }
        }
        Ok(hub)
    }
    fn register(&mut self, id: DeviceId, model: Model) {
        if self.snapshot.devices.iter().any(|d| d.id == id) {
            return;
        }
        let mut battery = self
            .last_battery
            .get(&id)
            .filter(|(m, _)| *m == model)
            .map(|(_, b)| b.clone());
        if battery.is_none()
            && let Some(cache) = &self.battery_cache
        {
            match cache.load(&id, model) {
                Ok(cached) => battery = cached,
                Err(error) => self.cache_error(error),
            }
        }
        let mut battery = battery.unwrap_or_default();
        battery.mark_stale();
        self.snapshot.devices.push(DeviceState {
            id,
            model,
            name: model.name().into(),
            connection: Connection::Nearby,
            battery,
            anc: None,
            noise_tuning: None,
            eq: None,
            bass: None,
            latency: None,
            codec: None,
            tap_bindings: None,
            capabilities: Default::default(),
            last_sync: None,
        });
    }
    fn cache_error(&mut self, error: String) {
        self.snapshot.log(Event::System {
            label: format!("Кэш заряда недоступен: {error}"),
        });
    }
    fn remember_battery(&mut self, id: &DeviceId) -> Result<()> {
        let d = self.device(id)?;
        let (model, battery) = (d.model, d.battery.clone());
        self.last_battery
            .insert(id.clone(), (model, battery.clone()));
        if let Some(cache) = &self.battery_cache
            && let Err(error) = cache.save(id, model, &battery)
        {
            self.cache_error(error);
        }
        Ok(())
    }
    fn device(&mut self, id: &DeviceId) -> Result<&mut DeviceState> {
        self.snapshot
            .devices
            .iter_mut()
            .find(|d| d.id == *id)
            .ok_or(io::ErrorKind::NotFound.into())
    }
    fn record_failure(&mut self, id: &DeviceId, error: &TransportError) {
        if self.demo
            || !matches!(
                error,
                TransportError::Disconnected(_)
                    | TransportError::Timeout(_)
                    | TransportError::AdapterOff(_)
                    | TransportError::AdapterUnavailable(_)
            )
        {
            return;
        }
        let failures = self
            .retries
            .get(id)
            .map_or(1, |retry| retry.failures.saturating_add(1));
        self.retries.insert(
            id.clone(),
            Retry {
                failures,
                until: Instant::now() + Retry::delay(failures, rand::random()),
            },
        );
    }
    fn connect(&mut self, id: &DeviceId, publish: &impl Fn(&Snapshot)) -> Result<()> {
        if self.sessions.contains_key(id) {
            return Ok(());
        }
        Cancellation::check(self.cancellation.as_deref())?;
        let d = self.device(id)?;
        let previous = d.connection;
        d.connection = Connection::Connecting;
        if let Some(retry) = self.retries.get(id)
            && retry.until > Instant::now()
        {
            publish(&self.snapshot);
            let delay = retry.until.saturating_duration_since(Instant::now());
            if let Some(attempt) = &self.cancellation {
                attempt.wait(delay);
            } else {
                std::thread::sleep(delay);
            }
        }
        let result = Cancellation::check(self.cancellation.as_deref())
            .map_err(TransportError::from)
            .and_then(|_| self.establish(id, publish));
        if let Err(error) = &result {
            self.device(id)?.connection = previous;
            if Cancellation::check(self.cancellation.as_deref()).is_ok() {
                self.record_failure(id, error);
            }
        } else {
            self.retries.remove(id);
        }
        result
    }
    fn establish(&mut self, id: &DeviceId, publish: &impl Fn(&Snapshot)) -> Result<()> {
        let d = self.device(id)?;
        let model = d.model;
        let defaults = match model {
            Model::HuaweiFreeBuds5i => [82, 79, 64],
            Model::CmfBuds2Pro => [72, 68, 94],
            Model::SonyXm5 => [86, 0, 0],
            Model::RedmiBuds8Pro => [94, 89, 62],
            Model::NothingEar2 => [65, 61, 85],
            Model::NothingEarA => [97, 95, 52],
            Model::NothingEar2024 => [44, 42, 73],
            _ if model.single_cell() => [60, 0, 0],
            _ => [80, 70, 90],
        };
        let b = &d.battery;
        let levels = [
            b.left.or(b.device).unwrap_or(defaults[0]),
            b.right.unwrap_or(defaults[1]),
            b.case.unwrap_or(defaults[2]),
        ];
        let mut step = |label: &str| {
            self.snapshot.log(Event::ConnectionStep {
                id: id.clone(),
                label: label.into(),
            });
            publish(&self.snapshot);
        };
        let link = if self.demo {
            step("Открытие виртуального соединения");
            Link::Virtual(MockTransport::new(model, levels))
        } else {
            step(match model {
                Model::UsbHeadset => "Чтение USB HID через HeadsetControl",
                _ if model.is_ble() => "Подключение BLE и поиск сервисов GATT",
                _ if adapter::serial_service(model).is_ok()
                    || model.protocol() == Protocol::Soundcore =>
                {
                    "Поиск сервиса SDP и открытие канала RFCOMM"
                }
                _ => "Открытие канала Bluetooth Classic (RFCOMM)",
            });
            Link::Native(
                self.radio
                    .as_mut()
                    .ok_or(io::ErrorKind::Unsupported)?
                    .open(id, model)?,
            )
        };
        let attempt = self.cancellation.clone();
        let check_attempt = || Cancellation::check(attempt.as_deref());
        check_attempt()?;
        let mut session = Session::new(model, link, &mut step, attempt.as_deref())?;
        check_attempt()?;
        let caps = session.driver.capabilities();
        step("Запрос уровня заряда");
        let Report::Battery(battery) = session.request(Command::Battery, attempt.as_deref())?
        else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let mut anc = None;
        let mut noise_tuning = None;
        let mut eq = None;
        let mut latency = None;
        let mut codec = None;
        let mut tap_bindings = None;
        for (enabled, op, name) in [
            (caps.anc, Command::ReadAnc, "Чтение режима шумоподавления"),
            (caps.equalizer, Command::ReadEq, "Чтение эквалайзера"),
            (
                caps.low_latency,
                Command::ReadLatency,
                "Чтение игрового режима",
            ),
            (caps.codec, Command::ReadCodec, "Чтение кодека"),
            (caps.tap_bindings, Command::ReadTapBindings, "Чтение жестов"),
        ] {
            if !enabled {
                continue;
            }
            check_attempt()?;
            step(name);
            match session.request(op, attempt.as_deref()) {
                Ok(Report::Anc(mode)) => anc = Some(mode),
                Ok(Report::Tuned(tuning)) => {
                    anc = Some(tuning.mode());
                    noise_tuning = Some(tuning);
                }
                Ok(Report::Eq(preset)) => eq = Some(preset),
                Ok(Report::Latency(enabled)) => latency = Some(enabled),
                Ok(Report::Codec(info)) => codec = Some(info),
                Ok(Report::TapBindings(bindings)) => tap_bindings = Some(bindings),
                // An optional setting can time out on firmware that still reports battery.
                Err(error) if !error.link_lost() => step(&format!("{name}: {}", error.message())),
                Err(error) => return Err(error),
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        check_attempt()?;
        let d = self.device(id)?;
        d.capabilities = caps;
        d.battery.merge(battery);
        let battery = d.battery.clone();
        d.connection = Connection::Connected;
        d.last_sync = Some(now());
        d.anc = anc;
        d.noise_tuning = noise_tuning;
        d.eq = eq;
        d.latency = latency;
        d.codec = codec;
        d.tap_bindings = tap_bindings;
        self.remember_battery(id)?;
        self.sessions.insert(id.clone(), session);
        self.snapshot.log(Event::Battery {
            id: id.clone(),
            battery,
        });
        self.snapshot.log(Event::Connection {
            id: id.clone(),
            state: Connection::Connected,
        });
        Ok(())
    }
    fn disconnect(&mut self, id: &DeviceId) -> Result<()> {
        self.sessions.remove(id);
        let d = self.device(id)?;
        if d.connection == Connection::Disconnected {
            return Ok(());
        }
        d.connection = Connection::Disconnected;
        d.battery.mark_stale();
        d.anc = None;
        d.noise_tuning = None;
        d.eq = None;
        d.latency = None;
        d.codec = None;
        d.tap_bindings = None;
        // Keep the same last_known values across scans, even without a disk cache.
        let battery = d.battery.clone();
        let model = d.model;
        self.last_battery.insert(id.clone(), (model, battery));
        self.snapshot.log(Event::Connection {
            id: id.clone(),
            state: Connection::Disconnected,
        });
        Ok(())
    }
    fn session(&mut self, id: &DeviceId) -> Result<&mut Session> {
        self.sessions
            .get_mut(id)
            .ok_or(io::ErrorKind::NotConnected.into())
    }
    fn request(&mut self, id: DeviceId, op: Command) -> Result<()> {
        if let Command::Tune(tuning) = op
            && self.device(&id)?.anc != Some(tuning.mode())
        {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let cancellation = self.cancellation.clone();
        let report = match self.session(&id)?.request(op, cancellation.as_deref()) {
            Err(e) if e.link_lost() || matches!(e, TransportError::Timeout(_)) => {
                self.disconnect(&id)?;
                self.record_failure(&id, &e);
                return Err(e);
            }
            r => r?,
        };
        if let Report::CodecPending(_) = report {
            self.disconnect(&id)?;
            self.snapshot.log(Event::Setting {
                id,
                label: "Выбор кодека принят; ждём переподключения наушников".into(),
            });
            return Ok(());
        }
        let d = self.device(&id)?;
        d.last_sync = Some(now());
        let event = match report {
            Report::Battery(battery) => {
                let previous = d.battery.clone();
                d.battery.merge(battery);
                if d.battery == previous {
                    return Ok(());
                }
                let battery = d.battery.clone();
                self.remember_battery(&id)?;
                Event::Battery { id, battery }
            }
            Report::Anc(mode) => {
                d.noise_tuning = None;
                if d.anc == Some(mode) {
                    return Ok(());
                }
                d.anc = Some(mode);
                Event::NoiseControl { id, mode }
            }
            Report::Tuned(tuning) => {
                if d.noise_tuning == Some(tuning) {
                    return Ok(());
                }
                d.noise_tuning = Some(tuning);
                let mode = tuning.mode();
                if d.anc.replace(mode) == Some(mode) {
                    Event::Setting {
                        id,
                        label: "Настройки шумоподавления обновлены".into(),
                    }
                } else {
                    Event::NoiseControl { id, mode }
                }
            }
            Report::Eq(preset) => {
                if d.eq == Some(preset) {
                    return Ok(());
                }
                d.eq = Some(preset);
                Event::Setting {
                    id,
                    label: "Эквалайзер обновлён".into(),
                }
            }
            Report::Latency(enabled) => {
                if d.latency.replace(enabled) == Some(enabled) {
                    return Ok(());
                }
                Event::Setting {
                    id,
                    label: "Игровой режим обновлён".into(),
                }
            }
            Report::Codec(info) => {
                if d.codec.as_ref() == Some(&info) {
                    return Ok(());
                }
                d.codec = Some(info);
                Event::Setting {
                    id,
                    label: "Кодек обновлён".into(),
                }
            }
            Report::TapBindings(bindings) => {
                if d.tap_bindings.as_ref() == Some(&bindings) {
                    return Ok(());
                }
                d.tap_bindings = Some(bindings);
                Event::Setting {
                    id,
                    label: "Жесты обновлены".into(),
                }
            }
            Report::Ack => Event::Setting {
                id,
                label: if matches!(op, Command::Notify(_)) {
                    "Тестовое уведомление"
                } else {
                    "Время синхронизировано"
                }
                .into(),
            },
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        self.snapshot.log(event);
        Ok(())
    }

    /// Failed backend and native cause if the most recent scan was only partially successful.
    pub fn scan_warning(&self) -> Option<(&'static str, &TransportError)> {
        self.scan_warning
            .as_ref()
            .map(|(backend, error)| (*backend, error))
    }

    fn merge_scan(&mut self, scan: adapter::Scan) -> Result<()> {
        self.scan_warning = None;
        self.snapshot.error = None;
        // Absence from a scan isn't a disconnect. Only explicit adapter loss or
        // a different model at the same address invalidates an active driver.
        let offline = |result: &io::Result<adapter::Found>| matches!(result, Err(e) if matches!(e.kind(), io::ErrorKind::NetworkDown | io::ErrorKind::AddrNotAvailable));
        let classic_off = offline(&scan.classic);
        let ble_off = offline(&scan.ble);
        let changed: HashMap<_, _> = scan
            .classic
            .iter()
            .chain(&scan.ble)
            .flatten()
            .map(|(id, model)| (id, *model))
            .collect();
        let stale: Vec<_> = self
            .snapshot
            .devices
            .iter()
            .filter(|device| {
                self.sessions.contains_key(&device.id)
                    && device.model != Model::UsbHeadset
                    && ((if device.model.is_ble() {
                        ble_off
                    } else {
                        classic_off
                    }) || changed
                        .get(&device.id)
                        .is_some_and(|&model| model != device.model))
            })
            .map(|device| device.id.clone())
            .collect();
        for id in stale {
            self.disconnect(&id)?;
            self.retries.remove(&id);
        }
        let (found, warning) = match (scan.classic, scan.ble) {
            (Ok(mut classic), Ok(ble)) => {
                classic.extend(ble);
                (classic, None)
            }
            (Ok(found), Err(e)) => (found, Some(("BLE", e))),
            (Err(e), Ok(found)) => (found, Some(("Bluetooth Classic", e))),
            (Err(classic), Err(ble)) => {
                self.snapshot.bluetooth = self.sessions.values().any(|s| !s.usb);
                return Err(TransportError::Scan {
                    classic: Box::new(classic.into()),
                    ble: Box::new(ble.into()),
                });
            }
        };
        self.snapshot.bluetooth = true;
        self.snapshot
            .devices
            .retain(|d| self.sessions.contains_key(&d.id));
        for (id, model) in found {
            self.register(id, model);
        }
        if let Some((transport, error)) = warning {
            let error = TransportError::from(error);
            let label = format!("Поиск {transport}: {}", error.message());
            self.scan_warning = Some((transport, error));
            self.snapshot.log(Event::System {
                label: label.clone(),
            });
            self.snapshot.error = Some(label);
        }
        Ok(())
    }

    pub fn apply(&mut self, action: Action) -> Result<()> {
        self.apply_with_progress(action, |_| {})
    }

    fn reset_after_sleep(&mut self, current: SuspendTime) -> bool {
        if self.demo || !self.suspend.resumed(current) {
            return false;
        }
        self.suspend = current;
        let stale: Vec<_> = self
            .sessions
            .iter()
            .filter(|(_, s)| !s.usb)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &stale {
            let _ = self.disconnect(id);
        }
        self.retries.clear();
        if let Some(radio) = &mut self.radio {
            radio.reset();
        }
        if !stale.is_empty() {
            self.snapshot.log(Event::System {
                label: "После сна подключите Bluetooth-устройства заново".into(),
            });
        }
        !stale.is_empty()
    }

    fn apply_with_progress(&mut self, action: Action, publish: impl Fn(&Snapshot)) -> Result<()> {
        self.reset_after_sleep(SuspendTime::sample());
        if let Some(radio) = &mut self.radio {
            radio.set_cancellation(self.cancellation.as_ref().map(|a| a.cancelled.clone()));
        }
        let previous_error = self.snapshot.error.take();
        let polling = matches!(action, Action::Refresh);
        let connecting = match &action {
            Action::Connect(id) => Some(id.clone()),
            _ => None,
        };
        let result = self.execute(action, &publish);
        self.reset_after_sleep(SuspendTime::sample());
        if let Err(error) = &result {
            let label = error.message();
            if let Some(id) = connecting {
                self.snapshot.error = Some(match self.device(&id) {
                    Ok(d) => format!("{}: {label}", d.model.name()),
                    Err(_) => label.clone(),
                });
                self.snapshot.log(Event::ConnectionStep {
                    id,
                    label: format!("Не удалось подключиться: {label}"),
                });
            } else {
                // Keep the latest error visible and complete every command, but
                // avoid evicting useful events on every identical polling failure.
                if !polling || previous_error.as_ref() != Some(&label) {
                    self.snapshot.log(Event::System {
                        label: label.clone(),
                    });
                }
                self.snapshot.error = Some(label);
            }
        }
        publish(&self.snapshot);
        result
    }

    fn execute(&mut self, action: Action, publish: &impl Fn(&Snapshot)) -> Result<()> {
        match action {
            Action::Connect(id) => self.connect(&id, publish),
            Action::Disconnect(id) => self.disconnect(&id),
            Action::Request(id, op) => {
                self.request(id.clone(), op)?;
                if matches!(op, Command::Codec(_)) && !self.sessions.contains_key(&id) {
                    self.reconnect_after_codec(&id, publish)?;
                }
                Ok(())
            }
            Action::Level(id, index, level) => {
                let Link::Virtual(peer) = &mut self.session(&id)?.link else {
                    return Err(io::ErrorKind::Unsupported.into());
                };
                peer.set_level(index, level)?;
                self.request(id, Command::Battery)
            }
            Action::Simulate(id, scenario) => {
                let Link::Virtual(peer) = &mut self.session(&id)?.link else {
                    return Err(io::ErrorKind::Unsupported.into());
                };
                peer.simulate_next_read(scenario);
                self.snapshot.log(Event::ConnectionStep {
                    id: id.clone(),
                    label: match scenario {
                        MockScenario::SlowResponse => "Эмулятор: ответ с задержкой 2 секунды",
                        MockScenario::Timeout => "Эмулятор: таймаут ответа",
                        MockScenario::Disconnect => "Эмулятор: разрыв связи",
                    }
                    .into(),
                });
                publish(&self.snapshot);
                self.request(id, Command::Battery)
            }
            Action::Scan => {
                if !self.demo {
                    let radio = self.radio.as_mut().ok_or(io::ErrorKind::Unsupported)?;
                    self.snapshot.scanning = true;
                    publish(&self.snapshot);
                    let scan = radio.scan();
                    let connected = radio.connected_devices().to_vec();
                    let usb = if Cancellation::check(self.cancellation.as_deref()).is_ok() {
                        radio.usb()
                    } else {
                        Ok(Vec::new())
                    };
                    self.snapshot.scanning = false;
                    let bluetooth = self.merge_scan(scan);
                    match usb {
                        Ok(devices) if !devices.is_empty() => {
                            if let Err(error) = bluetooth {
                                // Bluetooth can be powered down while a dongle is working.
                                self.snapshot
                                    .devices
                                    .retain(|d| self.sessions.contains_key(&d.id));
                                self.snapshot.error = Some(error.message());
                                self.scan_warning = Some(("Bluetooth", error));
                            }
                            for (id, name) in devices {
                                self.register(id.clone(), Model::UsbHeadset);
                                self.device(&id)?.name = name;
                            }
                        }
                        Ok(_) => bluetooth?,
                        Err(e) => {
                            bluetooth?;
                            let err = TransportError::Usb(e);
                            self.snapshot.error = Some(err.message());
                            self.scan_warning = Some(("USB HID", err));
                        }
                    }
                    for id in connected {
                        Cancellation::check(self.cancellation.as_deref())?;
                        if !self.sessions.contains_key(&id)
                            && self.snapshot.devices.iter().any(|d| d.id == id)
                            && let Err(error) = self.connect(&id, publish)
                        {
                            let label = format!("Автоподключение управления: {}", error.message());
                            self.snapshot.error.get_or_insert_with(|| label.clone());
                            self.snapshot.log(Event::ConnectionStep { id, label });
                        }
                    }
                }
                self.retries
                    .retain(|id, _| self.snapshot.devices.iter().any(|d| &d.id == id));
                self.snapshot.log(Event::System {
                    label: format!(
                        "Поиск завершён · устройств: {}",
                        self.snapshot.devices.len()
                    ),
                });
                Ok(())
            }
            Action::Refresh => {
                let mut error = None;
                for id in self.sessions.keys().cloned().collect::<Vec<_>>() {
                    Cancellation::check(self.cancellation.as_deref())?;
                    if let Err(e) = self.request(id.clone(), Command::Battery) {
                        error = Some(e);
                        continue;
                    }
                    let caps = self.device(&id)?.capabilities;
                    for op in [
                        Command::ReadAnc,
                        Command::ReadEq,
                        Command::ReadLatency,
                        Command::ReadCodec,
                        Command::ReadTapBindings,
                    ] {
                        if caps.supports(op)
                            && let Err(e) = self.request(id.clone(), op)
                        {
                            // Firmware may expose custom presets that we can't name.
                            if matches!(e, TransportError::Unsupported(_)) && op == Command::ReadEq
                            {
                                self.device(&id)?.eq = None;
                                continue;
                            }
                            error = Some(e);
                            if !self.sessions.contains_key(&id) {
                                break;
                            }
                        }
                    }
                }
                error.map_or(Ok(()), Err)
            }
        }
    }

    fn reconnect_after_codec(&mut self, id: &DeviceId, publish: &impl Fn(&Snapshot)) -> Result<()> {
        // The firmware acknowledged the SET before restarting its Bluetooth
        // profile. Reopen/read only; never replay a codec write on any failure.
        self.device(id)?.connection = Connection::Connecting;
        publish(&self.snapshot);
        let result = (|| {
            let mut last = io::ErrorKind::NotConnected.into();
            for seconds in [2, 3] {
                if !self.demo {
                    let delay = Duration::from_secs(seconds);
                    if let Some(attempt) = &self.cancellation {
                        attempt.wait(delay);
                    } else {
                        std::thread::sleep(delay);
                    }
                }
                Cancellation::check(self.cancellation.as_deref())?;
                match self.connect(id, publish) {
                    Ok(()) => return Ok(()),
                    Err(error) => last = error,
                }
            }
            Err(last)
        })();
        if result.is_err() {
            self.device(id)?.connection = Connection::Disconnected;
        }
        result
    }
}

/// A closed channel means the worker exited; the inner result is the command outcome.
pub type Completion = tokio::sync::oneshot::Receiver<Result<()>>;
#[derive(Default)]
struct Cancellation {
    cancelled: Arc<AtomicBool>,
    gate: Mutex<()>,
    wake: Condvar,
}
impl Cancellation {
    fn cancel(&self) {
        let _guard = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.cancelled.store(true, Ordering::Release);
        self.wake.notify_all();
    }
    fn wait(&self, delay: Duration) {
        let _wait = self
            .wake
            .wait_timeout_while(
                self.gate.lock().unwrap_or_else(|e| e.into_inner()),
                delay,
                |_| !self.cancelled.load(Ordering::Acquire),
            )
            .unwrap_or_else(|e| e.into_inner());
    }
    fn check(attempt: Option<&Self>) -> io::Result<()> {
        if attempt.is_some_and(|a| a.cancelled.load(Ordering::Acquire)) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
    }
}
struct Work {
    submitted: SuspendTime,
    action: Action,
    done: tokio::sync::oneshot::Sender<Result<()>>,
    attempt: Option<Arc<Cancellation>>,
}
struct Queue {
    sender: SyncSender<Work>,
    closing: Arc<Cancellation>,
    attempts: HashMap<DeviceId, Weak<Cancellation>>,
}
impl Drop for Queue {
    fn drop(&mut self) {
        self.closing.cancel();
        for attempt in self.attempts.values().filter_map(Weak::upgrade) {
            attempt.cancel();
        }
    }
}

/// The UI never owns a platform handle or blocks waiting for the radio.
pub struct Controller {
    pub store: Store,
    queue: Mutex<Queue>,
}
impl Controller {
    pub fn spawn(demo: bool) -> Self {
        Self::start(!demo, move || DeviceManager::new(demo))
    }
    /// Construct platform handles on the worker. They need not implement Send.
    pub fn spawn_with<A: adapter::RadioAdapter + 'static>(
        factory: impl FnOnce() -> A + Send + 'static,
    ) -> Self {
        Self::start(true, move || Ok(DeviceManager::with_adapter(factory())))
    }
    fn start(
        runtime_needed: bool,
        factory: impl FnOnce() -> Result<DeviceManager> + Send + 'static,
    ) -> Self {
        let store = Store::new(Snapshot::default());
        let output = store.clone();
        let (sender, rx) = mpsc::sync_channel::<Work>(16);
        let closing = Arc::new(Cancellation::default());
        let queue = Mutex::new(Queue {
            sender,
            closing: closing.clone(),
            attempts: HashMap::new(),
        });
        let worker = std::thread::Builder::new()
            .name("plugbay-radio".into())
            .spawn(move || {
                let work = || -> Result<()> {
                    let runtime = runtime_needed
                        .then(tokio::runtime::Runtime::new)
                        .transpose()?;
                    let _guard = runtime.as_ref().map(|rt| rt.enter());
                    let mut manager = factory()?;
                    let publish = |snapshot: &Snapshot| {
                        // Clone and release the old snapshot outside the watch write lock.
                        let mut next = snapshot.clone();
                        output.update(|s| {
                            std::mem::swap(s, &mut next);
                            true
                        });
                    };
                    publish(&manager.snapshot);
                    loop {
                        let Work {
                            submitted,
                            action,
                            done,
                            attempt,
                        } = if !manager.demo && manager.sessions.values().any(|s| !s.usb) {
                            match rx.recv_timeout(Duration::from_secs(2)) {
                                Ok(work) => work,
                                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                                Err(mpsc::RecvTimeoutError::Timeout) => {
                                    if manager.reset_after_sleep(SuspendTime::sample()) {
                                        publish(&manager.snapshot);
                                    }
                                    continue;
                                }
                            }
                        } else {
                            let Ok(work) = rx.recv() else { break };
                            work
                        };
                        if Cancellation::check(Some(&closing)).is_err() {
                            break;
                        }
                        let now = SuspendTime::sample();
                        if !manager.demo
                            && submitted.resumed(now)
                            && matches!(
                                action,
                                Action::Connect(_)
                                    | Action::Request(..)
                                    | Action::Scan
                                    | Action::Refresh
                            )
                        {
                            manager.reset_after_sleep(now);
                            publish(&manager.snapshot);
                            let _ = done.send(Err(io::ErrorKind::ConnectionAborted.into()));
                            continue;
                        }
                        // Connect has its own supersession signal. Other commands share
                        // the controller lifetime, including multi-device Refresh.
                        manager.cancellation = Some(attempt.unwrap_or_else(|| closing.clone()));
                        // The last publication includes the action's diagnostic, if any.
                        let result = manager.apply_with_progress(action, publish);
                        manager.cancellation = None;
                        let _ = done.send(result);
                    }
                    Ok(())
                };
                if let Err(error) = work() {
                    output.update(|s| {
                        let label = format!("Ошибка запуска транспорта: {}", error.message());
                        s.log(Event::System {
                            label: label.clone(),
                        });
                        s.error = Some(label);
                        true
                    });
                }
            });
        if let Err(error) = worker {
            store.update(|snapshot| {
                snapshot.error = Some(format!("Не удалось запустить поток транспорта: {error}"));
                true
            });
        }
        Self { store, queue }
    }
    /// Resolves only after the final snapshot (including failures) was published.
    pub fn send(&self, action: Action) -> io::Result<Completion> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut queue = self.queue.lock().map_err(|_| io::ErrorKind::BrokenPipe)?;
        let (target, attempt) = match &action {
            Action::Connect(id) => (Some(id.clone()), Some(Arc::new(Cancellation::default()))),
            Action::Disconnect(id) => (Some(id.clone()), None),
            _ => (None, None),
        };
        queue
            .sender
            .try_send(Work {
                submitted: SuspendTime::sample(),
                action,
                done: tx,
                attempt: attempt.clone(),
            })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => io::Error::from(io::ErrorKind::WouldBlock),
                mpsc::TrySendError::Disconnected(_) => io::Error::from(io::ErrorKind::BrokenPipe),
            })?;
        // Only an accepted operation can supersede an earlier connection attempt.
        if let Some(id) = target {
            queue.attempts.retain(|_, weak| weak.strong_count() != 0);
            if let Some(previous) = queue.attempts.remove(&id).and_then(|weak| weak.upgrade()) {
                previous.cancel();
            }
            if let Some(current) = attempt {
                queue.attempts.insert(id, Arc::downgrade(&current));
            }
        }
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_reads_only_supported_peers_already_connected_by_the_os() {
        struct ConnectedAdapter {
            connected: Vec<DeviceId>,
        }
        impl adapter::RadioAdapter for ConnectedAdapter {
            fn scan(&mut self) -> adapter::Scan {
                adapter::Scan {
                    classic: Ok(vec![
                        (DeviceId("realme".into()), Model::RealmeBudsAir8Pro),
                        (DeviceId("offline".into()), Model::HuaweiFreeBuds5i),
                    ]),
                    ble: Ok(vec![]),
                }
            }
            fn connected_devices(&self) -> &[DeviceId] {
                &self.connected
            }
            fn open(&mut self, id: &DeviceId, model: Model) -> io::Result<Box<dyn Transport>> {
                assert_eq!(id.0, "realme");
                Ok(Box::new(MockTransport::new(model, [88, 79, 61])))
            }
        }
        let mut hub = DeviceManager::with_adapter(ConnectedAdapter {
            connected: vec![DeviceId("realme".into()), DeviceId("unknown".into())],
        });
        hub.apply(Action::Scan).unwrap();
        let id = DeviceId("realme".into());
        assert_eq!(hub.device(&id).unwrap().connection, Connection::Connected);
        assert_eq!(hub.device(&id).unwrap().battery.left, Some(88));
        assert!(hub.device(&id).unwrap().codec.is_some());
        assert!(!hub.sessions.contains_key(&DeviceId("offline".into())));
        hub.apply(Action::Scan).unwrap();
        assert_eq!(hub.sessions.len(), 1);
    }
    use plugbay_core::{Equalizer, NoiseControlMode as Mode};

    #[test]
    fn tws_wire_updates_survive_disconnect_rescan_and_manager_restart() {
        use plugbay_protocols::huawei_freebuds as h;
        use std::collections::VecDeque;
        struct TwsAdapter(Arc<Mutex<VecDeque<[u8; 3]>>>);
        struct TwsPeer {
            levels: Arc<Mutex<VecDeque<[u8; 3]>>>,
            response: Option<Vec<u8>>,
            peer: MockTransport,
        }
        impl adapter::RadioAdapter for TwsAdapter {
            fn scan(&mut self) -> adapter::Scan {
                adapter::Scan {
                    classic: Ok(vec![(DeviceId("tws-test".into()), Model::HuaweiFreeBuds5i)]),
                    ble: Ok(vec![]),
                }
            }
            fn open(&mut self, _: &DeviceId, model: Model) -> io::Result<Box<dyn Transport>> {
                Ok(Box::new(TwsPeer {
                    levels: self.0.clone(),
                    response: None,
                    peer: MockTransport::new(model, [82, 79, 64]),
                }))
            }
        }
        impl Transport for TwsPeer {
            fn write(&mut self, frame: &[u8]) -> io::Result<()> {
                if h::parse(frame)?.cmd == h::BATTERY {
                    let levels = self.levels.lock().unwrap().pop_front().unwrap();
                    let overall = levels[1];
                    self.response = Some(h::frame(
                        h::BATTERY,
                        &[(1, &[overall]), (2, &levels), (3, &[0; 3])],
                    )?);
                    Ok(())
                } else {
                    self.peer.write(frame)
                }
            }
            fn read(&mut self) -> io::Result<Vec<u8>> {
                self.response.take().map_or_else(|| self.peer.read(), Ok)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("battery.sqlite3");
        let sequence = Arc::new(Mutex::new(VecDeque::from([
            [82, 79, 64],
            [81, 78, 0],
            [0, 77, 0],
            [0, 76, 0],
            [83, 75, 63],
            [0, 74, 0],
        ])));
        let id = DeviceId("tws-test".into());
        let mut hub = DeviceManager::with_adapter(TwsAdapter(sequence.clone()));
        hub.battery_cache = Some(plugbay_history::BatteryCache::new(path.clone()));
        hub.apply(Action::Scan).unwrap();
        hub.apply(Action::Connect(id.clone())).unwrap();
        for expected in [(81, 78, 64), (81, 77, 64)] {
            hub.apply(Action::Request(id.clone(), Command::Battery))
                .unwrap();
            let b = &hub.device(&id).unwrap().battery;
            assert_eq!(
                (b.left.unwrap(), b.right.unwrap(), b.case.unwrap()),
                expected
            );
            assert!(b.status.case.stale);
        }
        assert_eq!(
            hub.device(&id).unwrap().battery.status.left.active,
            Some(false)
        );
        hub.apply(Action::Disconnect(id.clone())).unwrap();
        hub.apply(Action::Scan).unwrap();
        assert_eq!(hub.device(&id).unwrap().battery.left, Some(81));
        hub.apply(Action::Connect(id.clone())).unwrap();
        let b = &hub.device(&id).unwrap().battery;
        assert_eq!((b.left, b.right, b.case), (Some(81), Some(76), Some(64)));
        assert!(b.status.left.stale && !b.status.right.stale);
        hub.apply(Action::Request(id.clone(), Command::Battery))
            .unwrap();
        assert_eq!(hub.device(&id).unwrap().battery.left, Some(83));
        drop(hub);
        let mut hub = DeviceManager::with_adapter(TwsAdapter(sequence));
        hub.battery_cache = Some(plugbay_history::BatteryCache::new(path));
        hub.apply(Action::Scan).unwrap();
        let b = &hub.device(&id).unwrap().battery;
        assert_eq!((b.left, b.right, b.case), (Some(83), Some(75), Some(63)));
        assert!(b.status.left.stale && b.status.right.stale && b.status.case.stale);
        hub.apply(Action::Connect(id.clone())).unwrap();
        let b = &hub.device(&id).unwrap().battery;
        assert_eq!((b.left, b.right, b.case), (Some(83), Some(74), Some(63)));
        assert_eq!(b.status.left.active, Some(false));
        assert_eq!(b.status.right.active, Some(true));
    }

    #[test]
    fn exchange_budget_cancels_on_resume_or_shutdown_before_a_ready_reply() {
        let cancellation = Cancellation::default();
        let now = Instant::now();
        let budget = Budget {
            deadline: now + Duration::from_secs(15),
            attempt: Some(&cancellation),
            suspend: SuspendTime::synthetic(1),
        };
        assert_eq!(
            budget.remaining_at(now, SuspendTime::synthetic(1)).unwrap(),
            Duration::from_secs(15)
        );
        assert_eq!(
            budget
                .remaining_at(now, SuspendTime::synthetic(301))
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionAborted
        );
        assert_eq!(
            budget
                .remaining_at(now + Duration::from_secs(15), SuspendTime::synthetic(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        cancellation.cancel();
        assert_eq!(
            budget
                .remaining_at(now, SuspendTime::synthetic(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionAborted
        );
    }

    #[test]
    fn resume_drops_only_bluetooth_once_and_never_replays_a_command() {
        let mut hub = DeviceManager::empty(false);
        let model = Model::HuaweiFreeBuds5i;
        for usb in [false, true] {
            let id = DeviceId(if usb { "usb" } else { "bt" }.into());
            hub.register(id.clone(), if usb { Model::UsbHeadset } else { model });
            hub.device(&id).unwrap().connection = Connection::Connected;
            let link = Link::Virtual(MockTransport::new(model, [50; 3]));
            let mut session = Session::new(model, link, |_| {}, None).unwrap();
            session.usb = usb;
            hub.sessions.insert(id, session);
        }
        hub.suspend = SuspendTime::synthetic(1);
        assert!(!hub.reset_after_sleep(SuspendTime::synthetic(1)));
        assert!(hub.reset_after_sleep(SuspendTime::synthetic(301)));
        assert!(!hub.reset_after_sleep(SuspendTime::synthetic(301)));
        assert_eq!(hub.sessions.len(), 1);
        assert!(hub.sessions.contains_key(&DeviceId("usb".into())));
        assert_eq!(
            hub.device(&DeviceId("bt".into())).unwrap().connection,
            Connection::Disconnected
        );
        assert_eq!(hub.snapshot.activity.len(), 2);
    }

    #[test]
    fn repeated_poll_failures_keep_one_safe_event_and_stable_code() {
        struct Broken;
        impl Transport for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<()> {
                Ok(())
            }
            fn read(&mut self) -> io::Result<Vec<u8>> {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "raw peer detail",
                ))
            }
        }
        let mut hub = DeviceManager::empty(false);
        let id = DeviceId("test".into());
        hub.register(id.clone(), Model::HuaweiFreeBuds5i);
        let session = Session::new(
            Model::HuaweiFreeBuds5i,
            Link::Native(Box::new(Broken)),
            |_| {},
            None,
        )
        .unwrap();
        hub.sessions.insert(id, session);
        for _ in 0..5 {
            let e = hub.apply(Action::Refresh).unwrap_err();
            assert_eq!(e.code(), "bt.protocol");
            assert_eq!(hub.snapshot.error.as_ref(), Some(&e.message()));
            assert!(!format!("{:?}", hub.snapshot).contains("raw peer detail"));
        }
        assert_eq!(hub.snapshot.activity.len(), 1);
        hub.sessions.clear();
        hub.apply(Action::Refresh).unwrap();
        assert!(hub.snapshot.error.is_none());
        assert_eq!(
            TransportError::Usb(io::ErrorKind::TimedOut.into()).code(),
            "usb.timeout"
        );
    }

    #[test]
    fn retry_delay_is_bounded_jittered_and_cancelled_before_open() {
        for (n, base) in [(1, 100), (2, 200), (3, 400), (4, 800), (255, 800)] {
            assert_eq!(Retry::delay(n, 0), Duration::from_millis(base));
            assert_eq!(Retry::delay(n, 255), Duration::from_millis(base + base / 4));
        }
        let mut manager = DeviceManager::empty(false);
        let id = DeviceId("synthetic".into());
        manager.register(id.clone(), Model::HuaweiFreeBuds5i);
        let timeout = TransportError::from(io::ErrorKind::TimedOut);
        manager.record_failure(&id, &timeout);
        manager.record_failure(&id, &timeout);
        assert_eq!(manager.retries[&id].failures, 2);
        let attempt = Arc::new(Cancellation::default());
        manager.cancellation = Some(attempt.clone());
        let result = manager.connect(&id, &|snap| {
            assert_eq!(snap.devices[0].connection, Connection::Connecting);
            attempt.cancel();
        });
        assert!(matches!(result, Err(TransportError::Disconnected(_))));
        assert_eq!(manager.retries[&id].failures, 2);
        assert_eq!(manager.snapshot.devices[0].connection, Connection::Nearby);
    }

    #[test]
    fn expired_exchange_does_not_begin_another_read_or_write() {
        let mut transport = MockTransport::new(Model::HuaweiFreeBuds5i, [40, 50, 60]);
        let mut exchange = Exchange::new(&mut transport, None, 0);
        assert_eq!(exchange.read().unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            exchange.write(&[]).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn native_manager_starts_without_virtual_devices() {
        let hub = DeviceManager::new(false).unwrap();
        assert!(hub.snapshot.devices.is_empty());
        assert!(!hub.snapshot.bluetooth);
    }

    #[test]
    fn partial_scan_keeps_devices_and_names_the_failed_transport() {
        let mut manager = DeviceManager::new(false).unwrap();
        for (model, failed) in [
            (Model::HuaweiFreeBuds5i, "BLE"),
            (Model::CmfWatch2Pro, "Bluetooth Classic"),
        ] {
            let found = Ok(vec![(DeviceId("found".into()), model)]);
            let denied = Err(io::ErrorKind::PermissionDenied.into());
            let (classic, ble) = if model == Model::CmfWatch2Pro {
                (denied, found)
            } else {
                (found, denied)
            };
            manager.merge_scan(adapter::Scan { classic, ble }).unwrap();
            assert!(manager.snapshot.bluetooth);
            assert_eq!(manager.snapshot.devices.len(), 1);
            assert_eq!(manager.snapshot.devices[0].model, model);
            let warning = manager.snapshot.error.as_deref().unwrap();
            assert!(warning.contains(failed) && warning.contains("разрешения"));
            assert!(
                matches!(manager.scan_warning(), Some((backend, TransportError::PermissionDenied(_))) if backend == failed)
            );
            assert!(
                matches!(&manager.snapshot.activity[0].event, Event::System { label } if label == warning)
            );
        }
        manager
            .merge_scan(adapter::Scan {
                classic: Ok(vec![]),
                ble: Ok(vec![]),
            })
            .unwrap();
        assert!(manager.scan_warning().is_none());
        assert!(manager.snapshot.error.is_none());
    }

    #[test]
    fn powered_off_transport_and_changed_model_invalidate_only_stale_sessions() {
        let mut hub = DeviceManager::empty(false);
        let buds = DeviceId("headset".into());
        let watch = DeviceId("watch".into());
        for (id, model) in [
            (&buds, Model::HuaweiFreeBuds5i),
            (&watch, Model::CmfWatch2Pro),
        ] {
            hub.register(id.clone(), model);
            hub.demo = true;
            hub.connect(id, &|_| {}).unwrap();
            hub.demo = false;
        }
        let transient = adapter::Scan {
            classic: Err(io::ErrorKind::TimedOut.into()),
            ble: Ok(vec![]),
        };
        hub.merge_scan(transient).unwrap();
        assert_eq!(hub.sessions.len(), 2);
        hub.merge_scan(adapter::Scan {
            classic: Ok(vec![(buds.clone(), Model::SonyXm5)]),
            ble: Ok(vec![]),
        })
        .unwrap();
        assert!(hub.sessions.contains_key(&watch));
        assert!(!hub.sessions.contains_key(&buds));
        assert_eq!(hub.device(&buds).unwrap().model, Model::SonyXm5);
        assert!(hub.device(&buds).unwrap().last_sync.is_none());
        assert!(
            hub.merge_scan(adapter::Scan {
                classic: Err(io::ErrorKind::NetworkDown.into()),
                ble: Err(io::ErrorKind::NetworkDown.into())
            })
            .is_err()
        );
        assert!(!hub.snapshot.bluetooth);
        assert!(hub.sessions.is_empty());
        assert_eq!(
            hub.device(&watch).unwrap().connection,
            Connection::Disconnected
        );
        assert!(matches!(
            hub.request(watch, Command::Battery),
            Err(TransportError::Disconnected(_))
        ));
    }

    #[test]
    fn failed_scan_preserves_both_causes() {
        let mut hub = DeviceManager::new(false).unwrap();
        let error = hub
            .merge_scan(adapter::Scan {
                classic: Err(io::ErrorKind::NetworkDown.into()),
                ble: Err(io::ErrorKind::PermissionDenied.into()),
            })
            .unwrap_err();
        let message = error.message();
        let TransportError::Scan { classic, ble } = error else {
            panic!("lost a scan error")
        };
        assert!(matches!(*classic, TransportError::AdapterOff(_)));
        assert!(matches!(*ble, TransportError::PermissionDenied(_)));
        assert!(message.contains("Bluetooth Classic") && message.contains("BLE"));
        assert!(!hub.snapshot.bluetooth);
    }

    #[test]
    fn missing_device_is_reported_even_before_opening_a_channel() {
        let mut hub = DeviceManager::new(false).unwrap();
        let id = DeviceId("missing".into());
        let error = hub.apply(Action::Connect(id.clone())).unwrap_err();
        assert!(matches!(error, TransportError::DeviceNotFound(_)));
        assert_eq!(hub.snapshot.error, Some(error.message()));
        assert!(
            matches!(&hub.snapshot.activity[0].event, Event::ConnectionStep { id: target, .. } if *target == id)
        );
        assert!(!hub.snapshot.scanning);
    }

    #[test]
    fn connecting_is_device_specific_and_failure_restores_previous_state() {
        let mut hub = DeviceManager::new(true).unwrap();
        let id = DeviceId("unsupported".into());
        hub.register(id.clone(), Model::BatteryService);
        let started = std::cell::Cell::new(false);
        let result = hub.apply_with_progress(Action::Connect(id.clone()), |s| {
            assert!(!s.scanning);
            assert!(
                s.devices
                    .iter()
                    .filter(|d| d.id != id)
                    .all(|d| d.connection == Connection::Connected)
            );
            if s.devices
                .iter()
                .any(|d| d.id == id && d.connection == Connection::Connecting)
            {
                started.set(true);
            }
        });
        assert!(started.get());
        assert!(matches!(result, Err(TransportError::Unsupported(_))));
        assert_eq!(hub.device(&id).unwrap().connection, Connection::Nearby);
        assert!(!hub.sessions.contains_key(&id));
        assert!(
            matches!(&hub.snapshot.activity[0].event, Event::ConnectionStep { id: device, label } if *device == id && label.contains("Не удалось"))
        );
    }

    #[test]
    fn emulator_manager_contains_only_virtual_devices() {
        let mut hub = DeviceManager::new(true).unwrap();
        assert_eq!(hub.snapshot.devices.len(), Model::CATALOG.len());
        assert!(
            hub.snapshot
                .devices
                .iter()
                .all(|device| device.id.0.starts_with("mock-"))
        );
        assert!(hub.radio.is_none());
        hub.apply(Action::Scan).unwrap();
        assert!(
            hub.snapshot
                .devices
                .iter()
                .all(|d| d.model != Model::UsbHeadset)
        );
        let id = hub.snapshot.devices[0].id.clone();
        hub.apply(Action::Level(id.clone(), 0, 3)).unwrap();
        assert_eq!(hub.device(&id).unwrap().battery.left, Some(3));
        let reset = DeviceManager::new(true).unwrap();
        assert_eq!(reset.snapshot.devices[0].battery.left, Some(82));
    }

    #[test]
    fn realme_controls_reconnect_after_codec_restart_and_trust_readback() {
        use plugbay_core::{AudioCodec, EarbudSide, TapAction, TapBinding, TapGesture};
        let mut hub = DeviceManager::new(true).unwrap();
        let id = DeviceId("mock-realme-buds-air-8-pro".into());
        let other = DeviceId("mock-freebuds".into());
        let untouched = hub.device(&other).unwrap().clone();
        assert_eq!(
            hub.device(&id).unwrap().codec.as_ref().unwrap().current,
            AudioCodec::Aac
        );
        assert_eq!(hub.device(&id).unwrap().latency, Some(false));
        for mode in [Mode::Off, Mode::Transparency, Mode::On] {
            hub.apply(Action::Request(id.clone(), Command::Anc(mode)))
                .unwrap();
            assert_eq!(hub.device(&id).unwrap().anc, Some(mode));
        }
        hub.apply(Action::Request(id.clone(), Command::Latency(true)))
            .unwrap();
        assert_eq!(hub.device(&id).unwrap().latency, Some(true));
        let before = hub.device(&id).unwrap().tap_bindings.clone().unwrap();
        let binding = TapBinding {
            side: EarbudSide::Left,
            gesture: TapGesture::Triple,
            action: TapAction::NextTrack,
        };
        hub.apply(Action::Request(id.clone(), Command::TapBinding(binding)))
            .unwrap();
        let after = hub.device(&id).unwrap().tap_bindings.clone().unwrap();
        assert!(after.contains(&binding));
        for old in before
            .into_iter()
            .filter(|b| b.side != binding.side || b.gesture != binding.gesture)
        {
            assert!(after.contains(&old));
        }
        assert_eq!(hub.device(&other).unwrap(), &untouched);
        hub.apply(Action::Refresh).unwrap();
        assert_eq!(hub.device(&id).unwrap().tap_bindings.as_ref(), Some(&after));
        assert_eq!(hub.device(&id).unwrap().latency, Some(true));
        let battery = hub.device(&id).unwrap().battery.clone();
        hub.apply(Action::Level(id.clone(), 2, 0)).unwrap();
        let d = hub.device(&id).unwrap();
        assert_eq!(d.battery.case, battery.case);
        assert!(d.battery.status.case.stale);
        let progress = std::cell::RefCell::new(Vec::new());
        hub.apply_with_progress(
            Action::Request(id.clone(), Command::Codec(AudioCodec::LhdcV5)),
            |snapshot| progress.borrow_mut().push(snapshot.clone()),
        )
        .unwrap();
        assert!(hub.sessions.contains_key(&id));
        let d = hub.device(&id).unwrap();
        assert_eq!(d.connection, Connection::Connected);
        assert!(d.codec.is_some() && d.latency.is_some() && d.tap_bindings.is_some());
        assert_eq!(d.battery.left, battery.left);
        assert!(!d.battery.status.left.stale);
        assert!(
            progress
                .borrow()
                .iter()
                .any(|snapshot| snapshot.devices.iter().any(|d| d.id == id
                    && d.connection == Connection::Connecting
                    && d.codec.is_none()
                    && d.latency.is_none()
                    && d.tap_bindings.is_none()
                    && d.battery.status.left.stale))
        );
        assert!(hub.sessions.contains_key(&other));
        // A fresh simulated link reports AAC: reconnect must trust that reading, not the last SET.
        assert_eq!(
            hub.device(&id).unwrap().codec.as_ref().unwrap().current,
            AudioCodec::Aac
        );
    }

    #[test]
    fn redmi_tuning_survives_polling_and_rejects_inactive_or_unknown_levels() {
        use plugbay_core::NoiseTuning as T;
        let mut hub = DeviceManager::new(true).unwrap();
        let id = DeviceId("mock-redmi-buds-8-pro".into());
        let tune = |level| Action::Request(id.clone(), Command::Tune(level));
        for invalid in [T::Anc(0), T::Anc(21), T::Transparency(0)] {
            assert!(hub.apply(tune(invalid)).is_err());
        }
        for level in [T::Anc(1), T::Adaptive, T::Anc(20)] {
            hub.apply(tune(level)).unwrap();
            hub.apply(Action::Refresh).unwrap();
            assert_eq!(hub.device(&id).unwrap().noise_tuning, Some(level));
        }
        let mode = |m| Action::Request(id.clone(), Command::Anc(m));
        hub.apply(mode(Mode::Transparency)).unwrap();
        hub.apply(tune(T::Transparency(2))).unwrap();
        assert!(hub.apply(tune(T::Transparency(3))).is_err());
        hub.apply(mode(Mode::On)).unwrap();
        assert_eq!(hub.device(&id).unwrap().noise_tuning, Some(T::Anc(20)));
        hub.apply(mode(Mode::Transparency)).unwrap();
        assert_eq!(
            hub.device(&id).unwrap().noise_tuning,
            Some(T::Transparency(2))
        );
        hub.apply(Action::Disconnect(id.clone())).unwrap();
        assert_eq!(hub.device(&id).unwrap().noise_tuning, None);
        let old = DeviceId("mock-redmi-5".into());
        assert!(
            hub.apply(Action::Request(old, Command::Tune(T::Anc(4))))
                .is_err()
        );
    }
    #[test]
    fn new_soundcore_profiles_read_back_all_noise_modes_and_battery_limits() {
        let mut hub = DeviceManager::new(true).unwrap();
        for slug in ["q20i", "space-one"] {
            let id = DeviceId(format!("mock-{slug}"));
            for (level, mode) in [(0, Mode::Off), (80, Mode::On), (100, Mode::Transparency)] {
                hub.apply(Action::Level(id.clone(), 0, level)).unwrap();
                hub.apply(Action::Request(id.clone(), Command::Anc(mode)))
                    .unwrap();
                hub.apply(Action::Refresh).unwrap();
                let device = hub.device(&id).unwrap();
                assert_eq!(device.battery.device, Some(level));
                assert_eq!(device.anc, Some(mode));
                assert!(device.battery.left.is_none());
                assert!(device.battery.right.is_none());
                assert!(device.battery.case.is_none());
            }
        }
    }

    #[test]
    fn sessions_are_addressed_and_do_not_share_settings() {
        let mut hub = DeviceManager::new(true).unwrap();
        let [h, w, c] = [0, 1, 2].map(|i| hub.snapshot.devices[i].id.clone());
        for (id, mode, preset) in [
            (c.clone(), Mode::Transparency, Equalizer::Rock),
            (h.clone(), Mode::Off, Equalizer::Treble),
        ] {
            hub.apply(Action::Request(id.clone(), Command::Anc(mode)))
                .unwrap();
            hub.apply(Action::Request(id, Command::Eq(preset))).unwrap();
        }
        hub.apply(Action::Refresh).unwrap();
        assert_eq!(hub.device(&c).unwrap().anc, Some(Mode::Transparency));
        assert_eq!(hub.device(&h).unwrap().anc, Some(Mode::Off));
        assert_eq!(hub.device(&h).unwrap().eq, Some(Equalizer::Treble));
        assert_eq!(hub.device(&c).unwrap().eq, Some(Equalizer::Rock));
        assert!(
            hub.apply(Action::Request(w.clone(), Command::Anc(Mode::On)))
                .is_err()
        );
        assert!(hub.device(&w).unwrap().anc.is_none());
        hub.apply(Action::Level(c.clone(), 1, 55)).unwrap();
        hub.apply(Action::Level(c.clone(), 0, 0)).unwrap();
        assert_eq!(hub.device(&c).unwrap().battery.right, Some(55));
        assert_eq!(hub.device(&c).unwrap().battery.left, Some(0));
        assert_eq!(hub.device(&h).unwrap().battery.left, Some(82));
        assert!(hub.apply(Action::Level(c, 0, 101)).is_err());
    }
    #[test]
    fn xm5_uses_single_cell_and_reads_back_the_selected_modes() {
        let mut hub = DeviceManager::new(true).unwrap();
        let id = DeviceId("mock-xm5".into());
        for (level, mode, preset) in [
            (60, Mode::Transparency, Equalizer::Bass),
            (61, Mode::Off, Equalizer::Treble),
            (62, Mode::On, Equalizer::Default),
        ] {
            hub.apply(Action::Level(id.clone(), 0, level)).unwrap();
            hub.apply(Action::Request(id.clone(), Command::Anc(mode)))
                .unwrap();
            hub.apply(Action::Request(id.clone(), Command::Eq(preset)))
                .unwrap();
            hub.apply(Action::Refresh).unwrap();
            let device = hub.device(&id).unwrap();
            assert_eq!(device.battery.device, Some(level));
            assert_eq!(device.battery.left, None);
            assert_eq!((device.anc, device.eq), (Some(mode), Some(preset)));
        }
        assert!(hub.apply(Action::Level(id, 1, 42)).is_err());
    }
    #[test]
    fn watch_reauthenticates_and_drops_commands_when_offline() {
        let mut hub = DeviceManager::new(true).unwrap();
        let id = hub.snapshot.devices[1].id.clone();
        hub.apply(Action::Level(id.clone(), 0, 13)).unwrap();
        hub.apply(Action::Disconnect(id.clone())).unwrap();
        assert!(
            hub.apply(Action::Request(id.clone(), Command::Battery))
                .is_err()
        );
        hub.apply(Action::Connect(id.clone())).unwrap();
        hub.apply(Action::Request(id.clone(), Command::Notify(1000)))
            .unwrap();
        assert_eq!(hub.device(&id).unwrap().battery.device, Some(13));
        assert_eq!(hub.device(&id).unwrap().battery.case, None);
    }
    #[test]
    fn only_changes_enter_the_bounded_log() {
        let mut hub = DeviceManager::new(true).unwrap();
        let id = hub.snapshot.devices[0].id.clone();
        let count = hub.snapshot.activity.len();
        hub.apply(Action::Refresh).unwrap();
        assert_eq!(hub.snapshot.activity.len(), count);
        for i in 0..120 {
            hub.apply(Action::Level(id.clone(), 0, i % 100)).unwrap()
        }
        assert_eq!(hub.snapshot.activity.len(), 100);
    }
}
