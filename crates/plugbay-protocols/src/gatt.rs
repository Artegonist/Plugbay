//! JBL excelpoint and TOZO B610 use separate, message-oriented GATT services.
use crate::{DeviceDriver, Result, Transport, check, drivers::REPLY_WINDOW, invalid, percent};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel, NoiseControlMode as Mode, Protocol,
    Report,
};
use std::{io::ErrorKind, time::Duration};

pub struct Service {
    pub uuid: u128,
    pub tx: u128,
    pub rx: u128,
}
pub fn service(model: DeviceModel) -> Result<Service> {
    match model.protocol() {
        Protocol::Jbl => {
            let uuid = 0x65786365_6c70_6f69_6e74_2e636f6d0000;
            Ok(Service {
                uuid,
                tx: uuid + 2,
                rx: uuid + 1,
            })
        }
        Protocol::Tozo => Ok(Service {
            uuid: 0x0000b610_0000_1000_8000_00805f9b34fb,
            tx: 0x0000b611_0000_1000_8000_00805f9b34fb,
            rx: 0x0000b612_0000_1000_8000_00805f9b34fb,
        }),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}
fn battery(l: u8, r: u8, c: Option<u8>) -> Result<Report> {
    let (left, right, case) = (percent(l), percent(r), c.and_then(percent));
    let device = left.into_iter().chain(right).min();
    check(device.or(case).is_some())?;
    Ok(Report::Battery(BatteryInfo {
        left,
        right,
        case,
        device,
    }))
}
fn jbl(t: &mut dyn Transport, tx: &[u8], op: u8) -> Result<Vec<u8>> {
    t.write(tx)?;
    for _ in 0..REPLY_WINDOW {
        let raw = t.read()?;
        // The name notification can be truncated by the ATT MTU.
        if raw.get(..2) != Some(&tx[..2]) {
            continue;
        }
        let [0xaa, _, n, code, p @ ..] = raw.as_slice() else {
            return Err(invalid());
        };
        check(usize::from(*n) == p.len() + 1)?;
        if *code == op {
            return Ok(p.to_vec());
        }
    }
    Err(ErrorKind::TimedOut.into())
}
fn tozo(t: &mut dyn Transport, tx: &[u8]) -> Result<Vec<u8>> {
    t.write(tx)?;
    for _ in 0..REPLY_WINDOW {
        let raw = t.read()?;
        let [_, _, n, p @ .., checksum] = raw.as_slice() else {
            return Err(invalid());
        };
        check(
            usize::from(*n) == p.len() && p.iter().copied().fold(0, u8::wrapping_add) == *checksum,
        )?;
        if raw[..2] == tx[..2] {
            return Ok(p.to_vec());
        }
    }
    Err(ErrorKind::TimedOut.into())
}
pub struct Headphones(Protocol);
impl Headphones {
    pub fn open(model: DeviceModel, t: &mut dyn Transport) -> Result<Self> {
        service(model)?;
        if model.protocol() == Protocol::Jbl {
            check(jbl(t, &[0xaa, 0x9b, 2, 1, 1], 2)? == [1, 0])?;
        }
        Ok(Self(model.protocol()))
    }
}
impl DeviceDriver for Headphones {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: true,
            ..Default::default()
        }
    }
    fn execute(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        match (self.0, op) {
            (Protocol::Jbl, Command::Battery) => {
                let p = jbl(t, &[0xaa, 0x25, 1, 0], 1)?;
                check(p.len() == 12)?;
                battery(p[2], p[3], Some(p[5]))
            }
            (Protocol::Jbl, Command::ReadAnc | Command::Anc(_)) => {
                let p = if let Command::Anc(m) = op {
                    jbl(
                        t,
                        &[
                            0xaa,
                            0x91,
                            7,
                            0x10,
                            1,
                            u8::from(m == Mode::On),
                            2,
                            u8::from(m == Mode::Transparency),
                            3,
                            0,
                        ],
                        0x12,
                    )?
                } else {
                    jbl(t, &[0xaa, 0x91, 1, 0x11], 0x12)?
                };
                Ok(Report::Anc(match p[..] {
                    [1, 0, 2, 0, 3, 0] => Mode::Off,
                    [1, 1, 2, 0, 3, 0] => Mode::On,
                    [1, 0, 2, 1, 3, 0] => Mode::Transparency,
                    _ => return Err(ErrorKind::Unsupported.into()),
                }))
            }
            (Protocol::Tozo, Command::Battery) => {
                let [l, r] = tozo(t, &[0, 2, 0, 0])?[..] else {
                    return Err(invalid());
                };
                // The case has a distinct GATT identity; never borrow a nearby case's level.
                battery(l, r, None)
            }
            (Protocol::Tozo, Command::ReadAnc | Command::Anc(_)) => {
                if let Command::Anc(m) = op {
                    let cmd = if m == Mode::Transparency { 5 } else { 4 };
                    let enabled = u8::from(m != Mode::Off);
                    check(tozo(t, &[16, cmd, 1, enabled, enabled])? == [0])?;
                    // Queries during the switch return an intermediate mode.
                    t.settle(Duration::from_millis(1500));
                }
                Ok(Report::Anc(match tozo(t, &[0, 0x30, 0, 0])?[..] {
                    [0] => Mode::Off,
                    [1] => Mode::On,
                    [2] => Mode::Transparency,
                    _ => return Err(ErrorKind::Unsupported.into()),
                }))
            }
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
}
