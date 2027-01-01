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
    /// The worker is the sole owner. New operations replace the previous signal.
    fn set_cancellation(&mut self, _cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>) {
    }
    fn reset(&mut self) {}
    fn scan(&mut self) -> Scan;
    /// Peers already connected by the OS during the last scan; never initiates audio pairing.
    fn connected_devices(&self) -> &[DeviceId] {
        &[]
    }
    /// Optional USB HID discovery. Its failure must not hide Bluetooth peers.
    fn usb(&mut self) -> Result<Vec<(DeviceId, String)>> {
        Ok(Vec::new())
    }
    fn open(&mut self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>>;
}

/// Do not infer wire compatibility from a shared family prefix.
pub fn identify(name: &str) -> Option<Model> {
    let name = name.trim().to_ascii_lowercase();
    // Whitespace and the Chinese brand do not change the exact Air8 Pro model.
    let compact: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    if matches!(compact.as_str(), "realmebudsair8pro" | "真我budsair8pro") {
        return Some(Model::RealmeBudsAir8Pro);
    }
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
        "realme buds air8 pro" => "realme buds air 8 pro",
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
        Protocol::Realme => Ok(plugbay_protocols::realme::SERVICE),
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
    bytes: Vec<u8>,
    offset: usize,
    proof_crc: Option<[u8; 4]>,
    searched: usize,
}
impl Frames {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            bytes: Vec::new(),
            offset: 0,
            proof_crc: None,
            searched: 0,
        }
    }
    /// Append a fragment without allowing an unbounded pending frame.
    pub fn push(&mut self, fragment: &[u8]) -> Result<()> {
        const MAX_PENDING: usize = 16 * 1024;
        if fragment.len() > MAX_PENDING - (self.bytes.len() - self.offset) {
            self.clear();
            return Err(plugbay_protocols::invalid());
        }
        if self.offset > 0
            && self.bytes.len() + fragment.len() > self.bytes.capacity().min(MAX_PENDING)
        {
            self.bytes.drain(..self.offset);
            self.offset = 0;
        }
        self.bytes.extend_from_slice(fragment);
        Ok(())
    }
    fn clear(&mut self) {
        self.bytes.clear();
        self.offset = 0;
        self.proof_crc = None;
        self.searched = 0;
    }
    pub fn take(&mut self) -> Result<Option<Vec<u8>>> {
        let pending = &self.bytes[self.offset..];
        if let Some(crc) = self.proof_crc {
            if pending.len() < 4 && crc.starts_with(pending) {
                return Ok(None);
            }
            if pending.starts_with(&crc) {
                self.offset += 4;
            }
            self.proof_crc = None;
        }
        let pending = &self.bytes[self.offset..];
        let protocol = self.model.protocol();
        let size = match frame_size(protocol, pending, self.searched) {
            Ok(Some(size)) if pending.len() >= size => size,
            Ok(_) => {
                if matches!(protocol, Protocol::MdrV1 | Protocol::MdrV2) {
                    self.searched = pending.len();
                }
                return Ok(None);
            }
            Err(error) => {
                // No reliable frame boundary remains. Do not retry the same bad header forever.
                self.clear();
                return Err(error);
            }
        };
        let frame = pending[..size].to_vec();
        self.searched = 0;
        if self.model.protocol() == Protocol::Watch && size == 59 {
            self.proof_crc = plugbay_protocols::cmf_watch::omitted_proof_crc(&frame);
        }
        self.offset += size;
        if self.offset == self.bytes.len() {
            self.bytes.clear();
            self.offset = 0;
        }
        Ok(Some(frame))
    }
}

// The transport owns buffering; the length calculation never reads beyond a header.
fn frame_size(protocol: Protocol, b: &[u8], searched: usize) -> Result<Option<usize>> {
    if protocol == Protocol::Realme {
        return plugbay_protocols::realme::frame_size(b);
    }
    if matches!(protocol, Protocol::MdrV1 | Protocol::MdrV2) {
        check(b.is_empty() || b[0] == 0x3e)?;
        if let Some(pos) = b
            .get(searched..)
            .ok_or_else(plugbay_protocols::invalid)?
            .iter()
            .position(|&v| v == 0x3c)
        {
            let end = searched + pos;
            check(end <= 8207)?;
            return Ok(Some(end + 1));
        }
        check(b.len() <= 8207)?;
        return Ok(None);
    }
    if protocol == Protocol::Bose {
        if b.len() < 4 {
            return Ok(None);
        }
        let size = 4 + usize::from(b[3]);
        return Ok(Some(size));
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
    check(b.is_empty() || b[0] == sync)?;
    if b.len() < head {
        return Ok(None);
    }
    let len = || usize::from(u16::from_be_bytes([b[1], b[2]]));
    let size = match protocol {
        Protocol::HeyMelody => {
            check((7..128).contains(&b[1]))?;
            usize::from(b[1]) + 2
        }
        Protocol::Rcsp => {
            check(b[1..3] == [0xdc, 0xba])?;
            let payload = usize::from(u16::from_be_bytes([b[5], b[6]]));
            check(payload <= 4096)?;
            payload + 8
        }
        Protocol::EarFun => usize::from(b[3]) + 8,
        Protocol::Huawei(_) => {
            check(b[3] == 0 && (3..=4093).contains(&len()))?;
            len() + 5
        }
        Protocol::GalaxyStandard | Protocol::GalaxyNew => {
            let length = usize::from(u16::from_le_bytes([b[1], b[2]]) & 0x3ff);
            check(length >= 3)?;
            length + 4
        }
        Protocol::Soundcore => {
            let length = usize::from(u16::from_le_bytes([b[7], b[8]]));
            check((10..=4106).contains(&length))?;
            length
        }
        Protocol::Watch => {
            check(len() >= 4 && b[5..9] == [0, 1, 0, 1])?;
            if let Some(short) = b.get(..59)
                && let Some(crc) = plugbay_protocols::cmf_watch::omitted_proof_crc(short)
                && (b.len() == 59 || (b[59] == sync && !b[59..].starts_with(&crc)))
            {
                return Ok(Some(59));
            }
            len() + 11
        }
        Protocol::NtLink(_) => {
            let checksum = b[1] & 0x20 != 0;
            check(!checksum || b[6] == 0)?;
            usize::from(u16::from_le_bytes([b[5], b[6]])) + if checksum { 10 } else { 8 }
        }
        _ => return Err(std::io::ErrorKind::Unsupported.into()),
    };
    check((head..=4123).contains(&size))?;
    Ok(Some(size))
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
            "realme Buds Air 8",
            "realme Buds Air8 Pro Max",
            "realme Buds Air 7 Pro",
        ] {
            assert_eq!(identify(name), None);
        }
        assert_eq!(identify("  soundcore Q20i  "), Some(Model::SoundcoreQ20i));
        assert_eq!(
            identify("  realme Buds Air8 Pro  "),
            Some(Model::RealmeBudsAir8Pro)
        );
        assert_eq!(
            serial_service(Model::RealmeBudsAir8Pro).unwrap(),
            plugbay_protocols::realme::SERVICE
        );
        assert!(!Model::RealmeBudsAir8Pro.is_ble());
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
    fn realme_stream_preserves_leb128_headers_and_every_fragment_boundary() {
        use plugbay_protocols::realme;
        for n in [0, 8, 120, 121, 124, 250, 4089] {
            let raw = realme::frame(0x8108, 3, &vec![0; n]).unwrap();
            for split in 0..=raw.len() {
                let mut frames = Frames::new(Model::RealmeBudsAir8Pro);
                frames.push(&raw[..split]).unwrap();
                if split < raw.len() {
                    assert_eq!(frames.take().unwrap(), None);
                }
                frames.push(&raw[split..]).unwrap();
                assert_eq!(frames.take().unwrap().as_deref(), Some(raw.as_slice()));
                assert_eq!(frames.take().unwrap(), None);
            }
        }
        let a = realme::frame(0x8106, 1, &[0, 1, 1, 80]).unwrap();
        let b = realme::frame(0x810c, 2, &[0, 1, 1, 8]).unwrap();
        let mut frames = Frames::new(Model::RealmeBudsAir8Pro);
        frames.push(&[a.as_slice(), b.as_slice()].concat()).unwrap();
        assert_eq!(frames.take().unwrap(), Some(a.clone()));
        assert_eq!(frames.take().unwrap(), Some(b));
        frames.push(&[0xaa, 0x80, 0x80, 0x80]).unwrap();
        assert!(frames.take().is_err());
        frames.push(&a).unwrap();
        assert_eq!(frames.take().unwrap(), Some(a));
    }
    #[test]
    fn realme_global_and_cn_aliases_still_require_air8_pro() {
        for name in [
            "真我Buds Air8 Pro",
            "真我 Buds Air 8 Pro",
            "realme  Buds Air8 Pro",
            " REALME BUDS AIR 8 PRO ",
        ] {
            assert_eq!(identify(name), Some(Model::RealmeBudsAir8Pro), "{name}");
        }
        for name in [
            "真我Buds Air8",
            "真我Buds Air7 Pro",
            "真我Buds Air8 Pro Max",
            "realme Buds Air 8 Pro 2",
        ] {
            assert_eq!(identify(name), None, "{name}");
        }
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
            f.push(&wire[wire.len() - 1..]).unwrap();
            f.push(&wire).unwrap();
            for _ in 0..2 {
                assert_eq!(f.take().unwrap().as_ref(), Some(&wire))
            }
            assert!(f.bytes.is_empty());
        }
    }

    #[test]
    fn freebuds_all_lengths_and_every_fragment_boundary() {
        use plugbay_protocols::huawei_freebuds as h;
        for length in 0..=u16::MAX {
            let [high, low] = length.to_be_bytes();
            let header = [0x5a, high, low, 0, 1, 8];
            let size = frame_size(Model::HuaweiFreeBuds5i.protocol(), &header, 0);
            if (3..=4093).contains(&length) {
                assert_eq!(size.unwrap(), Some(usize::from(length) + 5));
            } else {
                assert!(size.is_err());
            }
        }
        let msg = h::frame(h::BATTERY, &[(1, &[83]), (2, &[0, 97, 255])]).unwrap();
        for split in 0..msg.len() {
            let mut reader = Frames::new(Model::HuaweiFreeBuds5i);
            reader.push(&msg[..split]).unwrap();
            assert!(reader.take().unwrap().is_none());
            reader.push(&msg[split..]).unwrap();
            reader.push(&msg).unwrap();
            for _ in 0..2 {
                assert_eq!(reader.take().unwrap().unwrap(), msg);
            }
            assert!(reader.take().unwrap().is_none());
        }
    }

    #[test]
    fn invalid_header_and_overflow_do_not_poison_next_read() {
        for (model, bad) in [
            (Model::HuaweiFreeBuds5i, vec![0x5a, 0, 0, 0, 1, 8]),
            (Model::SoundcoreLiberty5, vec![9, 255, 0, 0, 1, 0, 0, 9, 0]),
            (Model::RedmiBuds5, vec![0xfe, 0xdc, 0xba, 0, 0, 0x10, 1]),
            (Model::Galaxy2, vec![0xfd, 2, 0]),
            (Model::CmfBuds2Pro, vec![0x55, 0x60, 1, 0, 0, 0, 1, 0]),
            (
                Model::CmfWatch2Pro,
                vec![0xf5, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0],
            ),
        ] {
            let mut reader = Frames::new(model);
            reader.push(&bad).unwrap();
            assert_eq!(
                reader.take().unwrap_err().kind(),
                std::io::ErrorKind::InvalidData
            );
            assert!(reader.take().unwrap().is_none());
        }
        let mut reader = Frames::new(Model::HuaweiFreeBuds5i);
        reader.push(&[0; 16384]).unwrap();
        assert!(reader.push(&[1]).is_err());
        let wire = plugbay_protocols::huawei_freebuds::frame(0x0108, &[]).unwrap();
        reader.push(&wire).unwrap();
        assert_eq!(reader.take().unwrap().unwrap(), wire);
    }

    #[test]
    fn full_or_short_watch_proof_preserves_next_frame_even_at_crc_split() {
        let proof = w::frame(w::PROOF, &[42; 48], None).unwrap();
        let next = w::frame(w::PAIR, &[1; 48], None).unwrap();
        for len in [59, 63] {
            for split in 0..=len {
                let mut frames = Frames::new(Model::CmfWatch2Pro);
                frames.push(&proof[..split]).unwrap();
                let first = frames.take().unwrap();
                frames.push(&proof[split..len]).unwrap();
                frames.push(&next).unwrap();
                let first = first.unwrap_or_else(|| frames.take().unwrap().unwrap());
                assert_eq!(w::parse(&first, None).unwrap(), (w::PROOF, vec![42; 48]));
                assert_eq!(frames.take().unwrap().unwrap(), next);
                assert!(frames.take().unwrap().is_none());
            }
        }
    }
}
