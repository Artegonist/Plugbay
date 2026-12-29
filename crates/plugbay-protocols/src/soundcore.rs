//! Soundcore: the sound-mode block is model-specific. Change only byte 0,
//! retaining the user's wind suppression, ANC and transparency levels.
use crate::{DeviceDriver, Result, Transport, check, invalid, percent};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel, NoiseControlMode as Mode, Report,
};
use std::io::ErrorKind;

pub struct Profile {
    pub service: u128,
    pub width: usize,
    step: u8,
    offset: u8,
    pub buds: bool,
    state_only: bool,
}
pub fn profile(model: DeviceModel) -> Result<Profile> {
    use DeviceModel::*;
    let (suffix, width, step, offset) = match model {
        SoundcoreQ30 => (0xb302a, 4, 20, 0),
        SoundcoreSpace => (0xb3062, 6, 10, 1),
        SoundcoreSpace2 => (0xd1402, 6, 10, 1),
        SoundcoreLiberty => (0xb3954, 5, 1, 0),
        SoundcoreLiberty5 => (0xb3957, 7, 10, 1),
        _ => return Err(ErrorKind::Unsupported.into()),
    };
    Ok(Profile {
        service: 0x0cf12d31_fac3_4553_bd80_d6832e700000 | suffix,
        width,
        step,
        offset,
        buds: !model.single_cell(),
        state_only: model == DeviceModel::SoundcoreSpace2,
    })
}
pub const STATE: u16 = 0x0101;
pub const MODE: u16 = 0x0601;
pub const SET: u16 = 0x0681;
fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}
pub fn frame(cmd: u16, data: &[u8], request: bool) -> Result<Vec<u8>> {
    check(data.len() <= 4096)?;
    let mut p = if request {
        vec![8, 0xee, 0, 0, 0]
    } else {
        vec![9, 0xff, 0, 0, 1]
    };
    p.extend(cmd.to_be_bytes());
    p.extend((data.len() as u16 + 10).to_le_bytes());
    p.extend(data);
    p.push(sum(&p));
    Ok(p)
}
pub fn parse(p: &[u8]) -> Result<(u16, &[u8])> {
    check(
        (10..=4106).contains(&p.len()) && matches!(p[..5], [8, 0xee, 0, 0, 0] | [9, 0xff, 0, 0, 1]),
    )?;
    check(
        p.len() == usize::from(u16::from_le_bytes([p[7], p[8]]))
            && sum(&p[..p.len() - 1]) == p[p.len() - 1],
    )?;
    Ok((u16::from_be_bytes([p[5], p[6]]), &p[9..p.len() - 1]))
}
pub fn mode(n: u8) -> Result<Mode> {
    match n {
        0 => Ok(Mode::On),
        1 => Ok(Mode::Transparency),
        2 => Ok(Mode::Off),
        _ => Err(invalid()),
    }
}
pub fn encode(m: Mode) -> u8 {
    match m {
        Mode::On => 0,
        Mode::Transparency => 1,
        Mode::Off => 2,
    }
}
fn query(t: &mut dyn Transport, cmd: u16) -> Result<Vec<u8>> {
    t.write(&frame(cmd, &[], true)?)?;
    for _ in 0..12 {
        let p = t.read()?;
        let (id, b) = parse(&p)?;
        if id == cmd && !b.is_empty() {
            return Ok(b.to_vec());
        }
    }
    Err(ErrorKind::TimedOut.into())
}
impl Profile {
    pub fn encode_level(&self, percent: u8) -> u8 {
        percent.div_ceil(self.step).saturating_sub(self.offset)
    }
    fn battery(&self, b: &[u8]) -> Result<BatteryInfo> {
        let level = |v: u8| {
            v.checked_add(self.offset)?
                .checked_mul(self.step)
                .and_then(percent)
        };
        if self.buds {
            // TWS flags, two levels, two charging flags, firmware x2, serial, case firmware.
            check(b.len() >= 38)?;
            let (left, right, case) = (
                level(b[2]),
                level(b[3]),
                b[37]
                    .checked_add(1)
                    .and_then(|n| n.checked_mul(10))
                    .and_then(percent),
            );
            let device = left.into_iter().chain(right).min();
            check(device.or(case).is_some())?;
            Ok(BatteryInfo {
                left,
                right,
                case,
                device,
            })
        } else {
            check(b.len() >= 2)?;
            Ok(BatteryInfo {
                device: Some(level(b[0]).ok_or_else(invalid)?),
                ..Default::default()
            })
        }
    }
    fn block(&self, t: &mut dyn Transport) -> Result<Vec<u8>> {
        let b = if self.state_only {
            let raw = query(t, STATE)?;
            check(raw.len() == 103)?;
            raw[71..77].to_vec()
        } else {
            query(t, MODE)?
        };
        check(b.len() == self.width)?;
        mode(b[0])?;
        Ok(b)
    }
}
impl DeviceDriver for Profile {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: true,
            ..Default::default()
        }
    }
    fn execute(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        match op {
            Command::Battery => Ok(Report::Battery(self.battery(&query(t, STATE)?)?)),
            Command::Anc(_) | Command::ReadAnc => {
                let mut b = self.block(t)?;
                if let Command::Anc(m) = op {
                    b[0] = encode(m);
                    t.write(&frame(SET, &b, true)?)?;
                    b = self.block(t)?;
                }
                Ok(Report::Anc(mode(b[0])?))
            }
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use hex_literal::hex;
    #[test]
    fn captures_are_model_specific() {
        assert_eq!(
            frame(MODE, &[], true).unwrap(),
            hex!("08ee00000006010a0007")
        );
        assert_eq!(
            frame(SET, &[1, 1, 0, 0], true).unwrap(),
            hex!("08ee00000006810e00010100008d")
        );
        let state = hex!("09ff000001060111000150000000000072");
        assert_eq!(parse(&state).unwrap(), (MODE, &[1, 80, 0, 0, 0, 0, 0][..]));
        assert_eq!(
            profile(DeviceModel::SoundcoreQ30)
                .unwrap()
                .battery(&[4, 0])
                .unwrap()
                .device,
            Some(80)
        );
        assert_eq!(
            profile(DeviceModel::SoundcoreSpace)
                .unwrap()
                .battery(&[4, 0])
                .unwrap()
                .device,
            Some(50)
        );
    }
    #[test]
    fn liberty_battery_scales_match_captured_state() {
        for (model, left, right, case, expected) in [
            (
                DeviceModel::SoundcoreLiberty,
                99,
                100,
                9,
                (Some(99), Some(100), Some(100)),
            ),
            (
                DeviceModel::SoundcoreLiberty5,
                8,
                8,
                2,
                (Some(90), Some(90), Some(30)),
            ),
            (
                DeviceModel::SoundcoreLiberty5,
                0,
                255,
                255,
                (Some(10), None, None),
            ),
        ] {
            let mut body = [0; 38];
            body[2] = left;
            body[3] = right;
            body[37] = case;
            let b = profile(model).unwrap().battery(&body).unwrap();
            assert_eq!((b.left, b.right, b.case), expected);
        }
    }
}
