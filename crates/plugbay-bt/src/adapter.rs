//! Platform boundary. Construct and use the adapter on the worker thread.
use crate::{DeviceId, Model, Transport};
use plugbay_core::Protocol;
use plugbay_protocols::check;
use std::io::Result;

pub type Found = Vec<(DeviceId, Model)>;

pub struct Scan {
    pub classic: Result<Found>,
    pub ble: Result<Found>,
}

pub trait RadioAdapter {
    fn scan(&mut self) -> Scan;
    /// Optional USB HID discovery. Its failure must not hide Bluetooth peers.
    fn usb(&mut self) -> Result<Vec<(DeviceId, String)>> {
        Ok(Vec::new())
    }
    fn open(&mut self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>>;
}

/// Do not infer wire compatibility from a shared family prefix.
pub fn identify(name: &str) -> Option<Model> {
    let name = name.trim().to_ascii_lowercase();
    let name = match name.as_str() {
        "jbl tune230nc tws-le" => "jbl tune230nc tws",
        "jbl wave buds 2-le" => "jbl wave buds 2",
        "bose quietcomfort 35" => "bose qc35",
        "bose quietcomfort 45" => "bose qc45",
        "bose quietcomfort sc" => "bose quietcomfort headphones",
        "buds on" => "galaxy buds on",
        "nothing ear (2024)" => "nothing ear",
        "soundcore q30" => "soundcore life q30",
        "xiaomi redmi buds 8 pro" | "redmi-buds-8-pro" | "redmi buds 8pro" => "redmi buds 8 pro",
        "荣耀earbuds s2" => "honor earbuds s2",
        "荣耀earbuds x10 pro" => "honor earbuds x10 pro",
        n if n.starts_with("cmf watch pro 2-") || n.starts_with("cmf watch pro 2 ") => {
            "cmf watch pro 2"
        }
        n => n,
    };
    // Galaxy Buds often append a four-digit unit code in parentheses.
    let name = name
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(base, id)| {
            base.contains("galaxy buds")
                && id.len() == 4
                && id.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map_or(name, |(base, _)| base);
    Model::CATALOG.iter().find_map(|&(_, model)| {
        let full = model.name();
        let short = match model.protocol() {
            Protocol::Huawei(_) => full.strip_prefix("HUAWEI "),
            Protocol::MdrV1 | Protocol::MdrV2 => full.strip_prefix("Sony "),
            Protocol::GalaxyNew | Protocol::GalaxyStandard => full.strip_prefix("Samsung "),
            Protocol::NtLink(_) if model != Model::NothingEar2024 => full.strip_prefix("Nothing "),
            _ => None,
        };
        (name.eq_ignore_ascii_case(full) || short.is_some_and(|n| name.eq_ignore_ascii_case(n)))
            .then_some(model)
    })
}

/// Resolve the service only after positive model identification.
pub fn serial_service(model: Model) -> Result<u128> {
    use plugbay_protocols::{galaxy, nothing_cmf_buds, sony, soundcore};
    match model.protocol() {
        Protocol::NtLink(_) => Ok(nothing_cmf_buds::SERVICE),
        Protocol::MdrV1 => Ok(sony::SERVICE_V1),
        Protocol::MdrV2 => Ok(sony::SERVICE),
        Protocol::GalaxyStandard => Ok(galaxy::STANDARD),
        Protocol::GalaxyNew => Ok(galaxy::NEW),
        Protocol::Soundcore => soundcore::profile(model)?
            .service
            .ok_or(std::io::ErrorKind::Unsupported.into()),
        Protocol::HeyMelody => Ok(0x0000079a_d102_11e1_9b23_00025b00a5a5),
        Protocol::Rcsp => Ok(0x0000fd2d_0000_1000_8000_00805f9b34fb),
        Protocol::EarFun => Ok(0x00001101_0000_1000_8000_00805f9b34fb),
        _ => Err(std::io::ErrorKind::Unsupported.into()),
    }
}

/// A recognized Soundcore model can advertise firmware-specific vendor services.
/// Never replace a missing vendor channel with an arbitrary SPP service.
pub fn select_serial_service(
    model: Model,
    advertised: impl IntoIterator<Item = u128>,
) -> Result<u128> {
    if model.protocol() != Protocol::Soundcore {
        return serial_service(model);
    }
    let hint = plugbay_protocols::soundcore::profile(model)?.service;
    let mut services: Vec<_> = advertised
        .into_iter()
        .filter(|uuid| {
            uuid & 0xffff_ffff_ffff_ffff_ffff_ffff_fff0_0000
                == 0x0cf12d31_fac3_4553_bd80_d6832e700000
        })
        .collect();
    services.sort_unstable();
    services.dedup();
    if let Some(hint) = hint.filter(|hint| services.contains(hint)) {
        return Ok(hint);
    }
    match services.as_slice() {
        [service] => Ok(*service),
        [] => Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "SDP: сервис Soundcore не найден",
        )),
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "SDP: найдено несколько сервисов Soundcore",
        )),
    }
}

/// RFCOMM reads and GATT notifications can split or combine messages.
pub struct Frames {
    model: Model,
    pub(crate) bytes: Vec<u8>,
}
impl Frames {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            bytes: Vec::new(),
        }
    }
    /// Append a fragment without allowing an unbounded pending frame.
    pub fn push(&mut self, fragment: &[u8]) -> Result<()> {
        check(fragment.len() <= 16384 - self.bytes.len().min(16384))?;
        self.bytes.extend_from_slice(fragment);
        Ok(())
    }
    pub fn take(&mut self) -> Result<Option<Vec<u8>>> {
        let b = &mut self.bytes;
        check(b.len() <= 16384)?;
        let protocol = self.model.protocol();
        if matches!(protocol, Protocol::MdrV1 | Protocol::MdrV2) {
            check(b.is_empty() || b[0] == 0x3e)?;
            if let Some(end) = b.iter().position(|&v| v == 0x3c) {
                check(end <= 8207)?;
                return Ok(Some(b.drain(..=end).collect()));
            }
            check(b.len() <= 8207)?;
            return Ok(None);
        }
        if protocol == Protocol::Bose {
            if b.len() < 4 {
                return Ok(None);
            }
            let size = 4 + usize::from(b[3]);
            return Ok((b.len() >= size).then(|| b.drain(..size).collect()));
        }
        let (sync, head) = match protocol {
            Protocol::HeyMelody => (0xaa, 2),
            Protocol::Rcsp => (0xfe, 7),
            Protocol::EarFun => (0xff, 8),
            Protocol::Watch => (0xf5, 11),
            Protocol::Huawei(_) => (0x5a, 6),
            Protocol::GalaxyStandard | Protocol::GalaxyNew => (0xfd, 3),
            Protocol::Soundcore => (if b.first() == Some(&8) { 8 } else { 9 }, 9),
            Protocol::NtLink(_) => (0x55, 8),
            _ => return Err(std::io::ErrorKind::Unsupported.into()),
        };
        if b.len() < head {
            return Ok(None);
        }
        check(b[0] == sync)?;
        let len = || usize::from(u16::from_be_bytes([b[1], b[2]]));
        let size = match protocol {
            Protocol::HeyMelody => {
                check((7..128).contains(&b[1]))?;
                usize::from(b[1]) + 2
            }
            Protocol::Rcsp => usize::from(u16::from_be_bytes([b[5], b[6]])) + 8,
            Protocol::EarFun => usize::from(b[3]) + 8,
            Protocol::Huawei(_) => len() + 5,
            Protocol::GalaxyStandard | Protocol::GalaxyNew => {
                usize::from(u16::from_le_bytes([b[1], b[2]]) & 0x3ff) + 4
            }
            Protocol::Soundcore => usize::from(u16::from_le_bytes([b[7], b[8]])),
            Protocol::Watch => {
                let proof = b[3..5] == [255, 255] && b[9..11] == [0, 0x48];
                len() + 11 - if proof { 4 } else { 0 }
            }
            Protocol::NtLink(_) => {
                usize::from(u16::from_le_bytes([b[5], b[6]]))
                    + if b[1] & 0x20 == 0 { 8 } else { 10 }
            }
            _ => unreachable!(),
        };
        check((head..=4123).contains(&size))?;
        Ok((b.len() >= size).then(|| b.drain(..size).collect()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use plugbay_protocols::cmf_watch as w;
    #[test]
    fn identification_is_specific() {
        for &(_, model) in Model::CATALOG {
            assert_eq!(identify(model.name()), Some(model));
        }
        for name in [
            "LE_WH-1000XM5",
            "WH-1000XM4 Custom",
            "Nothing Ear (open) Max",
            "Galaxy Buds2 Pro (fake device)",
            "CMF Buds Pro 20",
            "FreeBuds 5i Pro",
            "Soundcore Q20i Pro",
            "Soundcore Space One Plus",
            "REDMI Buds 8",
            "REDMI Buds 8 Pro Max",
        ] {
            assert_eq!(identify(name), None);
        }
        assert_eq!(identify("  soundcore Q20i  "), Some(Model::SoundcoreQ20i));
        assert_eq!(identify(" Redmi Buds 8 Pro "), Some(Model::RedmiBuds8Pro));
        assert_eq!(identify("redmi-buds-8-pro"), Some(Model::RedmiBuds8Pro));
        assert_eq!(
            serial_service(Model::RedmiBuds8Pro).unwrap(),
            0x0000fd2d_0000_1000_8000_00805f9b34fb
        );
        assert_eq!(
            identify("soundcore Space One"),
            Some(Model::SoundcoreSpaceOne)
        );
        assert_eq!(
            identify("soundcore Space One Pro"),
            Some(Model::SoundcoreSpace)
        );
    }
    #[test]
    fn soundcore_selects_only_an_unambiguous_advertised_vendor_service() {
        let vendor = 0x0cf12d31_fac3_4553_bd80_d6832e7b3004;
        let other = 0x0cf12d31_fac3_4553_bd80_d6832e7b3035;
        let spp = 0x00001101_0000_1000_8000_00805f9b34fb;
        assert_eq!(
            select_serial_service(Model::SoundcoreQ20i, [spp, vendor, vendor]).unwrap(),
            vendor
        );
        assert!(select_serial_service(Model::SoundcoreQ20i, [spp]).is_err());
        assert!(select_serial_service(Model::SoundcoreQ20i, [vendor, other]).is_err());
        assert!(select_serial_service(Model::SoundcoreQ20i, [vendor ^ (1 << 64)]).is_err());
        let known = serial_service(Model::SoundcoreQ30).unwrap();
        assert_eq!(
            select_serial_service(Model::SoundcoreQ30, [other, known]).unwrap(),
            known
        );
        assert_eq!(
            select_serial_service(Model::SonyXm5, [vendor]).unwrap(),
            serial_service(Model::SonyXm5).unwrap()
        );
    }
    #[test]
    fn fragmented_and_coalesced() {
        for (m, wire) in [
            (Model::OppoEncoAir3Pro, vec![0xaa, 7, 0, 0, 6, 1, 1, 0, 0]),
            (
                Model::EarFunAirPro4,
                vec![255, 3, 0, 2, 0, 10, 0x83, 6, 0, 100],
            ),
            (
                Model::RedmiBuds5,
                vec![0xfe, 0xdc, 0xba, 0, 0xf2, 0, 2, 0, 4, 0xef],
            ),
            (Model::BoseQc45, vec![31, 3, 3, 1, 0]),
            (
                Model::Galaxy2,
                plugbay_protocols::galaxy::frame(0x77, &[1], false).unwrap(),
            ),
            (
                Model::SoundcoreLiberty5,
                plugbay_protocols::soundcore::frame(0x0601, &[1, 80, 0, 0, 0, 0, 0], false)
                    .unwrap(),
            ),
            (
                Model::SonyXm5,
                plugbay_protocols::sony::frame(12, 0, &[0x23, 0, 60, 0]),
            ),
            (
                Model::HuaweiFreeBuds5i,
                plugbay_protocols::huawei_freebuds::frame(0x0108, &[(1, &[])]).unwrap(),
            ),
            (
                Model::CmfBuds2Pro,
                plugbay_protocols::nothing_cmf_buds::Profile::Modbus
                    .frame(0x4007, 5, &[1, 2, 55])
                    .unwrap(),
            ),
            (
                Model::CmfWatch2Pro,
                w::frame(w::BATTERY, &[50, 1], Some(&rand::random())).unwrap(),
            ),
        ] {
            let mut f = Frames::new(m);
            for &b in &wire[..wire.len() - 1] {
                f.push(&[b]).unwrap();
                assert!(f.take().unwrap().is_none())
            }
            f.bytes.push(*wire.last().unwrap());
            f.push(&wire).unwrap();
            for _ in 0..2 {
                assert_eq!(f.take().unwrap().as_ref(), Some(&wire))
            }
            assert!(f.bytes.is_empty());
        }
    }
}
