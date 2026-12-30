//! Host sessions, a bounded worker for iced, and interchangeable wire transports.
pub mod adapter;
mod error;
#[cfg(feature = "native")]
mod hid;
mod mock;
#[cfg(feature = "native")]
mod radio;
pub use error::TransportError;
pub use mock::{MockScenario, MockTransport};
use plugbay_core::Protocol;
use plugbay_core::{
    ActivityEvent as Event, Command, Connection, DeviceId, DeviceModel as Model, DeviceState,
    Report, Snapshot, Store, now,
};
use plugbay_protocols::drivers::{Buds, FreeBuds, Watch};
pub use plugbay_protocols::{DeviceDriver, Transport};
#[cfg(feature = "native")]
pub use radio::PLATFORM;
use std::{
    collections::HashMap,
    io,
    sync::mpsc::{self, SyncSender},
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
struct Session {
    link: Link,
    driver: Box<dyn DeviceDriver>,
    usb: bool,
}
impl Session {
    fn new(model: Model, mut link: Link, mut step: impl FnMut(&str)) -> Result<Self> {
        let driver: Box<dyn DeviceDriver> = match model.protocol() {
            Protocol::Huawei(_) => Box::new(FreeBuds(model)),
            Protocol::MdrV1 => {
                step("Чтение версии Sony MDR v1");
                Box::new(plugbay_protocols::sony::Xm5::open_v1(link.transport())?)
            }
            Protocol::MdrV2 => {
                step("Чтение функций Sony MDR v2");
                Box::new(plugbay_protocols::sony::Xm5::open_for(
                    link.transport(),
                    model,
                )?)
            }
            Protocol::NtLink(_) => {
                let mut buds = Buds::new(model);
                buds.activate(link.transport())?;
                Box::new(buds)
            }
            Protocol::GalaxyStandard | Protocol::GalaxyNew => {
                Box::new(plugbay_protocols::galaxy::Galaxy(model))
            }
            Protocol::Soundcore => Box::new(plugbay_protocols::soundcore::profile(model)?),
            Protocol::HeyMelody | Protocol::Rcsp | Protocol::EarFun => {
                Box::new(plugbay_protocols::earbuds::Earbuds::new(model)?)
            }
            Protocol::Bose => Box::new(plugbay_protocols::bose::Bmap::open(
                model,
                link.transport(),
            )?),
            Protocol::Jbl | Protocol::Tozo => Box::new(plugbay_protocols::gatt::Headphones::open(
                model,
                link.transport(),
            )?),
            #[cfg(feature = "native")]
            Protocol::UsbHid => Box::new(hid::Battery),
            Protocol::Watch => {
                step("Сопряжение: подтвердите запрос на часах");
                let mut watch = Watch::pair(link.transport(), rand::random())?;
                step("Синхронизация времени");
                watch.execute(link.transport(), clock())?;
                Box::new(watch)
            }
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        Ok(Self {
            link,
            driver,
            usb: model == Model::UsbHeadset,
        })
    }
    fn request(&mut self, op: Command) -> Result<Report> {
        if !self.driver.capabilities().supports(op) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.driver.execute(self.link.transport(), op).map_err(|e| {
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

pub struct DeviceManager {
    pub snapshot: Snapshot,
    scan_warning: Option<(&'static str, TransportError)>,
    sessions: HashMap<DeviceId, Session>,
    demo: bool,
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
            demo,
            radio: None,
        }
    }
    pub fn new(demo: bool) -> Result<Self> {
        let mut hub = Self::empty(demo);
        #[cfg(feature = "native")]
        if !demo {
            return Ok(Self::with_adapter(radio::Radio::default()));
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
        self.snapshot.devices.push(DeviceState {
            id,
            model,
            name: model.name().into(),
            connection: Connection::Nearby,
            battery: Default::default(),
            anc: None,
            noise_tuning: None,
            eq: None,
            bass: None,
            latency: None,
            capabilities: Default::default(),
            last_sync: None,
        });
    }
    fn device(&mut self, id: &DeviceId) -> Result<&mut DeviceState> {
        self.snapshot
            .devices
            .iter_mut()
            .find(|d| d.id == *id)
            .ok_or(io::ErrorKind::NotFound.into())
    }
    fn connect(&mut self, id: &DeviceId, publish: &impl Fn(&Snapshot)) -> Result<()> {
        if self.sessions.contains_key(id) {
            return Ok(());
        }
        let d = self.device(id)?;
        let previous = d.connection;
        d.connection = Connection::Connecting;
        let result = self.establish(id, publish);
        if result.is_err() {
            self.device(id)?.connection = previous;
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
        let mut session = Session::new(model, link, &mut step)?;
        let caps = session.driver.capabilities();
        step("Запрос уровня заряда");
        let Report::Battery(battery) = session.request(Command::Battery)? else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let mut anc = None;
        let mut noise_tuning = None;
        let mut eq = None;
        for (enabled, op, name) in [
            (caps.anc, Command::ReadAnc, "Чтение режима шумоподавления"),
            (caps.equalizer, Command::ReadEq, "Чтение эквалайзера"),
        ] {
            if !enabled {
                continue;
            }
            step(name);
            match session.request(op) {
                Ok(Report::Anc(mode)) => anc = Some(mode),
                Ok(Report::Tuned(tuning)) => {
                    anc = Some(tuning.mode());
                    noise_tuning = Some(tuning);
                }
                Ok(Report::Eq(preset)) => eq = Some(preset),
                // An optional setting can time out on firmware that still reports battery.
                Err(error) if !error.link_lost() => step(&format!("{name}: {}", error.message())),
                Err(error) => return Err(error),
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        let d = self.device(id)?;
        d.capabilities = caps;
        d.battery = battery.clone();
        d.connection = Connection::Connected;
        d.last_sync = Some(now());
        d.anc = anc;
        d.noise_tuning = noise_tuning;
        d.eq = eq;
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
        d.anc = None;
        d.noise_tuning = None;
        d.eq = None;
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
        let report = match self.session(&id)?.request(op) {
            Err(e) if e.link_lost() || matches!(e, TransportError::Timeout(_)) => {
                self.disconnect(&id)?;
                return Err(e);
            }
            r => r?,
        };
        let d = self.device(&id)?;
        d.last_sync = Some(now());
        let event = match report {
            Report::Battery(battery) => {
                if d.battery == battery {
                    return Ok(());
                }
                d.battery = battery.clone();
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

    fn apply_with_progress(&mut self, action: Action, publish: impl Fn(&Snapshot)) -> Result<()> {
        self.snapshot.error = None;
        let connecting = match &action {
            Action::Connect(id) => Some(id.clone()),
            _ => None,
        };
        let result = self.execute(action, &publish);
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
                self.snapshot.error = Some(label.clone());
                self.snapshot.log(Event::System { label });
            }
        }
        publish(&self.snapshot);
        result
    }

    fn execute(&mut self, action: Action, publish: &impl Fn(&Snapshot)) -> Result<()> {
        match action {
            Action::Connect(id) => self.connect(&id, publish),
            Action::Disconnect(id) => self.disconnect(&id),
            Action::Request(id, op) => self.request(id, op),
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
                    let usb = radio.usb();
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
                }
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
                    if let Err(e) = self.request(id.clone(), Command::Battery) {
                        error = Some(e);
                        continue;
                    }
                    let caps = self.device(&id)?.capabilities;
                    for op in [Command::ReadAnc, Command::ReadEq] {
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
}

/// A closed channel means the worker exited; the inner result is the command outcome.
pub type Completion = tokio::sync::oneshot::Receiver<Result<()>>;
type Work = (Action, tokio::sync::oneshot::Sender<Result<()>>);

/// The UI never owns a platform handle or blocks waiting for the radio.
pub struct Controller {
    pub store: Store,
    sender: SyncSender<Work>,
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
        std::thread::spawn(move || {
            let work = || -> Result<()> {
                let runtime = runtime_needed
                    .then(tokio::runtime::Runtime::new)
                    .transpose()?;
                let _guard = runtime.as_ref().map(|rt| rt.enter());
                let mut manager = factory()?;
                let publish = |snapshot: &Snapshot| {
                    output.update(|s| {
                        *s = snapshot.clone();
                        true
                    });
                };
                publish(&manager.snapshot);
                for (action, done) in rx {
                    // The last publication includes the action's diagnostic, if any.
                    let result = manager.apply_with_progress(action, publish);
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
        Self { store, sender }
    }
    /// Resolves only after the final snapshot (including failures) was published.
    pub fn send(&self, action: Action) -> io::Result<Completion> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.sender
            .try_send((action, tx))
            .map(|()| rx)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
                mpsc::TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugbay_core::{Equalizer, NoiseControlMode as Mode};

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
