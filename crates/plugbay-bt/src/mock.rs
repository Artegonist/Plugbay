//! Device-side protocol peers. No access to the host snapshot or Bluetooth APIs.
use plugbay_core::{DeviceModel, Equalizer, NoiseControlMode as Mode, Protocol};
use plugbay_protocols::{
    Result, Transport, check, cmf_watch as w, drivers::*, galaxy as g, huawei_freebuds as h,
    invalid, nothing_cmf_buds as c, realme, sony, soundcore as sc,
};
use std::{collections::VecDeque, io};

/// One synthetic response, handled by the same driver as a real transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MockScenario {
    /// Delay the next read for two seconds on the Bluetooth worker.
    SlowResponse,
    Timeout,
    Disconnect,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Pair(w::Key),
    Phone(w::Key),
    Nonce(w::Key),
    Confirm(w::Key),
    Clock(w::Key),
    Active(w::Key),
}

pub struct MockTransport {
    model: DeviceModel,
    levels: [u8; 3],
    mode: Mode,
    strength: u8,
    adaptive: bool,
    preset: Equalizer,
    stage: Stage,
    queue: VecDeque<Vec<u8>>,
    sony_seq: u8,
    next_read: Option<MockScenario>,
    game_mode: bool,
    codec: u8,
    taps: [[u8; 4]; 4],
}
impl MockTransport {
    pub fn new(model: DeviceModel, levels: [u8; 3]) -> Self {
        Self {
            model,
            levels,
            mode: Mode::On,
            strength: if model == DeviceModel::RedmiBuds8Pro {
                13
            } else {
                0
            },
            adaptive: false,
            preset: if model.listening_modes() {
                Equalizer::Dirac
            } else {
                Equalizer::Default
            },
            stage: Stage::Idle,
            queue: VecDeque::new(),
            sony_seq: 0,
            next_read: None,
            game_mode: false,
            codec: 2,
            taps: [[1, 1, 2, 1], [1, 1, 3, 5], [2, 1, 2, 6], [2, 1, 3, 17]],
        }
    }
    pub fn simulate_next_read(&mut self, scenario: MockScenario) {
        self.next_read = Some(scenario);
    }
    pub fn set_level(&mut self, index: usize, level: u8) -> Result<()> {
        check(level <= 100 && (index == 0 || !self.model.single_cell()))?;
        *self.levels.get_mut(index).ok_or_else(invalid)? = level;
        Ok(())
    }
    fn xm5(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>> {
        let (kind, seq, payload) = sony::parse(data)?;
        if kind == sony::ACK {
            return Ok(None);
        }
        check(self.queue.len() < 15 && seq == self.sony_seq)?;
        let reply = match payload.as_slice() {
            [0, 0] if self.model.protocol() == Protocol::MdrV1 => vec![1, 0, 0x70, 0],
            [0x66, 2] => vec![
                0x67,
                2,
                u8::from(self.mode != Mode::Off),
                2,
                if self.mode == Mode::On { 2 } else { 0 },
                1,
                0,
                0,
            ],
            [0x68, 2, effect, 1, nc, 1, 0, _] => {
                self.mode = match (effect, nc) {
                    (0, _) => Mode::Off,
                    (0x11, 2) => Mode::On,
                    (0x11, 0) => Mode::Transparency,
                    _ => return Err(invalid()),
                };
                vec![]
            }
            [0, 0] => vec![1, 0, 3, 0, 0, 1, 0, 0],
            [6, 0] => vec![7, 0, 3, 0x20, 0xff, 0x6b, 8, 0x50, 0x11],
            [0x22, 0] => vec![0x23, 0, self.levels[0], 0],
            [0x66, 0x17] => vec![
                0x67,
                0x17,
                1,
                u8::from(self.mode != Mode::Off),
                u8::from(self.mode == Mode::Transparency),
                0,
                20,
            ],
            [0x68, 0x17, 1, enabled, ambient, 0, 0..=20] => {
                self.mode = match (enabled, ambient) {
                    (0, _) => Mode::Off,
                    (1, 1) => Mode::Transparency,
                    (1, 0) => Mode::On,
                    _ => return Err(invalid()),
                };
                vec![]
            }
            [0x56, 0] => vec![
                0x57,
                0,
                match self.preset {
                    Equalizer::Default => 0,
                    Equalizer::Bass => 0x16,
                    Equalizer::Treble => 0x15,
                    _ => return Err(invalid()),
                },
                0,
            ],
            [0x58, 0, code, 0] => {
                self.preset = match code {
                    0 => Equalizer::Default,
                    0x16 => Equalizer::Bass,
                    0x15 => Equalizer::Treble,
                    _ => return Err(invalid()),
                };
                vec![]
            }
            _ => return Err(invalid()),
        };
        self.sony_seq ^= 1;
        self.queue
            .push_back(sony::frame(sony::ACK, self.sony_seq, &[]));
        Ok((!reply.is_empty()).then(|| sony::frame(sony::DATA, seq, &reply)))
    }
    fn freebuds(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let p = h::parse(data)?;
        match p.cmd {
            h::BATTERY if self.model.single_cell() => h::frame(p.cmd, &[(1, &self.levels[..1])]),
            h::BATTERY => h::frame(
                p.cmd,
                &[(1, &self.levels[..1]), (2, &self.levels), (3, &[0; 3])],
            ),
            h::ANC => h::frame(p.cmd, &[(1, &[0, huawei_mode(self.mode)])]),
            h::EQ => h::frame(p.cmd, &[(2, &[huawei_eq(self.model, self.preset)?])]),
            h::SET => {
                let [mode, _] = p.get(1)? else {
                    return Err(invalid());
                };
                self.mode = h::mode(*mode)?;
                h::frame(p.cmd, &[])
            }
            h::SET_EQ => {
                let [id] = p.get(1)? else {
                    return Err(invalid());
                };
                self.preset = huawei_preset(self.model, *id)?;
                h::frame(p.cmd, &[])
            }
            _ => Err(invalid()),
        }
    }
    fn buds(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let codec = c::Profile::Modbus;
        let (cmd, seq, payload) = codec.parse(data)?;
        let tuning = if self.model.listening_modes() {
            c::Tuning::Cmf
        } else {
            c::Tuning::Nothing
        };
        let (read_eq, set_eq) = tuning.commands();
        let [l, r, b] = self.levels;
        let reply = match (cmd, payload) {
            (c::INFO, []) => vec![],
            (c::BATTERY, []) if self.model.single_cell() => vec![1, 6, l],
            (c::BATTERY, []) => vec![3, 2, l, 3, r, 4, b],
            (c::ANC, []) => vec![1, cmf_mode(self.mode), 0],
            (op, []) if op == read_eq => vec![tuning.encode(self.preset)?, 0],
            (c::SET, [1, _, 0]) => {
                self.mode = c::mode(payload)?;
                vec![0]
            }
            (op, [id, 0]) if op == set_eq => {
                self.preset = tuning.decode(*id)?;
                vec![0]
            }
            _ => return Err(invalid()),
        };
        codec.frame(cmd & 0x7fff, seq, &reply)
    }
    fn galaxy(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let (cmd, payload) = g::parse(data)?;
        match (cmd, payload) {
            (g::MANAGER, [1, 1, 34]) => {
                let mut payload = [0; 13];
                payload[2..4].copy_from_slice(&self.levels[..2]);
                payload[7] = self.levels[2];
                payload[12] = huawei_mode(self.mode);
                g::frame(g::STATUS, &payload, false)
            }
            (g::SET, [n]) => {
                self.mode = g::decode(*n)?;
                g::frame(g::MODE, &[*n], false)
            }
            _ => Err(invalid()),
        }
    }
    fn soundcore(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let profile = sc::profile(self.model)?;
        let (cmd, payload) = sc::parse(data)?;
        let mut block = vec![0; profile.width];
        block[0] = sc::encode(self.mode);
        if self.model == DeviceModel::SoundcoreSpaceOne {
            block[2] = block[0];
        }
        match (cmd, payload) {
            (sc::STATE, []) => {
                let mut state = vec![0; 103];
                if profile.buds {
                    state[2] = profile.encode_level(self.levels[0]);
                    state[3] = profile.encode_level(self.levels[1]);
                    state[37] = self.levels[2].div_ceil(10).saturating_sub(1);
                } else {
                    state[0] = profile.encode_level(self.levels[0]);
                }
                if self.model == DeviceModel::SoundcoreSpace2 {
                    state[71..77].copy_from_slice(&block);
                }
                sc::frame(cmd, &state, false)
            }
            (sc::MODE, []) => sc::frame(cmd, &block, false),
            (sc::SET, [m, ..]) if payload.len() == profile.width => {
                if self.model == DeviceModel::SoundcoreSpaceOne {
                    check(payload[2] == *m)?;
                }
                self.mode = sc::mode(*m)?;
                sc::frame(cmd, &[], false)
            }
            _ => Err(invalid()),
        }
    }
    fn earbuds(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>> {
        use plugbay_protocols::earbuds::{earfun, hey_melody, rcsp};
        let [l, r, b] = self.levels;
        let mode = huawei_mode(self.mode);
        let answer = match (self.model.protocol(), data) {
            (Protocol::HeyMelody, [0xaa, _, 0, 0, cmd, kind, seq, _, 0, p @ ..]) => {
                let response = match (*kind, *cmd, p) {
                    (1, 6, []) => vec![0, 3, 1, l, 2, r, 3, b],
                    (1, 12, [1, 1]) => match self.mode {
                        Mode::On => vec![0, 1, 1, 16, 0],
                        Mode::Off => vec![0, 1, 1, 8, 0],
                        Mode::Transparency => vec![0, 1, 1, 0, 1],
                    },
                    (4, 4, [1, 1, m]) => {
                        self.mode = match m {
                            1 => Mode::Off,
                            2 => Mode::On,
                            4 => Mode::Transparency,
                            _ => return Err(invalid()),
                        };
                        vec![0]
                    }
                    _ => return Err(invalid()),
                };
                hey_melody(u16::from_le_bytes([*cmd, *kind | 0x80]), *seq, &response)?
            }
            (Protocol::Rcsp, [0xfe, 0xdc, 0xba, 0xc0, cmd, _, _, seq, p @ .., 0xef]) => {
                let response = match (*cmd, p) {
                    (2, [255, 255, 255, 255]) => vec![0, *seq, 4, 7, l, r, b],
                    (0xf3, [0, 11]) => vec![0, *seq, 4, 0, 11, mode, self.strength],
                    (0xf3, [0, 0x25]) if self.model == DeviceModel::RedmiBuds8Pro => {
                        vec![0, *seq, 3, 0, 0x25, u8::from(self.adaptive)]
                    }
                    (0xf2, [3, 0, 0x25, v @ 0..=1]) if self.model == DeviceModel::RedmiBuds8Pro => {
                        self.adaptive = *v == 1;
                        vec![0, *seq]
                    }
                    (0xf2, [4, 0, 11, m, strength]) => {
                        self.mode = h::mode(*m)?;
                        self.strength = *strength;
                        vec![0, *seq]
                    }
                    _ => return Err(invalid()),
                };
                rcsp(0, *cmd, &response)?
            }
            (Protocol::EarFun, [255, 4, 0, _, 0, 10, 3, cmd, p @ ..]) => {
                let v = match (*cmd, p) {
                    (6, []) => l,
                    (7, []) => r,
                    (0x17, []) => b,
                    (0x15, []) => mode,
                    (0x14, [m]) => {
                        self.mode = h::mode(*m)?;
                        return Ok(None);
                    }
                    _ => return Err(invalid()),
                };
                earfun(0x8300 | u16::from(*cmd), &[0, v], true)?
            }
            _ => return Err(invalid()),
        };
        Ok(Some(answer))
    }
    fn bose(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let legacy = self.model == DeviceModel::BoseQc35;
        Ok(match data {
            [0, 1, 1, 0] => vec![0, 1, 3, 5, b'1', b'.', b'1', b'.', b'0'],
            [2, 2, 1, 0] if legacy => vec![2, 2, 3, 1, self.levels[0]],
            [2, 2, 1, 0] => vec![2, 2, 3, 4, self.levels[0], 255, 255, 0],
            [1, 6, 1, 0] if legacy => vec![1, 6, 3, 2, u8::from(self.mode == Mode::On), 11],
            [1, 6, 2, 1, v @ (0 | 1 | 3)] if legacy => {
                self.mode = if *v == 0 { Mode::Off } else { Mode::On };
                vec![1, 6, 3, 2, *v, 11]
            }
            [31, 3, 1, 0] if !legacy => {
                vec![31, 3, 3, 1, u8::from(self.mode == Mode::Transparency)]
            }
            [31, 3, 5, 2, v @ (0 | 1), 0] if !legacy => {
                self.mode = if *v == 0 {
                    Mode::On
                } else {
                    Mode::Transparency
                };
                vec![31, 3, 7, 0]
            }
            _ => return Err(invalid()),
        })
    }
    fn realme(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let packet = realme::Decoder::default()
            .decode(data)?
            .ok_or_else(invalid)?;
        let [l, r, c] = self.levels;
        let mut payload = vec![0];
        match (packet.cmd, packet.payload.as_slice()) {
            (realme::INFO, []) => payload.extend([0x8a, 1, 2, 0, 0x20]),
            (realme::BATTERY, []) => payload.extend([3, 1, l, 2, r, 3, c]),
            (realme::ANC, [1, 1]) => payload.extend([1, 1, realme::anc_value(self.mode)]),
            (realme::SET_ANC, [1, 1, value]) => self.mode = realme::anc(&[1, 1, *value])?,
            (realme::SWITCHES, [1, realme::GAME_MODE]) => {
                payload.extend([1, realme::GAME_MODE, u8::from(self.game_mode)]);
            }
            (realme::SET_SWITCH, [realme::GAME_MODE, enabled @ 0..=1]) => {
                self.game_mode = *enabled == 1
            }
            (realme::CODECS, []) => payload.extend([0x83, 0]),
            (realme::CODEC, []) => payload.push(self.codec),
            (realme::SET_CODEC, [codec @ (1 | 2 | 8), _, 0]) => self.codec = *codec,
            (realme::TAPS, query) if query == realme::TAP_QUERY => {
                payload.push(self.taps.len() as u8);
                for binding in self.taps {
                    payload.extend(binding);
                }
            }
            (realme::SET_TAP, [1, side, 1, gesture, action]) => {
                let binding = self
                    .taps
                    .iter_mut()
                    .find(|b| b[0] == *side && b[2] == *gesture)
                    .ok_or_else(invalid)?;
                binding[3] = *action;
            }
            _ => return Err(invalid()),
        }
        realme::frame(packet.cmd | 0x8000, packet.seq, &payload)
    }
    fn gatt(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let [l, r, b] = self.levels;
        Ok(match (self.model.protocol(), data) {
            (Protocol::Jbl, [0xaa, 0x9b, 2, 1, 1]) => vec![0xaa, 0x9b, 3, 2, 1, 0],
            (Protocol::Jbl, [0xaa, 0x25, 1, 0]) => {
                vec![0xaa, 0x25, 13, 1, 0, 0, l, r, 0, b, 0, 0, 0, 0, 0, 0]
            }
            (Protocol::Jbl, [0xaa, 0x91, 1, 0x11] | [0xaa, 0x91, 7, 0x10, 1, _, 2, _, 3, 0]) => {
                if data.len() == 10 {
                    self.mode = match (data[5], data[7]) {
                        (0, 0) => Mode::Off,
                        (1, 0) => Mode::On,
                        (0, 1) => Mode::Transparency,
                        _ => return Err(invalid()),
                    };
                }
                vec![
                    0xaa,
                    0x91,
                    7,
                    0x12,
                    1,
                    u8::from(self.mode == Mode::On),
                    2,
                    u8::from(self.mode == Mode::Transparency),
                    3,
                    0,
                ]
            }
            (Protocol::Tozo, [0, 2, 0, 0]) => vec![0, 2, 2, l, r, l.wrapping_add(r)],
            (Protocol::Tozo, [0, 0x30, 0, 0]) => {
                let v = huawei_mode(self.mode);
                vec![0, 0x30, 1, v, v]
            }
            (Protocol::Tozo, [16, cmd, 1, v, n]) if v == n => {
                self.mode = match (*cmd, *v) {
                    (4, 0) => Mode::Off,
                    (4, 1) => Mode::On,
                    (5, 1) => Mode::Transparency,
                    _ => return Err(invalid()),
                };
                vec![16, *cmd, 1, 0, 0]
            }
            _ => return Err(invalid()),
        })
    }
    fn watch(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>> {
        if data == w::SHELL {
            use std::fmt::Write;
            let seed = rand::random::<w::Key>();
            let mut line = String::from("GETSECRET:");
            for b in seed {
                write!(line, "{b:02x}").map_err(|_| invalid())?;
            }
            line.push_str(",OK\r\n");
            self.stage = Stage::Pair(seed);
            return Ok(Some(line.into_bytes()));
        }
        use Stage::*;
        let stage = std::mem::take(&mut self.stage);
        let key = match &stage {
            Idle | Pair(_) => None,
            Phone(k) | Nonce(k) | Confirm(k) | Clock(k) | Active(k) => Some(k),
        };
        let (op, d) = w::parse(data, key)?;
        let (next, reply) = match (&stage, op, d.as_slice()) {
            (Pair(seed), w::PAIR, proof) => {
                let r1 = w::verify(proof, seed)?;
                let r2 = rand::random();
                let auth = w::derive(&[r1, r2].concat(), seed);
                let mut message = w::frame(w::PROOF, &w::signed(&r2, seed), None)?;
                message.truncate(message.len() - 4);
                self.stage = Phone(auth);
                return Ok(Some(message));
            }
            (Phone(k), w::PHONE, [0xa5, ..]) => (Nonce(*k), w::frame(w::MAC, &[0; 6], key)?),
            (Nonce(k), w::NONCE, [0xa5]) => {
                let n = rand::random::<w::Key>();
                (Confirm(w::derive(&n, k)), w::frame(w::CHALLENGE, &n, key)?)
            }
            (Confirm(k), w::CONFIRM, [0xa5]) => (Clock(*k), w::frame(w::READY, &[1], key)?),
            (Clock(k) | Active(k), w::CLOCK, bytes) if bytes.len() == 8 => {
                self.stage = Active(*k);
                return Ok(None);
            }
            (Active(k), w::BATTERY, [0xa5]) => {
                (Active(*k), w::frame(w::BATTERY, &[self.levels[0], 0], key)?)
            }
            (Active(k), w::NOTIFY, bytes)
                if bytes.len() >= 7 && 7 + usize::from(bytes[6]) <= bytes.len() =>
            {
                (Active(*k), w::frame(w::NOTIFIED, &[1], key)?)
            }
            _ => return Err(invalid()),
        };
        self.stage = next;
        Ok(Some(reply))
    }
}
impl Transport for MockTransport {
    fn settle(&mut self, _: std::time::Duration) {}
    fn write(&mut self, data: &[u8]) -> Result<()> {
        check(self.queue.len() < 16)?;
        let reply = match self.model.protocol() {
            Protocol::Huawei(_) => Some(self.freebuds(data)?),
            Protocol::NtLink(_) => Some(self.buds(data)?),
            Protocol::Watch => self.watch(data)?,
            Protocol::MdrV1 | Protocol::MdrV2 => self.xm5(data)?,
            Protocol::GalaxyStandard | Protocol::GalaxyNew => Some(self.galaxy(data)?),
            Protocol::Soundcore => Some(self.soundcore(data)?),
            Protocol::EarFun | Protocol::HeyMelody | Protocol::Rcsp => self.earbuds(data)?,
            Protocol::Realme => Some(self.realme(data)?),
            Protocol::Bose => Some(self.bose(data)?),
            Protocol::Tozo | Protocol::Jbl => Some(self.gatt(data)?),
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        if let Some(bytes) = reply {
            self.queue.push_back(bytes)
        }
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        match self.next_read.take() {
            Some(MockScenario::SlowResponse) => {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            Some(scenario) => {
                self.queue.clear();
                return Err(match scenario {
                    MockScenario::Timeout => io::ErrorKind::TimedOut,
                    _ => io::ErrorKind::ConnectionReset,
                }
                .into());
            }
            None => {}
        }
        self.queue
            .pop_front()
            .ok_or(io::ErrorKind::WouldBlock.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Link, Session};
    use plugbay_core::{Command, Report};
    use plugbay_protocols::earbuds;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    // Keep the incoming burst separate from the peer's queue of solicited replies.
    struct Burst {
        peer: MockTransport,
        remaining: usize,
        request: Vec<u8>,
        drained: Arc<AtomicUsize>,
    }
    impl Transport for Burst {
        fn write(&mut self, data: &[u8]) -> Result<()> {
            self.peer.write(data)?;
            // Sony acknowledges every incoming DATA frame. An ACK must not
            // create another burst, otherwise this fixture would feed itself.
            if !matches!(
                self.peer.model.protocol(),
                Protocol::MdrV1 | Protocol::MdrV2
            ) || sony::parse(data)?.0 != sony::ACK
            {
                self.remaining = 512;
                self.request = data.to_vec();
            }
            Ok(())
        }
        fn read(&mut self) -> Result<Vec<u8>> {
            if self.remaining == 0 {
                return self.peer.read();
            }
            let frame = match self.peer.model.protocol() {
                Protocol::Huawei(_) => h::frame(0x2b36, &[(1, &[0; 7])])?,
                Protocol::NtLink(_) => vec![0x55, 0, 3, 0, 0, 0, 0, 0],
                // Peer requests and SET acknowledgements are valid packets,
                // but must not satisfy a state readback.
                Protocol::GalaxyStandard | Protocol::GalaxyNew => g::frame(g::MODE, &[1], true)?,
                Protocol::MdrV1 | Protocol::MdrV2 => sony::frame(sony::DATA, 0, &[0x24, 0, 40, 0]),
                Protocol::Soundcore => sc::frame(sc::SET, &[], false)?,
                Protocol::HeyMelody => earbuds::hey_melody(0x8106, 9, &[0])?,
                Protocol::Realme => realme::frame(0x0204, 0, &[3, 1, 1, 2])?,
                Protocol::Rcsp => earbuds::rcsp(0x80, 0xf4, &[5, 4, 0, 11, 1, 0])?,
                Protocol::EarFun => {
                    let cmd = if self.request.get(7) == Some(&0x15) {
                        0x8306
                    } else {
                        0x8315
                    };
                    earbuds::earfun(cmd, &[0, 1], true)?
                }
                Protocol::Bose => {
                    if self.request.starts_with(&[31, 3]) {
                        vec![2, 2, 3, 1, 40]
                    } else {
                        vec![31, 3, 3, 1, 1]
                    }
                }
                Protocol::Jbl => {
                    if self.request.starts_with(&[0xaa, 0x91]) {
                        vec![0xaa, 0x25, 13, 1, 0, 0, 40, 40, 0, 20, 0, 0, 0, 0, 0, 0]
                    } else {
                        vec![0xaa, 0x91, 7, 0x12, 1, 0, 2, 1, 3, 0]
                    }
                }
                Protocol::Tozo => {
                    if self.request.starts_with(&[0, 0x30]) {
                        vec![0, 2, 2, 40, 40, 80]
                    } else {
                        vec![0, 0x30, 1, 2, 2]
                    }
                }
                Protocol::Watch => match &self.peer.stage {
                    Stage::Active(key) => w::frame(w::NOTIFIED, &[1], Some(key))?,
                    _ => return self.peer.read(),
                },
                Protocol::UsbHid | Protocol::Reserved => unreachable!(),
            };
            self.remaining -= 1;
            self.drained.fetch_add(1, Ordering::Relaxed);
            Ok(frame)
        }
    }

    #[test]
    fn all_bluetooth_profiles_drain_bursts_before_each_readback() {
        assert_eq!(DeviceModel::CATALOG.len(), 77);
        for &(_, model) in DeviceModel::CATALOG {
            let drained = Arc::new(AtomicUsize::new(0));
            let link = Link::Native(Box::new(Burst {
                peer: MockTransport::new(model, [80, 80, 60]),
                remaining: 0,
                request: Vec::new(),
                drained: drained.clone(),
            }));
            let mut session = Session::new(model, link, |_| {}, None)
                .unwrap_or_else(|e| panic!("{model:?}: {e}"));
            let before = drained.load(Ordering::Relaxed);
            let report = session
                .request(Command::Battery, None)
                .unwrap_or_else(|e| panic!("{model:?}: {e}"));
            assert!(
                matches!(report, Report::Battery(b) if b.device == Some(80)),
                "{model:?}"
            );
            assert!(drained.load(Ordering::Relaxed) - before >= 512, "{model:?}");
            for op in [Command::ReadAnc, Command::ReadEq] {
                if session.driver.capabilities().supports(op) {
                    let before = drained.load(Ordering::Relaxed);
                    let report = session
                        .request(op, None)
                        .unwrap_or_else(|e| panic!("{model:?}, {op:?}: {e}"));
                    assert!(
                        drained.load(Ordering::Relaxed) - before >= 512,
                        "{model:?}, {op:?}"
                    );
                    match (op, report) {
                        (Command::ReadAnc, Report::Anc(mode)) => assert_eq!(mode, Mode::On),
                        (Command::ReadAnc, Report::Tuned(tuning)) => {
                            assert_eq!(tuning.mode(), Mode::On);
                            assert_eq!(model, DeviceModel::RedmiBuds8Pro);
                            assert_eq!(tuning, plugbay_core::NoiseTuning::Anc(14));
                        }
                        (Command::ReadEq, Report::Eq(preset)) => assert_eq!(
                            preset,
                            if model.listening_modes() {
                                Equalizer::Dirac
                            } else {
                                Equalizer::Default
                            }
                        ),
                        result => panic!("{model:?}: {result:?}"),
                    }
                }
            }
        }
    }
}
