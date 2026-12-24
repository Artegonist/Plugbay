//! Общие модели устройств и состояние приложения.
use serde::Serialize;
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct DeviceId(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum DeviceModel {
    HuaweiFreeBuds5i,
    CmfBuds2Pro,
    CmfWatch2Pro,
}

impl DeviceModel {
    pub fn name(self) -> &'static str {
        match self {
            Self::HuaweiFreeBuds5i => "HUAWEI FreeBuds 5i",
            Self::CmfBuds2Pro => "CMF Buds 2 Pro",
            Self::CmfWatch2Pro => "CMF Watch 2 Pro",
        }
    }
}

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
    Connected,
    Nearby,
    Disconnected,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BatteryInfo {
    pub device: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceState {
    pub id: DeviceId,
    pub model: DeviceModel,
    pub connection: Connection,
    pub battery: BatteryInfo,
    pub anc: Option<NoiseControlMode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActivityEvent {
    Bluetooth {
        enabled: bool,
    },
    Connection {
        id: DeviceId,
        state: Connection,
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
    pub activity: Vec<ActivityEvent>,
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
