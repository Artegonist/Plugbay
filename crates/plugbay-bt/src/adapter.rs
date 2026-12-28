//! Platform boundary. Construct and use the adapter on the worker thread.
use crate::{DeviceId, Model, Transport};
use plugbay_protocols::check;
use std::io::Result;

pub type Found = Vec<(DeviceId, Model)>;

pub struct Scan {
    pub classic: Result<Found>,
    pub ble: Result<Found>,
}

pub trait RadioAdapter {
    fn scan(&mut self) -> Scan;
    fn open(&mut self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>>;
}

/// Do not infer wire compatibility from a shared family prefix.
pub fn identify(name: &str) -> Option<Model> {
    let name = name.trim().to_ascii_lowercase();
    Some(match name.as_str() {
        "wh-1000xm5" | "sony wh-1000xm5" => Model::SonyXm5,
        "nothing ear (2)" | "ear (2)" => Model::NothingEar2,
        "nothing ear (a)" => Model::NothingEarA,
        "nothing ear" | "nothing ear (2024)" => Model::NothingEar2024,
        "cmf buds pro 2" => Model::CmfBuds2Pro,
        "freebuds 5i" | "huawei freebuds 5i" => Model::HuaweiFreeBuds5i,
        _ if name == "cmf watch pro 2"
            || name.starts_with("cmf watch pro 2-")
            || name.starts_with("cmf watch pro 2 ") =>
        {
            Model::CmfWatch2Pro
        }
        _ => return None,
    })
}

/// Only bind the vendor's control channel, never a generic serial service.
pub fn serial_service(model: Model) -> Result<u128> {
    match model {
        Model::CmfBuds2Pro | Model::NothingEar2 | Model::NothingEarA | Model::NothingEar2024 => {
            Ok(plugbay_protocols::nothing_cmf_buds::SERVICE)
        }
        Model::SonyXm5 => Ok(plugbay_protocols::sony::SERVICE),
        _ => Err(std::io::ErrorKind::Unsupported.into()),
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
        if self.model == Model::SonyXm5 {
            check(b.is_empty() || b[0] == 0x3e)?;
            if let Some(end) = b.iter().position(|&v| v == 0x3c) {
                check(end <= 8207)?;
                return Ok(Some(b.drain(..=end).collect()));
            }
            check(b.len() <= 8207)?;
            return Ok(None);
        }
        let (sync, head) = match self.model {
            Model::CmfWatch2Pro => (0xf5, 11),
            Model::HuaweiFreeBuds5i => (0x5a, 6),
            _ => (0x55, 8),
        };
        if b.len() < head {
            return Ok(None);
        }
        check(b[0] == sync)?;
        let len = u16::from_be_bytes([b[1], b[2]]) as usize;
        let size = match self.model {
            Model::HuaweiFreeBuds5i => len + 5,
            Model::CmfWatch2Pro => {
                let proof = b[3..5] == [255, 255] && b[9..11] == [0, 0x48];
                len + 11 - if proof { 4 } else { 0 }
            }
            _ => usize::from(u16::from_le_bytes([b[5], b[6]])) + 10,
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
        for model in [
            Model::CmfBuds2Pro,
            Model::CmfWatch2Pro,
            Model::HuaweiFreeBuds5i,
            Model::SonyXm5,
            Model::NothingEarA,
            Model::NothingEar2,
            Model::NothingEar2024,
        ] {
            assert_eq!(identify(model.name()), Some(model));
        }
        for name in [
            "LE_WH-1000XM5",
            "WH-1000XM4",
            "Nothing Ear (open)",
            "CMF Buds Pro 20",
            "FreeBuds 5i Pro",
        ] {
            assert_eq!(identify(name), None);
        }
    }
    #[test]
    fn fragmented_and_coalesced() {
        for (m, wire) in [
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
