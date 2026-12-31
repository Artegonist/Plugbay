//! Three unrelated RFCOMM protocols. Only the battery and mode reports are shared.
use crate::{DeviceDriver, Result, Transport, check, drivers::Replies, invalid, percent};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel, NoiseControlMode as Mode, NoiseTuning,
    Protocol, Report,
};
use std::{io::ErrorKind, time::Duration};

fn levels(values: [u8; 3], mask: u8) -> Result<Report> {
    let [left, right, case] = values.map(|v| percent(v & mask));
    let status = |i: usize, level: Option<u8>| plugbay_core::ComponentStatus {
        active: Some(level.is_some()),
        charging: (mask == 127)
            .then(|| values[i] & 128 != 0)
            .filter(|_| level.is_some()),
        stale: false,
    };
    let device = left.into_iter().chain(right).min();
    check(device.or(case).is_some())?;
    Ok(Report::Battery(BatteryInfo {
        left,
        right,
        case,
        device,
        status: plugbay_core::BatteryStatus {
            left: status(0, left),
            right: status(1, right),
            case: status(2, case),
            ..Default::default()
        },
    }))
}
fn mode(value: u8) -> Result<Mode> {
    match value {
        0 => Ok(Mode::Off),
        1 => Ok(Mode::On),
        2 => Ok(Mode::Transparency),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}
fn encode(m: Mode) -> u8 {
    match m {
        Mode::Off => 0,
        Mode::On => 1,
        Mode::Transparency => 2,
    }
}

pub fn hey_melody(cmd: u16, seq: u8, data: &[u8]) -> Result<Vec<u8>> {
    // Only the short (single-byte varint) form is used by the Air3 Pro.
    check(data.len() <= 120)?;
    let [lo, hi] = cmd.to_le_bytes();
    let mut b = vec![
        0xaa,
        7 + data.len() as u8,
        0,
        0,
        lo,
        hi,
        seq,
        data.len() as u8,
        0,
    ];
    b.extend(data);
    Ok(b)
}
pub fn rcsp(flags: u8, cmd: u8, data: &[u8]) -> Result<Vec<u8>> {
    check(data.len() <= 4096)?;
    let mut b = vec![0xfe, 0xdc, 0xba, flags, cmd];
    b.extend((data.len() as u16).to_be_bytes());
    b.extend(data);
    b.push(0xef);
    Ok(b)
}
pub fn earfun(cmd: u16, data: &[u8], response: bool) -> Result<Vec<u8>> {
    check(data.len() <= 255)?;
    let mut b = vec![
        0xff,
        if response { 3 } else { 4 },
        0,
        data.len() as u8,
        0,
        10,
    ];
    b.extend(cmd.to_be_bytes());
    b.extend(data);
    Ok(b)
}

pub struct Earbuds {
    protocol: Protocol,
    tuning: bool,
    seq: u8,
    // Redmi stores one strength per mode. Preserve each one as it is observed.
    strengths: [u8; 3],
}
impl Earbuds {
    pub fn new(model: DeviceModel) -> Result<Self> {
        let protocol = model.protocol();
        if !matches!(
            protocol,
            Protocol::HeyMelody | Protocol::Rcsp | Protocol::EarFun
        ) {
            return Err(ErrorKind::Unsupported.into());
        }
        Ok(Self {
            protocol,
            tuning: model == DeviceModel::RedmiBuds8Pro,
            seq: 0,
            strengths: [0; 3],
        })
    }
    fn exchange(&mut self, link: &mut dyn Transport, cmd: u16, payload: &[u8]) -> Result<Vec<u8>> {
        self.seq = if self.seq >= 254 { 1 } else { self.seq + 1 };
        let request = match self.protocol {
            Protocol::HeyMelody => hey_melody(cmd, self.seq, payload)?,
            Protocol::Rcsp => rcsp(0xc0, cmd as u8, &[&[self.seq][..], payload].concat())?,
            Protocol::EarFun => earfun(cmd, payload, false)?,
            _ => return Err(ErrorKind::Unsupported.into()),
        };
        link.write(&request)?;
        let replies = Replies::new(link);
        loop {
            let raw = replies.read(link)?;
            let (status, body) = match (self.protocol, raw.as_slice()) {
                (Protocol::HeyMelody, [0xaa, len, 0, 0, lo, hi, seq, n, 0, bytes @ ..]) => {
                    check(
                        *len < 128
                            && usize::from(*len) == 7 + bytes.len()
                            && usize::from(*n) == bytes.len(),
                    )?;
                    if *seq != self.seq || u16::from_le_bytes([*lo, *hi]) != cmd | 0x8000 {
                        continue;
                    }
                    bytes.split_first().ok_or_else(invalid)?
                }
                (Protocol::Rcsp, [0xfe, 0xdc, 0xba, flags, id, hi, lo, data @ .., 0xef]) => {
                    check(usize::from(u16::from_be_bytes([*hi, *lo])) == data.len())?;
                    // MIWEAR repeats unsolicited requests until they are acknowledged.
                    // A notification can precede either the SET ack or the GET reply.
                    if self.tuning && flags & 0xc0 == 0xc0 {
                        let seq = *data.first().ok_or_else(invalid)?;
                        link.write(&rcsp(0, *id, &[0, seq])?)?;
                    }
                    if flags & 0x80 != 0 || *id != cmd as u8 {
                        continue;
                    }
                    let [status, seq, bytes @ ..] = data else {
                        return Err(invalid());
                    };
                    if *seq != self.seq {
                        continue;
                    }
                    (status, bytes)
                }
                (Protocol::EarFun, [0xff, 3, 0, n, 0, 10, hi, lo, data @ ..]) => {
                    check(usize::from(*n) == data.len())?;
                    if u16::from_be_bytes([*hi, *lo]) != cmd | 0x8000 {
                        continue;
                    }
                    data.split_first().ok_or_else(invalid)?
                }
                _ => return Err(invalid()),
            };
            if *status != 0 {
                return Err(ErrorKind::ConnectionRefused.into());
            }
            return Ok(body.to_vec());
        }
    }
    fn battery(&mut self, t: &mut dyn Transport) -> Result<Report> {
        match self.protocol {
            Protocol::HeyMelody => {
                let p = self.exchange(t, 0x0106, &[])?;
                let (&count, pairs) = p.split_first().ok_or_else(invalid)?;
                check(pairs.len() == 2 * usize::from(count))?;
                let mut values = [255; 3];
                for &[id, level] in pairs.as_chunks::<2>().0 {
                    if (1..=3).contains(&id) {
                        values[usize::from(id - 1)] = level;
                    }
                }
                levels(values, 127)
            }
            Protocol::Rcsp => {
                let raw = self.exchange(t, 2, &[255; 4])?;
                let mut remaining = raw.as_slice();
                let mut values = None;
                while let Some((&n, rest)) = remaining.split_first() {
                    let (item, tail) = rest.split_at_checked(usize::from(n)).ok_or_else(invalid)?;
                    check(!item.is_empty())?;
                    if let [7, l, r, c] = item {
                        values = Some([*l, *r, *c]);
                    }
                    remaining = tail;
                }
                levels(values.ok_or_else(invalid)?, 127)
            }
            Protocol::EarFun => {
                let mut values = [255; 3];
                for (v, cmd) in values.iter_mut().zip([0x0306, 0x0307, 0x0317]) {
                    let p = self.exchange(t, cmd, &[])?;
                    check(p.len() == 1)?;
                    *v = p[0];
                }
                levels(values, 255)
            }
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
    fn adaptive(&mut self, t: &mut dyn Transport) -> Result<bool> {
        match self.exchange(t, 0xf3, &[0, 0x25])?[..] {
            [3, 0, 0x25, enabled @ 0..=1] => Ok(enabled == 1),
            _ => Err(invalid()),
        }
    }
    fn redmi(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        // Config 000B is shared with Buds 5; config 0025 and the meaning of
        // individual levels are specific to Buds 8 Pro. Never write on connect.
        let set = match op {
            Command::Anc(m) => Some((m, self.strengths[encode(m) as usize])),
            Command::Tune(NoiseTuning::Transparency(preset)) => Some((Mode::Transparency, preset)),
            Command::Tune(setting) => {
                let auto = setting == NoiseTuning::Adaptive;
                if self.adaptive(t)? != auto {
                    self.exchange(t, 0xf2, &[3, 0, 0x25, u8::from(auto)])?;
                    if self.adaptive(t)? != auto {
                        return Err(ErrorKind::ConnectionRefused.into());
                    }
                }
                if let NoiseTuning::Anc(level) = setting {
                    Some((Mode::On, level - 1))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((m, level)) = set {
            self.exchange(t, 0xf2, &[4, 0, 11, encode(m), level])?;
        }
        let [4, 0, 11, value, level] = self.exchange(t, 0xf3, &[0, 11])?[..] else {
            return Err(invalid());
        };
        let current = mode(value)?;
        let report = match (self.tuning, current, level) {
            (true, Mode::On, 0..=19) => match self.adaptive(t) {
                Ok(true) => Report::Tuned(NoiseTuning::Adaptive),
                Ok(false) => Report::Tuned(NoiseTuning::Anc(level + 1)),
                // Firmware without 0025 may still support the three basic modes.
                Err(e)
                    if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::TimedOut) =>
                {
                    Report::Anc(current)
                }
                Err(e) => return Err(e),
            },
            (true, Mode::Transparency, 0..=2) => Report::Tuned(NoiseTuning::Transparency(level)),
            (true, Mode::On | Mode::Transparency, _) => return Ok(Report::Anc(current)),
            _ => Report::Anc(current),
        };
        self.strengths[usize::from(value)] = level;
        Ok(report)
    }
    fn noise(&mut self, t: &mut dyn Transport, op: Command) -> Result<Mode> {
        match self.protocol {
            Protocol::HeyMelody => {
                if let Command::Anc(m) = op {
                    self.exchange(t, 0x0404, &[1, 1, 1 << encode(m)])?;
                }
                match self.exchange(t, 0x010c, &[1, 1])?[..] {
                    [1, 1, 8, 0] => Ok(Mode::Off),
                    [1, 1, 16, 0] => Ok(Mode::On),
                    [1, 1, 0, 1] => Ok(Mode::Transparency),
                    _ => Err(ErrorKind::Unsupported.into()),
                }
            }
            Protocol::EarFun => {
                // 0314 has no ACK. Firmware can return the old state for up to 2.1s.
                if let Command::Anc(m) = op {
                    t.write(&earfun(0x0314, &[encode(m)], false)?)?;
                }
                for retry in 0..=5 {
                    let [value] = self.exchange(t, 0x0315, &[])?[..] else {
                        return Err(invalid());
                    };
                    let actual = mode(value)?;
                    if op == Command::ReadAnc || op == Command::Anc(actual) || retry == 5 {
                        return Ok(actual);
                    }
                    t.settle(Duration::from_millis(450));
                }
                Err(ErrorKind::TimedOut.into())
            }
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
}
impl DeviceDriver for Earbuds {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: true,
            noise_tuning: self.tuning,
            ..Default::default()
        }
    }
    fn execute(&mut self, t: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities().supports(op) {
            return Err(ErrorKind::Unsupported.into());
        }
        match op {
            Command::Battery => self.battery(t),
            _ if self.protocol == Protocol::Rcsp => self.redmi(t, op),
            Command::ReadAnc | Command::Anc(_) => self.noise(t, op).map(Report::Anc),
            _ => Err(ErrorKind::Unsupported.into()),
        }
    }
}
