//! Samsung SPP (Buds+ and later). Header size counts ID, payload and CRC.
use crate::{DeviceDriver, Result, Transport, check, drivers::Replies, invalid, percent, xmodem};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel, NoiseControlMode as Mode, Report,
};
use std::io::ErrorKind;

pub const STANDARD: u128 = 0x00001101_0000_1000_8000_00805f9b34fb;
pub const NEW: u128 = 0x2e73a4ad_332d_41fc_90e2_16bef06523f2;
pub const MANAGER: u8 = 0x88;
pub const STATUS: u8 = 0x61;
pub const MODE: u8 = 0x77;
pub const SET: u8 = 0x78;

pub fn frame(id: u8, data: &[u8], request: bool) -> Result<Vec<u8>> {
    check(data.len() <= 1020)?;
    let header = (data.len() as u16 + 3) | if request { 0x1000 } else { 0 };
    let mut wire = vec![0xfd];
    wire.extend(header.to_le_bytes());
    wire.push(id);
    wire.extend(data);
    wire.extend(xmodem(&wire[3..]).to_le_bytes());
    wire.push(0xdd);
    Ok(wire)
}

pub fn parse(wire: &[u8]) -> Result<(u8, &[u8])> {
    let [0xfd, lo, hi, id, data @ .., a, b, 0xdd] = wire else {
        return Err(invalid());
    };
    let header = u16::from_le_bytes([*lo, *hi]);
    check(header & 0x2000 == 0 && usize::from(header & 0x3ff) == data.len() + 3)?;
    check(xmodem(&wire[3..wire.len() - 3]) == u16::from_le_bytes([*a, *b]))?;
    Ok((*id, data))
}

pub fn decode(n: u8) -> Result<Mode> {
    match n {
        0 => Ok(Mode::Off),
        1 => Ok(Mode::On),
        2 => Ok(Mode::Transparency),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}

pub struct Galaxy(pub DeviceModel);
impl DeviceDriver for Galaxy {
    fn capabilities(&self) -> DeviceCapabilities {
        use DeviceModel::*;
        DeviceCapabilities {
            battery: true,
            anc: !matches!(
                self.0,
                GalaxyBuds | GalaxyOn | GalaxyLive | Galaxy3 | Galaxy4
            ),
            ..Default::default()
        }
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities().supports(op) {
            return Err(ErrorKind::Unsupported.into());
        }
        if let Command::Anc(mode) = op {
            link.write(&frame(SET, &[crate::drivers::huawei_mode(mode)], true)?)?;
        } else {
            link.write(&frame(MANAGER, &[1, 1, 34], true)?)?;
        }
        let replies = Replies::new(link);
        loop {
            let packet = replies.read(link)?;
            let (cmd, p) = parse(&packet)?;
            if packet[2] & 0x10 != 0 {
                continue; // Request direction; never use a peer request as readback.
            }
            match (op, cmd) {
                (Command::Battery, STATUS) => {
                    check(p.len() >= 8)?;
                    let (left, right, case) = (percent(p[2]), percent(p[3]), percent(p[7]));
                    let device = left.into_iter().chain(right).min();
                    check(device.or(case).is_some())?;
                    return Ok(Report::Battery(BatteryInfo {
                        device,
                        left,
                        right,
                        case,
                        ..Default::default()
                    }));
                }
                (Command::Anc(_) | Command::ReadAnc, STATUS | MODE) => {
                    let i = if cmd == STATUS { 12 } else { 0 };
                    return Ok(Report::Anc(decode(*p.get(i).ok_or_else(invalid)?)?));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_literal::hex;
    #[test]
    fn buds2_capture() {
        assert_eq!(
            frame(MANAGER, &[1, 1, 34], true).unwrap(),
            hex!("fd061088010122da58dd")
        );
        assert_eq!(frame(SET, &[2], true).unwrap(), hex!("fd04107802b2a1dd"));
        let mut status = hex!(
            "fd2a00610b031212010111000000bf22010040014001030003660002001000000000110200010000400000993ddd"
        );
        let (id, p) = parse(&status).unwrap();
        assert_eq!(
            (id, p[2], p[3], decode(p[12]).unwrap()),
            (STATUS, 18, 18, Mode::On)
        );
        status[7] ^= 1;
        assert!(parse(&status).is_err());
    }
}
