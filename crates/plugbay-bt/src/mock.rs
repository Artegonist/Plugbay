//! Локальный симулятор уровня устройства, без радиосвязи и файлов состояния.
use plugbay_core::{
    ActivityEvent, BatteryInfo, Connection, DeviceId, DeviceModel, DeviceState, NoiseControlMode,
    Snapshot, Store,
};

#[derive(Clone, Debug)]
pub struct MockTransport {
    pub store: Store,
}

impl Default for MockTransport {
    fn default() -> Self {
        let huawei = DeviceId("mock-freebuds".into());
        let watch = DeviceId("mock-watch".into());
        Self {
            store: Store::new(Snapshot {
                bluetooth: true,
                devices: vec![
                    DeviceState {
                        id: huawei.clone(),
                        model: DeviceModel::HuaweiFreeBuds5i,
                        connection: Connection::Connected,
                        battery: BatteryInfo {
                            device: Some(82),
                            left: Some(82),
                            right: Some(79),
                            case: Some(64),
                        },
                        anc: Some(NoiseControlMode::On),
                    },
                    DeviceState {
                        id: watch,
                        model: DeviceModel::CmfWatch2Pro,
                        connection: Connection::Nearby,
                        battery: BatteryInfo {
                            device: Some(67),
                            ..Default::default()
                        },
                        anc: None,
                    },
                    DeviceState {
                        id: DeviceId("mock-cmf".into()),
                        model: DeviceModel::CmfBuds2Pro,
                        connection: Connection::Disconnected,
                        battery: BatteryInfo::default(),
                        anc: None,
                    },
                ],
                activity: vec![
                    ActivityEvent::Bluetooth { enabled: true },
                    ActivityEvent::Connection {
                        id: huawei,
                        state: Connection::Connected,
                    },
                ],
            }),
        }
    }
}

impl MockTransport {
    pub fn set_anc(&self, mode: NoiseControlMode) -> Result<(), &'static str> {
        let mut found = false;
        self.store.update(|s| {
            let Some(d) = s
                .devices
                .iter_mut()
                .find(|d| d.connection == Connection::Connected && d.anc.is_some())
            else {
                return false;
            };
            found = true;
            if d.anc == Some(mode) {
                return false;
            }
            d.anc = Some(mode);
            s.activity.push(ActivityEvent::NoiseControl {
                id: d.id.clone(),
                mode,
            });
            true
        });
        found
            .then_some(())
            .ok_or("Нет подключённых наушников с ANC")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emits_only_actual_changes() {
        let mock = MockTransport::default();
        let mut rx = mock.store.subscribe();
        mock.set_anc(NoiseControlMode::On).unwrap();
        assert!(!rx.has_changed().unwrap());
        mock.set_anc(NoiseControlMode::Transparency).unwrap();
        assert!(rx.has_changed().unwrap());
        let state = rx.borrow_and_update();
        assert_eq!(state.devices[0].anc, Some(NoiseControlMode::Transparency));
        assert_eq!(state.devices[1].anc, None);
        assert!(matches!(
            state.activity.last(),
            Some(ActivityEvent::NoiseControl {
                mode: NoiseControlMode::Transparency,
                ..
            })
        ));
    }
    #[test]
    fn never_targets_disconnected_buds_or_a_watch() {
        let mock = MockTransport::default();
        mock.store.update(|s| {
            s.devices.remove(0);
            true
        });
        assert!(mock.set_anc(NoiseControlMode::Off).is_err());
    }
}
