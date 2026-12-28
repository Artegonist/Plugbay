//! A driver is a stateful protocol endpoint. Only a transport touches the OS.
use crate::{
    Result, check, cmf_watch as w, huawei_freebuds as h, invalid, nothing_cmf_buds as c, percent,
};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, Equalizer, NoiseControlMode as Mode, Report,
};
use std::io;

/// One connected link. Implementations bound reads and return one complete frame.
pub trait Transport {
    fn write(&mut self, frame: &[u8]) -> Result<()>;
    fn read(&mut self) -> Result<Vec<u8>>;
}

pub trait DeviceDriver {
    fn capabilities(&self) -> DeviceCapabilities;
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report>;
}

fn unsupported() -> io::Error {
    io::Error::from(io::ErrorKind::Unsupported)
}
fn audio() -> DeviceCapabilities {
    DeviceCapabilities {
        battery: true,
        anc: true,
        equalizer: true,
        ..Default::default()
    }
}

pub fn eq_code(preset: Equalizer) -> u8 {
    match preset {
        Equalizer::Default => 0,
        Equalizer::Bass => 1,
        Equalizer::Treble => 2,
    }
}
pub fn eq(code: u8) -> Result<Equalizer> {
    [Equalizer::Default, Equalizer::Bass, Equalizer::Treble]
        .get(usize::from(code))
        .copied()
        .ok_or_else(invalid)
}
pub fn huawei_mode(mode: Mode) -> u8 {
    match mode {
        Mode::On => 1,
        Mode::Off => 0,
        Mode::Transparency => 2,
    }
}
pub fn cmf_mode(mode: Mode) -> u8 {
    match mode {
        Mode::On => 1,
        Mode::Off => 5,
        Mode::Transparency => 7,
    }
}

pub struct FreeBuds;
impl DeviceDriver for FreeBuds {
    fn capabilities(&self) -> DeviceCapabilities {
        audio()
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        let (cmd, fields): (u16, &[u8]) = match op {
            Command::Battery => (h::BATTERY, &[1, 2, 3]),
            Command::ReadAnc | Command::Anc(_) => (h::ANC, &[1, 2]),
            Command::ReadEq | Command::Eq(_) => (h::EQ, &[1, 2, 3, 4, 5, 6, 7, 8]),
            _ => return Err(unsupported()),
        };
        // SET and GET use different TLV byte orders. Read back instead of trusting an ACK.
        if let Command::Anc(mode) = op {
            link.write(&h::frame(
                h::SET,
                &[(
                    1,
                    &[huawei_mode(mode), if mode == Mode::Off { 0 } else { 255 }],
                )],
            )?)?;
        } else if let Command::Eq(preset) = op {
            link.write(&h::frame(h::SET_EQ, &[(1, &[eq_code(preset) + 1])])?)?;
        }
        let tags: Vec<_> = fields.iter().map(|&tag| (tag, &[][..])).collect();
        link.write(&h::frame(cmd, &tags)?)?;
        for _ in 0..12 {
            let raw = link.read()?;
            let packet = h::parse(&raw)?;
            if packet.cmd != cmd {
                continue;
            }
            return match cmd {
                h::BATTERY => Ok(Report::Battery(packet.battery()?)),
                h::ANC => {
                    let [_, mode] = packet.get(1)? else {
                        return Err(invalid());
                    };
                    Ok(Report::Anc(h::mode(*mode)?))
                }
                _ => {
                    let [preset] = packet.get(2)? else {
                        return Err(invalid());
                    };
                    Ok(Report::Eq(eq(preset.wrapping_sub(1))?))
                }
            };
        }
        Err(invalid())
    }
}

#[derive(Default)]
pub struct B172 {
    seq: u8,
}
impl B172 {
    fn send(&mut self, link: &mut dyn Transport, cmd: u16, data: &[u8]) -> Result<()> {
        self.seq = self.seq.wrapping_add(1).max(1);
        link.write(&c::Profile::Modbus.frame(cmd, self.seq, data)?)
    }
}
impl DeviceDriver for B172 {
    fn capabilities(&self) -> DeviceCapabilities {
        audio()
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        let cmd = match op {
            Command::Battery => c::BATTERY,
            Command::ReadAnc => c::ANC,
            Command::Anc(mode) => {
                self.send(link, c::SET, &[1, cmf_mode(mode), 0])?;
                c::ANC
            }
            Command::ReadEq => c::EQ,
            Command::Eq(preset) => {
                self.send(link, c::SET_EQ, &[eq_code(preset), 0])?;
                c::EQ
            }
            _ => return Err(unsupported()),
        };
        self.send(link, cmd, &[])?;
        for _ in 0..12 {
            let raw = link.read()?;
            let (opcode, seq, data) = c::Profile::Modbus.parse(&raw)?;
            if opcode != cmd & 0x7fff || seq != self.seq {
                continue;
            }
            return match cmd {
                c::BATTERY => Ok(Report::Battery(c::battery(data)?)),
                c::ANC => Ok(Report::Anc(c::mode(data)?)),
                _ => Ok(Report::Eq(eq(*data.first().ok_or_else(invalid)?)?)),
            };
        }
        Err(invalid())
    }
}

pub struct Watch {
    key: w::Key,
}
fn request(
    link: &mut dyn Transport,
    key: Option<&w::Key>,
    op: u32,
    data: &[u8],
    expected: u32,
) -> Result<Vec<u8>> {
    link.write(&w::frame(op, data, key)?)?;
    for _ in 0..8 {
        let (code, data) = w::parse(&link.read()?, key)?;
        if code == 0xffffa061 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                "CMF Watch: запрос отклонён (0xffffa061)",
            ));
        }
        if code == expected {
            return Ok(data);
        }
    }
    Err(invalid())
}
impl Watch {
    /// Explicit, user-initiated pairing. No authentication data is published to the store.
    pub fn pair(link: &mut dyn Transport, random: w::Key) -> Result<Self> {
        link.write(w::SHELL)?;
        let secret = w::secret(&link.read()?)?;
        let proof = request(link, None, w::PAIR, &w::signed(&random, &secret), w::PROOF)?;
        let peer = w::verify(&proof, &secret)?;
        let auth = w::derive(&[random, peer].concat(), &secret);
        request(link, Some(&auth), w::PHONE, b"\xa5Plugbay", w::MAC)?;
        let nonce = request(link, Some(&auth), w::NONCE, &[0xa5], w::CHALLENGE)?;
        check(!nonce.is_empty())?;
        let key = w::derive(&nonce, &auth);
        request(link, Some(&key), w::CONFIRM, &[0xa5], w::READY)?;
        Ok(Self { key })
    }
}
impl DeviceDriver for Watch {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            watch: true,
            ..Default::default()
        }
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        let k = Some(&self.key);
        match op {
            Command::Battery => {
                let data = request(link, k, w::BATTERY, &[0xa5], w::BATTERY)?;
                let [level, 0..=1] = data[..] else {
                    return Err(invalid());
                };
                Ok(Report::Battery(BatteryInfo {
                    device: Some(percent(level).ok_or_else(invalid)?),
                    ..Default::default()
                }))
            }
            Command::Sync(time) => {
                link.write(&w::frame(w::CLOCK, &time, k)?)?;
                Ok(Report::Ack)
            }
            Command::Notify(when) => {
                let mut msg = vec![0xff, 0];
                msg.extend(when.to_be_bytes());
                msg.extend(b"\x07PlugbayTest");
                request(link, k, w::NOTIFY, &msg, w::NOTIFIED)?;
                Ok(Report::Ack)
            }
            _ => Err(unsupported()),
        }
    }
}
