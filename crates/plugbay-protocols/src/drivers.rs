//! A driver is a stateful protocol endpoint. Only a transport touches the OS.
use crate::{
    Result, check, cmf_watch as w, huawei_freebuds as h, invalid, nothing_cmf_buds as c, percent,
};
use plugbay_core::{
    BatteryInfo, Command, DeviceCapabilities, DeviceModel as Model, Equalizer,
    NoiseControlMode as Mode, Report,
};
use std::io;

/// Allow a burst of 64 unsolicited frames, an optional ACK and the reply.
/// This caps work on a noisy link; the transport's shared deadline still applies.
/// Send each request once, outside the read loop.
pub const REPLY_WINDOW: usize = 64 + 2;

/// One connected link. Implementations bound reads and return one complete frame.
pub trait Transport {
    fn write(&mut self, frame: &[u8]) -> Result<()>;
    fn read(&mut self) -> Result<Vec<u8>>;
    /// Allow a hardware setting to settle on the worker. Simulated peers settle immediately.
    fn settle(&mut self, delay: std::time::Duration) {
        std::thread::sleep(delay);
    }
}

pub trait DeviceDriver {
    fn capabilities(&self) -> DeviceCapabilities;
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report>;
}

fn unsupported() -> io::Error {
    io::Error::from(io::ErrorKind::Unsupported)
}
pub fn huawei_eq(model: Model, preset: Equalizer) -> Result<u8> {
    use Equalizer::*;
    if !model.presets().contains(&preset) {
        return Err(unsupported());
    }
    Ok(match (model, preset) {
        (
            Model::HuaweiFreeBuds7
            | Model::HuaweiFreeClip
            | Model::HuaweiFreeBudsPro3
            | Model::HuaweiFreeBudsPro4
            | Model::HuaweiFreeBudsPro5,
            Default,
        ) => 5,
        (Model::HuaweiFreeClip | Model::HuaweiFreeBudsPro3 | Model::HuaweiFreeBudsPro4, Bass) => 1,
        (Model::HuaweiFreeClip | Model::HuaweiFreeBudsPro3 | Model::HuaweiFreeBudsPro4, Treble) => {
            2
        }
        (_, Default) => 1,
        (_, Bass) => 2,
        (_, Treble) => 3,
        (_, Vocals) => 9,
        (_, Classical) => 0xc9,
        _ => return Err(unsupported()),
    })
}
pub fn huawei_preset(model: Model, code: u8) -> Result<Equalizer> {
    model
        .presets()
        .iter()
        .copied()
        .find(|p| huawei_eq(model, *p).ok() == Some(code))
        .ok_or_else(unsupported)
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

pub struct FreeBuds(pub Model);
impl DeviceDriver for FreeBuds {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: !matches!(
                self.0,
                Model::HuaweiFreeBuds3
                    | Model::HuaweiFreeBudsSe
                    | Model::HuaweiFreeBudsSe2
                    | Model::HuaweiFreeBudsSe3
                    | Model::HuaweiFreeClip
                    | Model::HuaweiFreeClip2
                    | Model::HonorEarbuds3Pro
                    | Model::HonorEarbudsX10Pro
                    | Model::HuaweiFreeLacePro
            ),
            equalizer: !self.0.presets().is_empty(),
            ..Default::default()
        }
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities().supports(op) {
            return Err(unsupported());
        }
        const TAGS: &[(u8, &[u8])] = &[
            (1, &[]),
            (2, &[]),
            (3, &[]),
            (4, &[]),
            (5, &[]),
            (6, &[]),
            (7, &[]),
            (8, &[]),
        ];
        let (cmd, fields) = match op {
            Command::Battery => (h::BATTERY, &TAGS[..3]),
            Command::ReadAnc | Command::Anc(_) => (h::ANC, &TAGS[..2]),
            Command::ReadEq | Command::Eq(_) => (h::EQ, TAGS),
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
            link.write(&h::frame(h::SET_EQ, &[(1, &[huawei_eq(self.0, preset)?])])?)?;
        }
        link.write(&h::frame(cmd, fields)?)?;
        for _ in 0..REPLY_WINDOW {
            let raw = link.read()?;
            let packet = h::parse(&raw)?;
            if packet.cmd != cmd {
                continue;
            }
            return match cmd {
                h::BATTERY => {
                    let mut b = packet.battery()?;
                    // Docked earbuds on SE 2/3 report zero while the pair retains its level.
                    if matches!(self.0, Model::HuaweiFreeBudsSe2 | Model::HuaweiFreeBudsSe3) {
                        b.left = b.left.filter(|n| *n != 0);
                        b.right = b.right.filter(|n| *n != 0);
                        if b == BatteryInfo::default() {
                            return Err(invalid());
                        }
                    }
                    if self.0.single_cell() {
                        b = BatteryInfo {
                            device: Some(b.device.or(b.left).ok_or_else(invalid)?),
                            ..Default::default()
                        };
                    }
                    Ok(Report::Battery(b))
                }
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
                    Ok(Report::Eq(huawei_preset(self.0, *preset)?))
                }
            };
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

pub struct Buds {
    model: Model,
    seq: u8,
    tuning: c::Tuning,
}
pub type B172 = Buds;
impl Default for Buds {
    fn default() -> Self {
        Self::new(Model::CmfBuds2Pro)
    }
}
impl Buds {
    pub fn nothing() -> Self {
        Self::new(Model::NothingEar2024)
    }
    pub fn new(model: Model) -> Self {
        Self {
            model,
            seq: 0,
            tuning: if model.listening_modes() {
                c::Tuning::Cmf
            } else {
                c::Tuning::Nothing
            },
        }
    }
    // Some NT Link firmware ignores state requests until the first device-info query.
    pub fn activate(&mut self, link: &mut dyn Transport) -> Result<()> {
        self.send(link, c::INFO, &[])
    }
    fn send(&mut self, link: &mut dyn Transport, cmd: u16, data: &[u8]) -> Result<()> {
        self.seq = self.seq.wrapping_add(1).max(1);
        link.write(&c::Profile::Modbus.frame(cmd, self.seq, data)?)
    }
}
impl DeviceDriver for Buds {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            anc: !matches!(self.model, Model::NothingEarOpen | Model::NothingEarStick),
            equalizer: !self.model.presets().is_empty(),
            ..Default::default()
        }
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.capabilities().supports(op) {
            return Err(unsupported());
        }
        let (read_eq, set_eq) = self.tuning.commands();
        let cmd = match op {
            Command::Battery => c::BATTERY,
            Command::ReadAnc => c::ANC,
            Command::Anc(mode) => {
                self.send(link, c::SET, &[1, cmf_mode(mode), 0])?;
                c::ANC
            }
            Command::ReadEq => read_eq,
            Command::Eq(preset) => {
                self.send(link, set_eq, &[self.tuning.encode(preset)?, 0])?;
                read_eq
            }
            _ => return Err(unsupported()),
        };
        self.send(link, cmd, &[])?;
        for _ in 0..REPLY_WINDOW {
            let raw = link.read()?;
            // Unsolicited 0x0300 notifications have no CRC. Never accept them as replies.
            if raw.starts_with(&[0x55, 0, 3]) {
                continue;
            }
            let (opcode, seq, data) = c::Profile::Modbus.parse(&raw)?;
            if opcode != cmd & 0x7fff || seq != self.seq {
                continue;
            }
            return match cmd {
                c::BATTERY => Ok(Report::Battery(c::battery(data)?)),
                c::ANC => Ok(Report::Anc(c::mode(data)?)),
                _ => Ok(Report::Eq(
                    self.tuning.decode(*data.first().ok_or_else(invalid)?)?,
                )),
            };
        }
        Err(io::ErrorKind::TimedOut.into())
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
    for _ in 0..REPLY_WINDOW {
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
    Err(io::ErrorKind::TimedOut.into())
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

#[cfg(test)]
mod tests {
    use super::*;
    use hex_literal::hex;
    use std::collections::VecDeque;

    // Fixed vectors: don't let a shared encoder mask incorrect product opcodes.
    #[derive(Default)]
    struct Script {
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
    }
    impl Transport for Script {
        fn write(&mut self, frame: &[u8]) -> Result<()> {
            self.writes.push(frame.to_vec());
            Ok(())
        }
        fn read(&mut self) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or_else(invalid)
        }
    }
    #[test]
    fn docked_se_cells_need_an_actual_remaining_reading() {
        for model in [Model::HuaweiFreeBudsSe2, Model::HuaweiFreeBudsSe3] {
            let mut driver = FreeBuds(model);
            let mut peer = Script::default();
            peer.replies.extend([
                h::frame(h::BATTERY, &[(2, &[0, 0, 255])]).unwrap(),
                h::frame(h::BATTERY, &[(1, &[0]), (2, &[0, 0, 255])]).unwrap(),
                h::frame(h::BATTERY, &[(2, &[255, 0, 87])]).unwrap(),
            ]);
            assert_eq!(
                driver
                    .execute(&mut peer, Command::Battery)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidData
            );
            assert!(
                matches!(driver.execute(&mut peer,Command::Battery),Ok(Report::Battery(b)) if b.device == Some(0) && b.left.is_none())
            );
            assert!(
                matches!(driver.execute(&mut peer,Command::Battery),Ok(Report::Battery(b)) if b.case == Some(87))
            );
        }
    }

    #[test]
    fn freebuds_5i_drains_notifications_without_replaying_commands() {
        let mut driver = FreeBuds(Model::HuaweiFreeBuds5i);
        let mut peer = Script::default();
        // 17-byte 0x2b36 frames and battery notifications arrived between 5i polls.
        let push = h::frame(0x2b36, &[(1, &[0; 7])]).unwrap();
        peer.replies.extend(vec![push.clone(); 12]);
        peer.replies
            .push_back(h::frame(h::BATTERY_NOTIFY, &[(1, &[45])]).unwrap());
        peer.replies
            .push_back(h::frame(h::BATTERY, &[(1, &[85])]).unwrap());
        assert!(
            matches!(driver.execute(&mut peer, Command::Battery), Ok(Report::Battery(b)) if b.device == Some(85))
        );
        peer.replies.extend(vec![push.clone(); 64]);
        peer.replies.push_back(h::frame(h::SET, &[]).unwrap());
        peer.replies
            .push_back(h::frame(h::ANC, &[(1, &[0, 2])]).unwrap());
        assert_eq!(
            driver
                .execute(&mut peer, Command::Anc(Mode::Transparency))
                .unwrap(),
            Report::Anc(Mode::Transparency)
        );
        peer.replies.extend(vec![push; 64]);
        peer.replies.push_back(h::frame(h::SET_EQ, &[]).unwrap());
        peer.replies
            .push_back(h::frame(h::EQ, &[(2, &[2])]).unwrap());
        assert_eq!(
            driver
                .execute(&mut peer, Command::Eq(Equalizer::Bass))
                .unwrap(),
            Report::Eq(Equalizer::Bass)
        );
        let sent: Vec<_> = peer
            .writes
            .iter()
            .map(|raw| h::parse(raw).unwrap().cmd)
            .collect();
        assert_eq!(sent, [h::BATTERY, h::SET, h::ANC, h::SET_EQ, h::EQ]);
    }

    #[test]
    fn unrelated_packets_exhaust_the_request_not_the_decoder() {
        let mut peer = Script {
            replies: vec![h::frame(h::PUSH, &[]).unwrap(); REPLY_WINDOW + 1].into(),
            ..Script::default()
        };
        let mut driver = FreeBuds(Model::HuaweiFreeBudsPro3);
        assert_eq!(
            driver
                .execute(&mut peer, Command::Battery)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        assert_eq!(peer.replies.len(), 1);
        peer.replies
            .push_back(h::frame(h::BATTERY, &[(1, &[45])]).unwrap());
        assert!(
            matches!(driver.execute(&mut peer,Command::Battery),Ok(Report::Battery(b)) if b.device == Some(45))
        );
        peer.replies.push_back(vec![0x5a, 0, 1]);
        assert_eq!(
            driver
                .execute(&mut peer, Command::Battery)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        peer.replies = vec![vec![0x55, 0, 3]; REPLY_WINDOW].into();
        assert_eq!(
            Buds::default()
                .execute(&mut peer, Command::Battery)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        peer.replies = vec![w::frame(w::PAIR, &[], None).unwrap(); REPLY_WINDOW].into();
        assert_eq!(
            request(&mut peer, None, w::PAIR, &[], w::PROOF)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn different_tuning_tables_and_stale_response() {
        let mut peer = Script::default();
        let mut cmf = Buds::default();
        assert!(
            cmf.execute(&mut peer, Command::Eq(Equalizer::Bass))
                .is_err()
        );
        assert!(peer.writes.is_empty());
        peer.replies.extend([
            hex!("556001504002000103007cad").to_vec(), // previous request
            hex!("556001504002000201008dcd").to_vec(),
        ]);
        assert_eq!(
            cmf.execute(&mut peer, Command::Eq(Equalizer::Rock))
                .unwrap(),
            Report::Eq(Equalizer::Rock)
        );
        assert_eq!(peer.writes[0], hex!("5560011df00200010100faf9"));
        assert_eq!(peer.writes[1], hex!("55600150c00000029912"));
        let mut ear = Buds::nothing();
        peer.replies
            .push_back(hex!("5560011f4002000203003269").to_vec());
        assert_eq!(
            ear.execute(&mut peer, Command::Eq(Equalizer::Bass))
                .unwrap(),
            Report::Eq(Equalizer::Bass)
        );
        assert_eq!(peer.writes[2], hex!("55600110f002000103002759"));
        assert_eq!(peer.writes[3], hex!("5560011fc0000002ccdc"));
    }
}
