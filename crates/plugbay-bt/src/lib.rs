//! Host sessions, a bounded worker for iced, and interchangeable wire transports.
mod mock;
mod radio;
pub use mock::MockTransport;
use plugbay_core::{
    ActivityEvent as Event, Command, Connection, DeviceId, DeviceModel as Model, DeviceState,
    Report, Snapshot, Store, now,
};
use plugbay_protocols::drivers::{B172, FreeBuds, Watch};
pub use plugbay_protocols::{DeviceDriver, Transport};
pub use radio::PLATFORM;
use std::{
    collections::HashMap,
    io::{self, Result},
    sync::mpsc::{self, SyncSender},
};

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
}
impl Session {
    fn new(model: Model, mut link: Link) -> Result<Self> {
        let driver: Box<dyn DeviceDriver> = match model {
            Model::HuaweiFreeBuds5i => Box::new(FreeBuds),
            Model::CmfBuds2Pro => Box::new(B172::default()),
            Model::CmfWatch2Pro => {
                let mut watch = Watch::pair(link.transport(), rand::random())?;
                watch.execute(link.transport(), clock())?;
                Box::new(watch)
            }
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        Ok(Self { link, driver })
    }
    fn request(&mut self, op: Command) -> Result<Report> {
        if !self.driver.capabilities().supports(op) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.driver.execute(self.link.transport(), op)
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Connect(DeviceId),
    Disconnect(DeviceId),
    Request(DeviceId, Command),
    /// Change one virtual cell without replaying stale readings from the UI.
    Level(DeviceId, usize, u8),
    Scan,
    Refresh,
}

pub struct DeviceManager {
    pub snapshot: Snapshot,
    sessions: HashMap<DeviceId, Session>,
    demo: bool,
    radio: radio::Radio,
}
impl DeviceManager {
    pub fn new(demo: bool) -> Result<Self> {
        let mut hub = Self {
            snapshot: Snapshot::default(),
            sessions: HashMap::new(),
            demo,
            radio: Default::default(),
        };
        if demo {
            hub.snapshot.bluetooth = true;
            hub.snapshot.log(Event::System {
                label: "Эмулятор запущен".into(),
            });
            for (id, model) in [
                ("mock-freebuds", Model::HuaweiFreeBuds5i),
                ("mock-watch", Model::CmfWatch2Pro),
                ("mock-cmf", Model::CmfBuds2Pro),
            ] {
                let id = DeviceId(id.into());
                hub.register(id.clone(), model);
                hub.connect(&id)?;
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
    fn connect(&mut self, id: &DeviceId) -> Result<()> {
        if self.sessions.contains_key(id) {
            return Ok(());
        }
        let d = self.device(id)?;
        let model = d.model;
        let defaults = match model {
            Model::HuaweiFreeBuds5i => [82, 79, 64],
            Model::CmfBuds2Pro => [72, 68, 94],
            _ => [62, 0, 0],
        };
        let b = &d.battery;
        let levels = [
            b.left.or(b.device).unwrap_or(defaults[0]),
            b.right.unwrap_or(defaults[1]),
            b.case.unwrap_or(defaults[2]),
        ];
        let link = if self.demo {
            Link::Virtual(MockTransport::new(model, levels))
        } else {
            Link::Native(self.radio.open(id, model)?)
        };
        let mut session = Session::new(model, link)?;
        let caps = session.driver.capabilities();
        let Report::Battery(battery) = session.request(Command::Battery)? else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let d = self.device(id)?;
        d.capabilities = caps;
        d.battery = battery.clone();
        d.connection = Connection::Connected;
        d.last_sync = Some(now());
        if caps.anc
            && let Ok(Report::Anc(mode)) = session.request(Command::ReadAnc)
        {
            d.anc = Some(mode)
        }
        if caps.equalizer
            && let Ok(Report::Eq(eq)) = session.request(Command::ReadEq)
        {
            d.eq = Some(eq)
        }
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
        d.connection = Connection::Disconnected;
        d.anc = None;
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
        let report = match self.session(&id)?.request(op) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::NotConnected
                        | io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::TimedOut
                ) =>
            {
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
                if d.anc == Some(mode) {
                    return Ok(());
                }
                d.anc = Some(mode);
                Event::NoiseControl { id, mode }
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
    pub fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Connect(id) => self.connect(&id),
            Action::Disconnect(id) => self.disconnect(&id),
            Action::Request(id, op) => self.request(id, op),
            Action::Level(id, index, level) => {
                let Link::Virtual(peer) = &mut self.session(&id)?.link else {
                    return Err(io::ErrorKind::Unsupported.into());
                };
                peer.set_level(index, level)?;
                self.request(id, Command::Battery)
            }
            Action::Scan => {
                if !self.demo {
                    let found = self.radio.scan()?;
                    self.snapshot.bluetooth = true;
                    self.snapshot
                        .devices
                        .retain(|d| self.sessions.contains_key(&d.id));
                    for (id, model) in found {
                        self.register(id, model)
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
                    if self.device(&id)?.capabilities.anc
                        && let Err(e) = self.request(id, Command::ReadAnc)
                    {
                        error = Some(e)
                    }
                }
                error.map_or(Ok(()), Err)
            }
        }
    }
}

/// The UI never owns a platform handle or blocks waiting for the radio.
pub struct Controller {
    pub store: Store,
    sender: SyncSender<Action>,
}
impl Controller {
    pub fn spawn(demo: bool) -> Self {
        let store = Store::new(Snapshot {
            scanning: !demo,
            ..Default::default()
        });
        let output = store.clone();
        let (sender, rx) = mpsc::sync_channel(16);
        std::thread::spawn(move || {
            let work = || -> Result<()> {
                let runtime = if demo {
                    None
                } else {
                    Some(tokio::runtime::Runtime::new()?)
                };
                let _guard = runtime.as_ref().map(|rt| rt.enter());
                let mut manager = DeviceManager::new(demo)?;
                let publish = |hub: &DeviceManager| {
                    output.update(|s| {
                        *s = hub.snapshot.clone();
                        true
                    })
                };
                publish(&manager);
                for action in rx {
                    let busy = matches!(action, Action::Scan | Action::Connect(_));
                    if busy {
                        manager.snapshot.scanning = true;
                        publish(&manager);
                    }
                    let result = manager.apply(action);
                    manager.snapshot.scanning = false;
                    manager.snapshot.error = result.err().map(|e| {
                        match e.kind() {
                            io::ErrorKind::PermissionDenied => {
                                "Нет разрешения Bluetooth или сопряжение отклонено"
                            }
                            io::ErrorKind::TimedOut => "Устройство не ответило вовремя",
                            io::ErrorKind::NotConnected => "Устройство отключено",
                            io::ErrorKind::InvalidData => "Неожиданный ответ устройства",
                            _ => "Нет связи. Проверьте Bluetooth и сопряжение",
                        }
                        .to_string()
                    });
                    if let Some(label) = manager.snapshot.error.clone() {
                        manager.snapshot.log(Event::System { label });
                    }
                    publish(&manager);
                }
                Ok(())
            };
            if work().is_err() {
                output.update(|s| {
                    s.scanning = false;
                    s.error = Some("Ошибка запуска транспорта".into());
                    true
                });
            }
        });
        Self { store, sender }
    }
    pub fn send(&self, action: Action) -> Result<()> {
        self.sender
            .try_send(action)
            .map_err(|_| io::ErrorKind::WouldBlock.into())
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
    fn emulator_manager_contains_only_the_three_virtual_devices() {
        let mut hub = DeviceManager::new(true).unwrap();
        assert_eq!(hub.snapshot.devices.len(), 3);
        assert!(
            hub.snapshot
                .devices
                .iter()
                .all(|device| device.id.0.starts_with("mock-"))
        );
        let id = hub.snapshot.devices[0].id.clone();
        hub.apply(Action::Level(id.clone(), 0, 3)).unwrap();
        assert_eq!(hub.device(&id).unwrap().battery.left, Some(3));
        let reset = DeviceManager::new(true).unwrap();
        assert_eq!(reset.snapshot.devices[0].battery.left, Some(82));
    }

    #[test]
    fn sessions_are_addressed_and_do_not_share_settings() {
        let mut hub = DeviceManager::new(true).unwrap();
        let [h, w, c] = [0, 1, 2].map(|i| hub.snapshot.devices[i].id.clone());
        for (id, mode, preset) in [
            (c.clone(), Mode::Transparency, Equalizer::Bass),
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
        assert_eq!(hub.device(&c).unwrap().eq, Some(Equalizer::Bass));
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
