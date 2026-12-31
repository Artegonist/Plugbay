//! Nothing / CMF serial frames. EQ opcodes and values depend on the product.
use crate::{Result, arc, check, invalid, modbus, percent};
use plugbay_core::{BatteryInfo, ComponentStatus, Equalizer, NoiseControlMode as Mode};
pub const FAMILY: &str = "B172";
pub const PREFIX: u8 = 0x55;
pub const SERVICE: u128 = 0xaeac4a03_dff5_498f_843a_34487cf133eb;
pub const INFO: u16 = 0xc006;
pub const BATTERY: u16 = 0xc007;
pub const ANC: u16 = 0xc01e;
pub const SET: u16 = 0xf00f;
pub const EQ: u16 = 0xc01f;
pub const SET_EQ: u16 = 0xf010;
pub const LISTENING: u16 = 0xc050;
pub const SET_LISTENING: u16 = 0xf01d;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tuning {
    #[default]
    Cmf,
    Nothing,
}

impl Tuning {
    pub fn commands(self) -> (u16, u16) {
        match self {
            Self::Cmf => (LISTENING, SET_LISTENING),
            Self::Nothing => (EQ, SET_EQ),
        }
    }
    fn presets(self) -> &'static [Equalizer] {
        use Equalizer::*;
        match self {
            Self::Cmf => &[Dirac, Rock, Electronic, Pop, Vocals, Classical],
            Self::Nothing => &[Default, Vocals, Treble, Bass],
        }
    }
    pub fn encode(self, preset: Equalizer) -> Result<u8> {
        self.presets()
            .iter()
            .position(|&v| v == preset)
            .map(|i| i as u8)
            .ok_or(std::io::ErrorKind::Unsupported.into())
    }
    pub fn decode(self, code: u8) -> Result<Equalizer> {
        self.presets()
            .get(usize::from(code))
            .copied()
            .ok_or(std::io::ErrorKind::Unsupported.into())
    }
}
pub fn mode(data: &[u8]) -> Result<Mode> {
    let field = data
        .chunks(3)
        .find(|item| item.first() == Some(&1))
        .ok_or_else(invalid)?;
    match field {
        [1, 1..=4, ..] => Ok(Mode::On),
        [1, 0 | 5, ..] => Ok(Mode::Off),
        [1, 7 | 0xfe, ..] => Ok(Mode::Transparency),
        _ => Err(invalid()),
    }
}
pub fn battery(data: &[u8]) -> Result<BatteryInfo> {
    let (&count, items) = data.split_first().ok_or_else(invalid)?;
    check(items.len() == usize::from(count) * 2)?;
    let mut b = BatteryInfo::default();
    for pair in items.as_chunks::<2>().0 {
        let v = percent(pair[1] & 127);
        let status = ComponentStatus {
            active: Some(v.is_some()),
            charging: v.map(|_| pair[1] & 128 != 0),
            stale: false,
        };
        match pair[0] {
            1 => {
                b.left = v;
                b.right = v;
                b.status.left = status;
                b.status.right = status;
            }
            2 => {
                b.left = v;
                b.status.left = status;
            }
            3 => {
                b.right = v;
                b.status.right = status;
            }
            4 => {
                b.case = v;
                b.status.case = status;
            }
            6 => {
                b.device = v;
                b.status.device = status;
            }
            _ => {}
        }
    }
    b.device = b
        .device
        .or_else(|| [b.left, b.right].into_iter().flatten().min());
    check(b.device.or(b.case).is_some())?;
    Ok(b)
}
#[derive(Clone, Copy, Debug)]
pub enum Profile {
    Arc,
    Modbus,
}
impl Profile {
    fn crc(self, d: &[u8]) -> u16 {
        match self {
            Self::Arc => arc(d),
            Self::Modbus => modbus(d),
        }
    }
    pub fn frame(self, cmd: u16, seq: u8, data: &[u8]) -> Result<Vec<u8>> {
        check(data.len() <= 255)?;
        let [l, h] = cmd.to_le_bytes();
        let mut a = vec![0x55, 0x60, 1, l, h, data.len() as u8, 0, seq];
        a.extend(data);
        a.extend(self.crc(&a).to_le_bytes());
        Ok(a)
    }
    pub fn parse(self, a: &[u8]) -> Result<(u16, u8, &[u8])> {
        check(
            a.len() >= 10
                && matches!(
                    a[..3],
                    [PREFIX, 0x60, 1] | [PREFIX, 0x20, 1 | 3] | [PREFIX, 0x60, 6]
                )
                && a[6] == 0
                && a.len() == 10 + a[5] as usize,
        )?;
        let (body, crc) = a.split_at(a.len() - 2);
        // B172 can checksum the response payload alone. Never apply to outbound requests.
        check(
            self.crc(body).to_le_bytes() == crc
                || (matches!(self, Self::Modbus)
                    && matches!(a[4], 0x40 | 0xe0)
                    && a[5] != 0
                    && modbus(&body[8..]).to_le_bytes() == crc),
        )?;
        Ok((u16::from_le_bytes([a[3], a[4]]), a[7], &a[8..a.len() - 2]))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_corruption() {
        for p in [Profile::Arc, Profile::Modbus] {
            let mut a = p.frame(0xc007, 4, &[]).unwrap();
            assert_eq!(p.parse(&a).unwrap(), (0xc007, 4, &[][..]));
            for i in 0..a.len() {
                assert!(p.parse(&a[..i]).is_err())
            }
            a[7] ^= 1;
            assert!(p.parse(&a).is_err());
            assert!(p.frame(0, 0, &[0; 256]).is_err())
        }
    }
}

#[cfg(test)]
mod b172_vectors {
    use super::*;
    use hex_literal::hex;
    #[test]
    fn firmware_payload_crc_and_partial_battery() {
        let raw = hex!("556001074005000202025f035f2ca2");
        let (_, _, d) = Profile::Modbus.parse(&raw).unwrap();
        let b = battery(d).unwrap();
        assert_eq!((b.left, b.right, b.case), (Some(95), Some(95), None));
        assert_eq!(
            Profile::Modbus.frame(SET, 203, &[1, 7, 0]).unwrap(),
            hex!("5560010ff00300cb010700c5af")
        );
        assert!(battery(&[2, 2, 32]).is_err());
        assert_eq!(battery(&[2, 2, 128, 3, 255]).unwrap().left, Some(0));
    }
}
