use crate::{Result, check, invalid, percent, xmodem};
use plugbay_core::{BatteryInfo, ComponentStatus, NoiseControlMode as Mode};
pub const PREFIX: u8 = 0x5a;
pub const EQ: u16 = 0x2b4a;
pub const SET_EQ: u16 = 0x2b49;
pub const CHANNEL: u8 = 16;
pub const BATTERY: u16 = 0x0108;
pub const BATTERY_NOTIFY: u16 = 0x0127;
pub const ANC: u16 = 0x2b2a;
pub const SET: u16 = 0x2b04;
pub const PUSH: u16 = 0x2b03;
pub fn frame(cmd: u16, tlvs: &[(u8, &[u8])]) -> Result<Vec<u8>> {
    check(tlvs.len() <= (4096 - 6) / 2)?;
    let mut a = Vec::with_capacity(8 + 2 * tlvs.len());
    a.extend([PREFIX, 0, 0, 0]);
    a.extend(cmd.to_be_bytes());
    for (tag, val) in tlvs {
        a.extend([*tag, u8::try_from(val.len()).map_err(|_| invalid())?]);
        a.extend_from_slice(val);
        check(a.len() <= 4096)?
    }
    let size = (a.len() - 3) as u16;
    a[1..3].copy_from_slice(&size.to_be_bytes());
    a.extend(xmodem(&a).to_be_bytes());
    Ok(a)
}
#[derive(Debug)]
pub struct Packet<'a> {
    pub cmd: u16,
    pub fields: Vec<(u8, &'a [u8])>,
}
impl<'a> Packet<'a> {
    pub fn get(&self, tag: u8) -> Result<&'a [u8]> {
        self.fields
            .iter()
            .find(|v| v.0 == tag)
            .map(|v| v.1)
            .ok_or_else(invalid)
    }
    pub fn battery(&self) -> Result<BatteryInfo> {
        check(matches!(self.cmd, BATTERY | BATTERY_NOTIFY))?;
        let mut b = BatteryInfo::default();
        if let Ok([n]) = self.get(1) {
            b.device = percent(*n)
        }
        if let Ok([l, r, c]) = self.get(2) {
            // TLV 3 contains charging flags, not lid/wear state. Firmware
            // reports a silent cell as zero (or an out-of-range sentinel).
            // Accept zero when charging, or when the aggregate and all
            // reported buds are empty. Other separate zeros are ambiguous
            // without presence data; keep last_known (docs/tws-battery.md).
            // Other protocols retain their own zero conventions.
            let charging = self.get(3).ok().filter(|v| v.len() == 3);
            let empty_pair =
                b.device == Some(0) && [*l, *r].into_iter().all(|n| !(1..=100).contains(&n));
            for (i, (raw, level, status)) in [
                (*l, &mut b.left, &mut b.status.left),
                (*r, &mut b.right, &mut b.status.right),
                (*c, &mut b.case, &mut b.status.case),
            ]
            .into_iter()
            .enumerate()
            {
                let charging = charging.map(|v| v[i] != 0);
                *level = percent(raw)
                    .filter(|n| *n != 0 || charging == Some(true) || (i < 2 && empty_pair));
                *status = ComponentStatus {
                    active: Some(level.is_some()),
                    charging,
                    stale: false,
                };
            }
        }
        check(b.has_levels() || matches!(self.get(2), Ok([_, _, _])))?;
        Ok(b)
    }
}
pub fn parse(a: &[u8]) -> Result<Packet<'_>> {
    decode(a, None)
}
/// Validate every TLV, but only materialize fields for the requested command.
pub(crate) fn decode(a: &[u8], expected: Option<u16>) -> Result<Packet<'_>> {
    check(
        (8..=4098).contains(&a.len())
            && a[0] == 0x5a
            && a[3] == 0
            && a.len() == 5 + u16::from_be_bytes([a[1], a[2]]) as usize
            && xmodem(a) == 0,
    )?;
    let cmd = u16::from_be_bytes([a[4], a[5]]);
    let collect = expected.is_none_or(|id| id == cmd);
    let mut fields = vec![];
    let mut data = &a[6..a.len() - 2];
    while !data.is_empty() {
        check(data.len() >= 2)?;
        let end = 2 + data[1] as usize;
        check(end <= data.len())?;
        if collect {
            fields.push((data[0], &data[2..end]));
        }
        data = &data[end..]
    }
    Ok(Packet { cmd, fields })
}
pub fn mode(n: u8) -> Result<Mode> {
    match n {
        0 => Ok(Mode::Off),
        1 => Ok(Mode::On),
        2 => Ok(Mode::Transparency),
        _ => Err(invalid()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use hex_literal::hex;
    #[test]
    fn truncated_tlv_even_with_correct_crc_and_maximum_valid_frame() {
        let mut wire = frame(BATTERY, &[(2, &[0, 100, 255])]).unwrap();
        wire.truncate(wire.len() - 2);
        wire[7] = 4;
        wire.extend(xmodem(&wire).to_be_bytes());
        assert!(parse(&wire).is_err());
        let full = [42; 255];
        let mut fields = vec![(3, full.as_slice()); 15];
        fields.push((4, &full[..233]));
        let wire = frame(BATTERY, &fields).unwrap();
        assert_eq!(wire.len(), 4098);
        assert_eq!(parse(&wire).unwrap().fields.len(), 16);
        fields.push((5, &[]));
        assert!(frame(BATTERY, &fields).is_err());
    }

    #[test]
    fn published_5i() {
        let wire = hex!("5a0009000108010002000300fbb9");
        assert_eq!(
            frame(BATTERY, &[(1, &[]), (2, &[]), (3, &[])]).unwrap(),
            wire
        );
        let mut raw = hex!("5a0014000108010140020310203003030001000402140a1461");
        let b = parse(&raw).unwrap().battery().unwrap();
        assert_eq!((b.left, b.right, b.case), (Some(16), Some(32), Some(48)));
        for i in 0..raw.len() {
            assert!(parse(&raw[..i]).is_err());
        }
        raw[9] ^= 1;
        assert!(parse(&raw).is_err());
        assert!(frame(SET, &[(1, &[0; 256])]).is_err())
    }
}
