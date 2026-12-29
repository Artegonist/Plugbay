//! Device-side protocol peers. No access to the host snapshot or Bluetooth APIs.
use plugbay_core::{DeviceModel, Equalizer, NoiseControlMode as Mode};
use plugbay_protocols::{
    Result, Transport, check, cmf_watch as w, drivers::*, huawei_freebuds as h, invalid,
    nothing_cmf_buds as c, sony,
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
    preset: Equalizer,
    stage: Stage,
    queue: VecDeque<Vec<u8>>,
    sony_seq: u8,
    next_read: Option<MockScenario>,
}
impl MockTransport {
    pub fn new(model: DeviceModel, levels: [u8; 3]) -> Self {
        Self {
            model,
            levels,
            mode: Mode::On,
            preset: if model == DeviceModel::CmfBuds2Pro {
                Equalizer::Dirac
            } else {
                Equalizer::Default
            },
            stage: Stage::Idle,
            queue: VecDeque::new(),
            sony_seq: 0,
            next_read: None,
        }
    }
    pub fn simulate_next_read(&mut self, scenario: MockScenario) {
        self.next_read = Some(scenario);
    }
    pub fn set_level(&mut self, index: usize, level: u8) -> Result<()> {
        check(
            level <= 100
                && (index == 0
                    || !matches!(self.model, DeviceModel::CmfWatch2Pro | DeviceModel::SonyXm5)),
        )?;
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
            h::BATTERY => h::frame(
                p.cmd,
                &[(1, &self.levels[..1]), (2, &self.levels), (3, &[0; 3])],
            ),
            h::ANC => h::frame(p.cmd, &[(1, &[0, huawei_mode(self.mode)])]),
            h::EQ => h::frame(p.cmd, &[(2, &[eq_code(self.preset)? + 1])]),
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
                self.preset = eq(id.wrapping_sub(1))?;
                h::frame(p.cmd, &[])
            }
            _ => Err(invalid()),
        }
    }
    fn buds(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let codec = c::Profile::Modbus;
        let (cmd, seq, payload) = codec.parse(data)?;
        let tuning = if self.model == DeviceModel::CmfBuds2Pro {
            c::Tuning::Cmf
        } else {
            c::Tuning::Nothing
        };
        let (read_eq, set_eq) = tuning.commands();
        let [l, r, b] = self.levels;
        let reply = match (cmd, payload) {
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
    fn watch(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>> {
        if data == w::SHELL {
            use std::fmt::Write;
            let seed = rand::random::<w::Key>();
            let mut line = String::from("GETSECRET:");
            for b in seed {
                write!(line, "{b:02x}").unwrap();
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
    fn write(&mut self, data: &[u8]) -> Result<()> {
        check(self.queue.len() < 16)?;
        let reply = match self.model {
            DeviceModel::HuaweiFreeBuds5i => Some(self.freebuds(data)?),
            DeviceModel::CmfBuds2Pro
            | DeviceModel::NothingEar2
            | DeviceModel::NothingEarA
            | DeviceModel::NothingEar2024 => Some(self.buds(data)?),
            DeviceModel::CmfWatch2Pro => self.watch(data)?,
            DeviceModel::SonyXm5 => self.xm5(data)?,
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
