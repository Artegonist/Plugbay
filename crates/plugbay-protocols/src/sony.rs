//! Sony MDR v1 and v2 (table 1). Wire references and limitations:
//! docs/backend.md. Never send v2 requests over a v1 or generic serial service.
use crate::{DeviceDriver, Result, Transport, check, drivers::Replies, invalid, percent};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, Equalizer, NoiseControlMode as Mode, Report,
};
use std::io::ErrorKind;

pub const SERVICE_V1: u128 = 0x96cc203e_5068_46ad_b32d_e316f5e069ba;
pub const SERVICE: u128 = 0x956c7b26_d49a_4ba8_b03f_b17d393cb6e2;
pub const ACK: u8 = 1;
pub const DATA: u8 = 12;
fn sum(data: &[u8]) -> u8 {
    data.iter().copied().fold(0, u8::wrapping_add)
}

pub fn frame(kind: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![kind, seq];
    body.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    body.extend_from_slice(payload);
    body.push(sum(&body));
    let mut wire = vec![0x3e];
    for b in body {
        if (0x3c..=0x3e).contains(&b) {
            wire.extend([0x3d, b - 16])
        } else {
            wire.push(b)
        }
    }
    wire.push(0x3c);
    wire
}

pub fn parse(wire: &[u8]) -> Result<(u8, u8, Vec<u8>)> {
    let [0x3e, bytes @ .., 0x3c] = wire else {
        return Err(invalid());
    };
    check(bytes.len() <= 8206)?;
    let mut body = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter().copied();
    while let Some(b) = iter.next() {
        body.push(match b {
            0x3c | 0x3e => return Err(invalid()),
            0x3d => {
                iter.next()
                    .filter(|c| (0x2c..=0x2e).contains(c))
                    .ok_or_else(invalid)?
                    + 16
            }
            _ => b,
        });
    }
    let crc = body.pop().ok_or_else(invalid)?;
    let [kind, seq, a, b, c, d, ..] = body[..] else {
        return Err(invalid());
    };
    let declared = u32::from_be_bytes([a, b, c, d]) as usize;
    check(seq <= 1 && declared == body.len() - 6 && declared <= 4096 && crc == sum(&body))?;
    check(matches!((kind, declared), (ACK, 0) | (DATA, 1..)))?;
    body.drain(..6);
    Ok((kind, seq, body))
}

#[derive(Default)]
pub struct Xm5 {
    seq: u8,
    legacy: bool,
    battery: u8,
    capabilities: DeviceCapabilities,
}
impl Xm5 {
    pub fn open_v1(t: &mut dyn Transport) -> Result<Self> {
        let mut driver = Self {
            legacy: true,
            ..Self::default()
        };
        let info = driver.send(t, &[0, 0], Some(1))?;
        check(info.len() == 4)?;
        driver.capabilities = DeviceCapabilities {
            battery: true,
            anc: true,
            ..Default::default()
        };
        Ok(driver)
    }
    pub fn open(t: &mut dyn Transport) -> Result<Self> {
        Self::open_for(t, plugbay_core::DeviceModel::SonyXm5)
    }
    pub fn open_for(t: &mut dyn Transport, model: plugbay_core::DeviceModel) -> Result<Self> {
        let mut driver = Self::default();
        let info = driver.send(t, &[0, 0], Some(1))?;
        check(info.len() >= 8)?;
        let funcs = driver.send(t, &[6, 0], Some(7))?;
        check(funcs.len() >= 3 && funcs.len() == 3 + 2 * usize::from(funcs[2]))?;
        let has = |feature| {
            funcs[3..]
                .as_chunks::<2>()
                .0
                .iter()
                .any(|pair| pair[0] == feature)
        };
        if !has(0x20) && !has(0x28) {
            return Err(ErrorKind::Unsupported.into());
        }
        driver.battery = if has(0x20) { 0 } else { 8 };
        driver.capabilities = DeviceCapabilities {
            battery: true,
            // CH520 replies to NCASM even though there is no physical noise control.
            anc: model != plugbay_core::DeviceModel::SonyCh520 && has(0x6b),
            equalizer: !model.presets().is_empty() && (has(0x50) || has(0x52) || has(0x57)),
            ..Default::default()
        };
        Ok(driver)
    }
    // ACKs alternate independently in each direction. An unsolicited update is
    // acknowledged, but it never serves as the readback for a setting change.
    fn send(
        &mut self,
        t: &mut dyn Transport,
        request: &[u8],
        expected: Option<u8>,
    ) -> Result<Vec<u8>> {
        let next = self.seq ^ 1;
        t.write(&frame(DATA, self.seq, request))?;
        let mut result = expected.is_none().then(Vec::new);
        let replies = Replies::new(t);
        loop {
            let (kind, seq, p) = parse(&replies.read(t)?)?;
            if kind == ACK {
                if seq == next {
                    self.seq = seq;
                }
            } else {
                t.write(&frame(ACK, seq ^ 1, &[]))?;
                if p.first().copied() == expected && p.get(1) == request.get(1) {
                    result = Some(p)
                }
            }
            if self.seq == next
                && let Some(payload) = result.take()
            {
                return Ok(payload);
            }
        }
    }
}
impl DeviceDriver for Xm5 {
    fn capabilities(&self) -> DeviceCapabilities {
        self.capabilities
    }
    fn execute(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities.supports(op) {
            return Err(ErrorKind::Unsupported.into());
        }
        match op {
            Command::Battery => {
                let response = self.send(t, &[0x22, self.battery], Some(0x23))?;
                let [_, _, level, _, ..] = response[..] else {
                    return Err(invalid());
                };
                Ok(Report::Battery(BatteryInfo {
                    device: Some(percent(level).ok_or_else(invalid)?),
                    ..Default::default()
                }))
            }
            Command::ReadAnc | Command::Anc(_) if self.legacy => {
                if let Command::Anc(mode) = op {
                    let (effect, nc, level) = match mode {
                        Mode::Off => (0, 0, 0),
                        Mode::On => (0x11, 2, 0),
                        Mode::Transparency => (0x11, 0, 20),
                    };
                    self.send(t, &[0x68, 2, effect, 1, nc, 1, 0, level], None)?;
                }
                let reply = self.send(t, &[0x66, 2], Some(0x67))?;
                Ok(Report::Anc(match reply[..] {
                    [_, _, 0, _, _, _, _, _] => Mode::Off,
                    [_, _, 1, _, 1 | 2, _, _, _] => Mode::On,
                    [_, _, 1, _, 0, _, _, _] => Mode::Transparency,
                    _ => return Err(invalid()),
                }))
            }
            Command::ReadAnc | Command::Anc(_) => {
                if let Command::Anc(mode) = op {
                    let enabled = u8::from(mode != Mode::Off);
                    let ambient = u8::from(mode == Mode::Transparency);
                    self.send(t, &[0x68, 0x17, 1, enabled, ambient, 0, 20], None)?;
                }
                let reply = self.send(t, &[0x66, 0x17], Some(0x67))?;
                let mode = match reply[..] {
                    [_, _, _, 0, _, _, _, ..] => Mode::Off,
                    [_, _, _, 1, 0, _, _, ..] => Mode::On,
                    [_, _, _, 1, 1, _, _, ..] => Mode::Transparency,
                    _ => return Err(invalid()),
                };
                Ok(Report::Anc(mode))
            }
            Command::ReadEq | Command::Eq(_) => {
                if let Command::Eq(preset) = op {
                    let code = match preset {
                        Equalizer::Default => 0,
                        Equalizer::Bass => 0x16,
                        Equalizer::Treble => 0x15,
                        _ => return Err(ErrorKind::Unsupported.into()),
                    };
                    self.send(t, &[0x58, 0, code, 0], None)?;
                }
                let reply = self.send(t, &[0x56, 0], Some(0x57))?;
                let [_, _, code, count, ref bands @ ..] = reply[..] else {
                    return Err(invalid());
                };
                check(bands.len() == usize::from(count))?;
                Ok(Report::Eq(match code {
                    0 => Equalizer::Default,
                    0x16 => Equalizer::Bass,
                    0x15 => Equalizer::Treble,
                    _ => return Err(ErrorKind::Unsupported.into()),
                }))
            }
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_vectors_and_bad_frames() {
        let get = [0x3e, 12, 0, 0, 0, 0, 2, 0x22, 0, 0x30, 0x3c];
        assert_eq!(frame(DATA, 0, &[0x22, 0]), get);
        assert_eq!(
            parse(&[0x3e, 12, 1, 0, 0, 0, 4, 0x23, 0, 0x3d, 0x2d, 0, 0x71, 0x3c]).unwrap(),
            (DATA, 1, vec![0x23, 0, 61, 0])
        );
        for i in 0..get.len() {
            let mut corrupt = get;
            corrupt[i] ^= 1;
            assert!(parse(&corrupt).is_err());
        }
        assert!(parse(&[0x3e, 0x3d, 0x3c]).is_err());
    }
}
