//! BMAP: QuietComfort 35 has a noise strength setting; 45/SC switch mode slots.
use crate::{DeviceDriver, Result, Transport, check, drivers::REPLY_WINDOW, invalid, percent};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel, NoiseControlMode as Mode, Report,
};
use std::io::ErrorKind;

pub struct Bmap {
    legacy: bool,
    strength: u8,
    mask: u8,
}
fn status(t: &mut dyn Transport, request: &[u8]) -> Result<Vec<u8>> {
    t.write(request)?;
    for _ in 0..REPLY_WINDOW {
        let raw = t.read()?;
        let [block, func, flags, n, p @ ..] = raw.as_slice() else {
            return Err(invalid());
        };
        check(usize::from(*n) == p.len())?;
        if [*block, *func] != request[..2] {
            continue;
        }
        match flags & 15 {
            3 => return Ok(p.to_vec()),
            4 => return Err(ErrorKind::ConnectionRefused.into()),
            _ => continue,
        }
    }
    Err(ErrorKind::TimedOut.into())
}
impl Bmap {
    pub fn open(model: DeviceModel, t: &mut dyn Transport) -> Result<Self> {
        let version = status(t, &[0, 1, 1, 0])?;
        check(!version.is_empty() && version.iter().all(|b| b.is_ascii_digit() || *b == b'.'))?;
        Ok(Self {
            legacy: model == DeviceModel::BoseQc35,
            strength: 1,
            mask: 0,
        })
    }
    fn noise(&mut self, t: &mut dyn Transport, op: Command) -> Result<Mode> {
        if self.legacy {
            let p = if let Command::Anc(wanted) = op {
                let value = if wanted == Mode::Off {
                    0
                } else {
                    self.strength
                };
                if self.mask & (1 << value) == 0 {
                    return Err(ErrorKind::Unsupported.into());
                }
                status(t, &[1, 6, 2, 1, value])?
            } else {
                status(t, &[1, 6, 1, 0])?
            };
            let [value, mask] = p[..] else {
                return Err(invalid());
            };
            self.mask = mask;
            return match value {
                0 => {
                    if self.mask & (1 << self.strength) == 0 {
                        self.strength = 3;
                    }
                    Ok(Mode::Off)
                }
                1 | 3 => {
                    self.strength = value;
                    Ok(Mode::On)
                }
                _ => Err(ErrorKind::Unsupported.into()),
            };
        }
        if let Command::Anc(wanted) = op {
            t.write(&[31, 3, 5, 2, u8::from(wanted == Mode::Transparency), 0])?;
        }
        // A PROCESSING reply is not confirmation. Only a STATUS names the current slot.
        match status(t, &[31, 3, 1, 0])?[..] {
            [0] => Ok(Mode::On),
            [1] => Ok(Mode::Transparency),
            [_] => Err(ErrorKind::Unsupported.into()), // User-defined modes on QuietComfort SC.
            _ => Err(invalid()),
        }
    }
}
impl DeviceDriver for Bmap {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: true,
            noise_modes: Some(if self.legacy {
                &[Mode::On, Mode::Off]
            } else {
                &[Mode::On, Mode::Transparency]
            }),
            ..Default::default()
        }
    }
    fn execute(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities().supports(op) {
            return Err(ErrorKind::Unsupported.into());
        }
        if op == Command::Battery {
            let data = status(t, &[2, 2, 1, 0])?;
            let level = data
                .first()
                .copied()
                .and_then(percent)
                .ok_or_else(invalid)?;
            return Ok(Report::Battery(BatteryInfo {
                device: Some(level),
                ..Default::default()
            }));
        }
        self.noise(t, op).map(Report::Anc)
    }
}
