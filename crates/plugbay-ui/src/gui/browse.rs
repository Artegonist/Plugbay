//! Device discovery controls, independent of rendering and transport.
use plugbay_core::{Connection, DeviceState, Form};
use std::fmt;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    #[default]
    All,
    Audio,
    Watches,
}
impl Category {
    pub const ALL: [Self; 3] = [Self::All, Self::Audio, Self::Watches];
}
impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::All => "Все",
            Self::Audio => "Наушники",
            Self::Watches => "Часы",
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConnectionFilter {
    #[default]
    All,
    Connected,
    Nearby,
    Disconnected,
}
impl ConnectionFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Connected, Self::Nearby, Self::Disconnected];
    fn matches(self, connection: Connection) -> bool {
        match self {
            Self::All => true,
            Self::Connected => matches!(connection, Connection::Connected | Connection::Connecting),
            Self::Nearby => connection == Connection::Nearby,
            Self::Disconnected => connection == Connection::Disconnected,
        }
    }
}
impl fmt::Display for ConnectionFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::All => "Любое подключение",
            Self::Connected => "Подключены",
            Self::Nearby => "Рядом",
            Self::Disconnected => "Отключены",
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    #[default]
    Connection,
    Name,
    Battery,
}
impl Sort {
    pub const ALL: [Self; 3] = [Self::Connection, Self::Name, Self::Battery];
}
impl fmt::Display for Sort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connection => "Сначала подключённые",
            Self::Name => "По имени: А–Я",
            Self::Battery => "Сначала низкий заряд",
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Browse {
    pub category: Category,
    pub connection: ConnectionFilter,
    pub sort: Sort,
}
impl Browse {
    pub fn filtered(self) -> bool {
        self.category != Category::All || self.connection != ConnectionFilter::All
    }
    pub fn reset_filters(&mut self) {
        self.category = Category::All;
        self.connection = ConnectionFilter::All;
    }
    pub fn select<'a>(self, devices: &'a [DeviceState], query: &str) -> Vec<&'a DeviceState> {
        let terms: Vec<_> = query
            .split_whitespace()
            .map(normalize)
            .filter(|term| !term.is_empty())
            .collect();
        let mut matches: Vec<_> = devices
            .iter()
            .filter(|d| {
                let category = match self.category {
                    Category::All => true,
                    Category::Audio => d.model.form() != Form::Watch,
                    Category::Watches => d.model.form() == Form::Watch,
                };
                category
                    && self.connection.matches(d.connection)
                    && (terms.is_empty() || {
                        let name = normalize(&d.name);
                        terms.iter().all(|term| name.contains(term))
                    })
            })
            .collect();
        match self.sort {
            Sort::Connection => matches.sort_by_key(|d| match d.connection {
                Connection::Connected => 0,
                Connection::Connecting => 1,
                Connection::Nearby => 2,
                Connection::Disconnected => 3,
            }),
            Sort::Name => matches.sort_by_cached_key(|d| d.name.to_lowercase()),
            Sort::Battery => matches.sort_by_key(|d| {
                let level = battery_level(d);
                (level.is_none(), level.unwrap_or_default())
            }),
        }
        matches
    }
}
fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Compare the weakest earbud, or the headset itself. A case cannot play audio.
/// Disconnected readings are stale and must not lead the battery sort.
pub(super) fn battery_level(d: &DeviceState) -> Option<u8> {
    (d.connection == Connection::Connected)
        .then(|| {
            d.battery
                .left
                .filter(|_| {
                    !d.battery.status.left.stale && d.battery.status.left.active != Some(false)
                })
                .into_iter()
                .chain(d.battery.right.filter(|_| {
                    !d.battery.status.right.stale && d.battery.status.right.active != Some(false)
                }))
                .min()
                .or(d.battery.device.filter(|_| {
                    !d.battery.status.device.stale && d.battery.status.device.active != Some(false)
                }))
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugbay_core::{BatteryInfo, DeviceId, DeviceModel};

    fn device(
        name: &str,
        model: DeviceModel,
        connection: Connection,
        level: Option<u8>,
    ) -> DeviceState {
        DeviceState {
            id: DeviceId(name.into()),
            name: name.into(),
            model,
            connection,
            battery: BatteryInfo {
                device: level,
                ..Default::default()
            },
            capabilities: Default::default(),
            anc: None,
            noise_tuning: None,
            eq: None,
            bass: None,
            latency: None,
            codec: None,
            tap_bindings: None,
            last_sync: None,
        }
    }
    #[test]
    fn search_combines_terms_and_keeps_category_and_connection() {
        let devices = [
            device(
                "Sony WH-1000XM5",
                DeviceModel::SonyXm5,
                Connection::Connected,
                Some(85),
            ),
            device(
                "Sony WH-1000XM5",
                DeviceModel::SonyXm5,
                Connection::Nearby,
                None,
            ),
            device(
                "CMF Watch Pro 2",
                DeviceModel::CmfWatch2Pro,
                Connection::Connected,
                Some(60),
            ),
        ];
        let browse = Browse {
            category: Category::Audio,
            connection: ConnectionFilter::Connected,
            ..Default::default()
        };
        for query in ["sony xm5", "WH1000XM5", "  XM5  SONY  "] {
            assert_eq!(browse.select(&devices, query), vec![&devices[0]]);
        }
        assert!(browse.select(&devices, "watch").is_empty());
    }
    #[test]
    fn battery_sort_uses_weakest_earbud_and_puts_stale_and_unknown_last() {
        let mut devices = [
            device("unknown", DeviceModel::SonyXm5, Connection::Connected, None),
            device(
                "disconnected",
                DeviceModel::SonyXm5,
                Connection::Disconnected,
                Some(0),
            ),
            device(
                "buds",
                DeviceModel::HuaweiFreeBuds5i,
                Connection::Connected,
                Some(80),
            ),
            device(
                "headset",
                DeviceModel::SonyXm5,
                Connection::Connected,
                Some(25),
            ),
        ];
        devices[2].battery.left = Some(80);
        devices[2].battery.right = Some(0);
        devices[2].battery.case = Some(100);
        let sorted = Browse {
            sort: Sort::Battery,
            ..Default::default()
        }
        .select(&devices, "");
        assert_eq!(
            sorted.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            ["buds", "headset", "unknown", "disconnected"]
        );
        assert_eq!(battery_level(&devices[2]), Some(0));
    }
    #[test]
    fn connecting_devices_stay_visible_and_reset_keeps_sort_order() {
        let devices = [device(
            "headset",
            DeviceModel::SoundcoreQ20i,
            Connection::Connecting,
            None,
        )];
        let mut browse = Browse {
            category: Category::Audio,
            connection: ConnectionFilter::Connected,
            sort: Sort::Name,
        };
        assert_eq!(browse.select(&devices, "").len(), 1);
        browse.reset_filters();
        assert!(!browse.filtered());
        assert_eq!(browse.sort, Sort::Name);
    }
    #[test]
    fn stale_earbud_does_not_trigger_a_live_low_battery_warning() {
        let mut d = device(
            "buds",
            DeviceModel::HuaweiFreeBuds5i,
            Connection::Connected,
            Some(50),
        );
        d.battery.merge(BatteryInfo {
            left: Some(1),
            right: Some(50),
            ..Default::default()
        });
        d.battery.merge(BatteryInfo {
            right: Some(49),
            ..Default::default()
        });
        assert_eq!(d.battery.left, Some(1));
        assert_eq!(battery_level(&d), Some(49));
    }
}
