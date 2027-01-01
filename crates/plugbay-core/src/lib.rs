//! Общие модели устройств и состояние приложения.
use serde::Serialize;
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct DeviceId(pub String);

mod devices;
pub use devices::*;
mod controls;
pub use controls::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoiseControlMode {
    Off,
    On,
    Transparency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    Connecting,
    Connected,
    Nearby,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ComponentStatus {
    /// None means the protocol did not provide a separate presence flag.
    pub active: Option<bool>,
    pub charging: Option<bool>,
    pub stale: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BatteryStatus {
    pub device: ComponentStatus,
    pub left: ComponentStatus,
    pub right: ComponentStatus,
    pub case: ComponentStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BatteryInfo {
    pub device: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub status: BatteryStatus,
}

impl BatteryInfo {
    /// Merge a complete battery poll. Missing/offline cells retain last_known.
    /// Zero is a valid percentage unless the protocol explicitly marks it offline.
    pub fn merge(&mut self, report: Self) {
        fn cell(
            last: &mut Option<u8>,
            state: &mut ComponentStatus,
            level: Option<u8>,
            mut next: ComponentStatus,
        ) {
            let level = level.filter(|n| *n <= 100);
            let active = next.active.unwrap_or(level.is_some());
            if active && level.is_some() {
                *last = level;
            }
            next.active = Some(active);
            next.stale = !active || level.is_none();
            if !active {
                next.charging = None;
            }
            *state = next;
        }
        cell(
            &mut self.device,
            &mut self.status.device,
            report.device,
            report.status.device,
        );
        cell(
            &mut self.left,
            &mut self.status.left,
            report.left,
            report.status.left,
        );
        cell(
            &mut self.right,
            &mut self.status.right,
            report.right,
            report.status.right,
        );
        cell(
            &mut self.case,
            &mut self.status.case,
            report.case,
            report.status.case,
        );
    }

    pub fn mark_stale(&mut self) {
        for status in [
            &mut self.status.device,
            &mut self.status.left,
            &mut self.status.right,
            &mut self.status.case,
        ] {
            *status = ComponentStatus {
                active: Some(false),
                stale: true,
                charging: None,
            };
        }
    }

    pub fn has_levels(&self) -> bool {
        self.device
            .or(self.left)
            .or(self.right)
            .or(self.case)
            .is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceState {
    pub id: DeviceId,
    pub model: DeviceModel,
    pub connection: Connection,
    pub battery: BatteryInfo,
    pub anc: Option<NoiseControlMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_tuning: Option<NoiseTuning>,
    pub eq: Option<Equalizer>,
    pub bass: Option<bool>,
    pub latency: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<CodecInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_bindings: Option<Vec<TapBinding>>,
    pub name: String,
    pub capabilities: DeviceCapabilities,
    pub last_sync: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActivityEvent {
    Setting {
        id: DeviceId,
        label: String,
    },
    System {
        label: String,
    },
    Bluetooth {
        enabled: bool,
    },
    Connection {
        id: DeviceId,
        state: Connection,
    },
    ConnectionStep {
        id: DeviceId,
        label: String,
    },
    NoiseControl {
        id: DeviceId,
        mode: NoiseControlMode,
    },
    Battery {
        id: DeviceId,
        battery: BatteryInfo,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub bluetooth: bool,
    pub devices: Vec<DeviceState>,
    pub activity: Vec<Event>,
    pub scanning: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    pub time: u64,
    #[serde(flatten)]
    pub event: ActivityEvent,
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Snapshot {
    pub fn log(&mut self, event: ActivityEvent) {
        self.activity.insert(0, Event { time: now(), event });
        self.activity.truncate(100);
    }
}
#[derive(Clone, Debug)]
pub struct Store(watch::Sender<Snapshot>);

impl Store {
    pub fn new(initial: Snapshot) -> Self {
        Self(watch::channel(initial).0)
    }
    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.0.subscribe()
    }
    pub fn snapshot(&self) -> Snapshot {
        self.0.borrow().clone()
    }
    pub fn update(&self, change: impl FnOnce(&mut Snapshot) -> bool) -> bool {
        self.0.send_if_modified(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_cells_retain_last_known_but_live_zero_is_not_filtered() {
        let mut b = BatteryInfo::default();
        b.merge(BatteryInfo {
            left: Some(80),
            right: Some(70),
            case: Some(60),
            ..Default::default()
        });
        b.merge(BatteryInfo {
            left: Some(79),
            right: Some(69),
            ..Default::default()
        });
        assert_eq!(b.case, Some(60));
        assert!(b.status.case.stale);
        assert_eq!(b.status.case.active, Some(false));
        b.merge(BatteryInfo {
            right: Some(68),
            ..Default::default()
        });
        assert_eq!((b.left, b.right, b.case), (Some(79), Some(68), Some(60)));
        assert!(b.status.left.stale && b.status.case.stale && !b.status.right.stale);
        b.merge(BatteryInfo {
            left: Some(81),
            right: Some(67),
            case: Some(59),
            ..Default::default()
        });
        assert!(!b.status.left.stale && !b.status.case.stale);
        for level in [5, 4, 3, 2, 1, 0] {
            b.merge(BatteryInfo {
                right: Some(level),
                ..Default::default()
            });
            assert_eq!(b.right, Some(level));
            assert_eq!(b.status.right.active, Some(true));
            assert!(!b.status.right.stale);
        }
        b.mark_stale();
        assert_eq!(b.right, Some(0));
        assert!(b.status.right.stale);
    }

    #[test]
    fn explicit_offline_and_invalid_values_cannot_replace_last_known() {
        let mut b = BatteryInfo::default();
        b.merge(BatteryInfo {
            left: Some(42),
            device: Some(30),
            ..Default::default()
        });
        let mut report = BatteryInfo {
            left: Some(0),
            device: Some(255),
            ..Default::default()
        };
        report.status.left.active = Some(false);
        b.merge(report);
        assert_eq!((b.left, b.device), (Some(42), Some(30)));
        assert!(b.status.left.stale && b.status.device.stale);
    }
    #[test]
    fn updates_survive_without_receivers_and_reach_each_subscriber() {
        let store = Store::new(Snapshot::default());
        store.update(|s| {
            s.bluetooth = true;
            true
        });
        let mut a = store.subscribe();
        let b = store.subscribe();
        assert!(a.borrow().bluetooth);
        store.update(|s| {
            s.bluetooth = false;
            true
        });
        assert!(a.has_changed().unwrap() && b.has_changed().unwrap());
        assert!(!a.borrow_and_update().bluetooth);
        assert!(!a.has_changed().unwrap() && b.has_changed().unwrap());
    }
}
