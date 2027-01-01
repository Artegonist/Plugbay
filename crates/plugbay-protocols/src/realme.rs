//! realme Link / TL RFCOMM, scoped to Buds Air8 Pro (product 066C12).
//! Protocol sources and firmware limits: docs/realme.md. No OS or audio negotiation here.
use crate::{DeviceDriver, Result, Transport, check, drivers::Replies, invalid, percent};
use plugbay_core::{
    AudioCodec, BatteryInfo, BatteryStatus, CodecInfo, Command, ComponentStatus,
    DeviceCapabilities, DeviceModel, EarbudSide, NoiseControlMode as Mode, Report, TapAction,
    TapBinding, TapGesture,
};
use std::io::{self, ErrorKind};

pub const SERVICE: u128 = 0x0000079a_d102_11e1_9b23_00025b00a5a5;
pub const INFO: u16 = 0x0100;
pub const PRODUCT: u16 = 0x0103;
pub const BATTERY: u16 = 0x0106;
pub const TAPS: u16 = 0x0108;
pub const ANC: u16 = 0x010c;
pub const SWITCHES: u16 = 0x010d;
pub const CODEC: u16 = 0x0114;
pub const CODECS: u16 = 0x0123;
pub const SET_TAP: u16 = 0x0401;
pub const SET_SWITCH: u16 = 0x0403;
pub const SET_ANC: u16 = 0x0404;
pub const SET_CODEC: u16 = 0x041a;
pub const GAME_MODE: u8 = 6;
/// Functions understood by realme Link's key-table query, count first.
pub const TAP_QUERY: [u8; 15] = [14, 1, 3, 4, 5, 6, 11, 12, 8, 13, 17, 31, 26, 27, 0];
const MAX_BODY: usize = 4096;

fn unsupported() -> io::Error {
    ErrorKind::Unsupported.into()
}

/// Header end and body length. Both RFCOMM fragmentation and LEB128 are bounded.
fn header(bytes: &[u8]) -> Result<Option<(usize, usize)>> {
    check(bytes.is_empty() || bytes[0] == 0xaa)?;
    let mut length = 0usize;
    for i in 0..3 {
        let Some(&b) = bytes.get(i + 1) else {
            return Ok(None);
        };
        length |= usize::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            check((2..=MAX_BODY).contains(&length) && (i == 0 || b != 0))?;
            return Ok(Some((i + 2, length)));
        }
    }
    Err(invalid())
}

/// Total wire-frame length, available as soon as the variable header is complete.
pub fn frame_size(bytes: &[u8]) -> Result<Option<usize>> {
    Ok(header(bytes)?.map(|(head, size)| head + size))
}

pub fn frame(cmd: u16, seq: u8, payload: &[u8]) -> Result<Vec<u8>> {
    check(payload.len() <= MAX_BODY - 7)?;
    let mut out = vec![0xaa];
    let mut length = 7 + payload.len();
    loop {
        let byte = (length & 0x7f) as u8;
        length >>= 7;
        out.push(byte | if length > 0 { 0x80 } else { 0 });
        if length == 0 {
            break;
        }
    }
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&cmd.to_le_bytes());
    out.push(seq);
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub cmd: u16,
    pub seq: u8,
    pub payload: Vec<u8>,
}
fn message(bytes: &[u8]) -> Result<Packet> {
    let [lo, hi, seq, nlo, nhi, payload @ ..] = bytes else {
        return Err(invalid());
    };
    let cmd = u16::from_le_bytes([*lo, *hi]);
    let declared = usize::from(u16::from_le_bytes([*nlo, *nhi]));
    // Air8 Pro firmware undercounts PayLen by one on these two replies.
    // The outer length is authoritative, and the typed parsers still require exact shapes.
    check(
        declared == payload.len()
            || (matches!(cmd, 0x8114 | 0x8123) && declared + 1 == payload.len()),
    )?;
    Ok(Packet {
        cmd,
        seq: *seq,
        payload: payload.to_vec(),
    })
}

/// Joins protocol slices after the host has separated complete RFCOMM frames.
#[derive(Default)]
pub struct Decoder {
    partial: Option<(u8, Vec<u8>)>,
}
impl Decoder {
    pub fn decode(&mut self, raw: &[u8]) -> Result<Option<Packet>> {
        let result = self.accept(raw);
        if result.is_err() {
            self.partial = None;
        }
        result
    }
    fn accept(&mut self, raw: &[u8]) -> Result<Option<Packet>> {
        let (head, length) = header(raw)?.ok_or_else(invalid)?;
        check(raw.len() == head + length)?;
        let [kind, 0, data @ ..] = &raw[head..] else {
            return Err(invalid());
        };
        match kind {
            // A whole notification may arrive between slices of a solicited reply.
            0 | 8 => message(data).map(Some),
            1 => {
                let [0, first @ ..] = data else {
                    return Err(invalid());
                };
                check(!first.is_empty())?;
                self.partial = Some((1, first.to_vec()));
                Ok(None)
            }
            2 | 3 => {
                let [seq, tail @ ..] = data else {
                    return Err(invalid());
                };
                let (expected, all) = self.partial.as_mut().ok_or_else(invalid)?;
                check(
                    *seq == *expected && !tail.is_empty() && all.len() + tail.len() <= MAX_BODY - 2,
                )?;
                all.extend_from_slice(tail);
                if *kind == 3 {
                    message(&self.partial.take().ok_or_else(invalid)?.1).map(Some)
                } else {
                    *expected = expected.checked_add(1).ok_or_else(invalid)?;
                    Ok(None)
                }
            }
            _ => Err(unsupported()),
        }
    }
}

/// Successful GET data, after removing the status byte. Zero without charging is
/// unknown on TL firmware; it must not erase a saved cell. Charging confirms a live zero.
pub fn battery(payload: &[u8]) -> Result<BatteryInfo> {
    let (&count, pairs) = payload.split_first().ok_or_else(invalid)?;
    check(count > 0 && pairs.len() == usize::from(count) * 2)?;
    let mut values = [None; 3];
    let mut states = [ComponentStatus {
        active: Some(false),
        ..Default::default()
    }; 3];
    let mut seen = [false; 3];
    for &[id, raw] in pairs.as_chunks::<2>().0 {
        if !(1..=3).contains(&id) {
            continue;
        }
        let i = usize::from(id - 1);
        check(!seen[i])?;
        seen[i] = true;
        let charging = raw & 0x80 != 0;
        let level = percent(raw & 0x7f).filter(|v| *v != 0 || charging);
        values[i] = level;
        states[i] = ComponentStatus {
            active: Some(level.is_some()),
            charging: level.map(|_| charging),
            stale: false,
        };
    }
    let [left, right, case] = values;
    Ok(BatteryInfo {
        device: left.into_iter().chain(right).min(),
        left,
        right,
        case,
        status: BatteryStatus {
            left: states[0],
            right: states[1],
            case: states[2],
            ..Default::default()
        },
    })
}

pub fn anc_value(mode: Mode) -> u8 {
    match mode {
        Mode::Off => 1,
        Mode::Transparency => 2,
        Mode::On => 8,
    }
}
pub fn anc(payload: &[u8]) -> Result<Mode> {
    let [1, 1, mask @ ..] = payload else {
        return Err(invalid());
    };
    check((1..=4).contains(&mask.len()))?;
    let value = mask
        .iter()
        .rev()
        .fold(0u32, |n, &b| (n << 8) | u32::from(b));
    match value {
        1 => Ok(Mode::Off),
        2 => Ok(Mode::Transparency),
        4 | 8 | 16 | 32 => Ok(Mode::On),
        _ => Err(unsupported()),
    }
}
pub fn game_mode(payload: &[u8]) -> Result<bool> {
    let (&count, pairs) = payload.split_first().ok_or_else(invalid)?;
    check(pairs.len() == usize::from(count) * 2)?;
    let mut value = None;
    for &[id, raw] in pairs.as_chunks::<2>().0 {
        if id == GAME_MODE {
            check(value.is_none() && raw <= 1)?;
            value = Some(raw == 1);
        }
    }
    value.ok_or_else(invalid)
}

pub fn codec_value(codec: AudioCodec) -> u8 {
    match codec {
        AudioCodec::Sbc => 1,
        AudioCodec::Aac => 2,
        AudioCodec::LhdcV5 => 8,
    }
}
pub fn codec(payload: &[u8]) -> Result<AudioCodec> {
    // Air8 Pro returns a second Hi-Res byte (AAC: 02 00); older TL replies omit it.
    let payload = match payload {
        [value, 0..=1] => std::slice::from_ref(value),
        other => other,
    };
    match payload {
        [1] => Ok(AudioCodec::Sbc),
        [2] => Ok(AudioCodec::Aac),
        [8] => Ok(AudioCodec::LhdcV5),
        [_] => Err(unsupported()),
        _ => Err(invalid()),
    }
}
pub fn codecs(payload: &[u8]) -> Result<Vec<AudioCodec>> {
    let [lo, hi] = payload else {
        return Err(invalid());
    };
    let mask = u16::from_le_bytes([*lo, *hi]);
    // Intersect firmware's mask with the Air8 Pro's documented codec set.
    let offered: Vec<_> = [AudioCodec::Sbc, AudioCodec::Aac, AudioCodec::LhdcV5]
        .into_iter()
        .filter(|c| mask & (1 << (codec_value(*c) - 1)) != 0)
        .collect();
    if offered.is_empty() {
        return Err(unsupported());
    }
    Ok(offered)
}

fn tap_action(value: u8) -> Result<TapAction> {
    match value {
        0 => Ok(TapAction::Disabled),
        1 => Ok(TapAction::PlayPause),
        3 | 4 => Ok(TapAction::VoiceAssistant),
        5 => Ok(TapAction::PreviousTrack),
        6 => Ok(TapAction::NextTrack),
        17 => Ok(TapAction::GameMode),
        _ => Err(unsupported()),
    }
}
pub fn tap_payload(binding: TapBinding) -> Result<[u8; 5]> {
    use TapAction::*;
    // Air8 Pro: double 581, triple 8801 in realme Link's option masks.
    let allowed = DeviceModel::RealmeBudsAir8Pro
        .tap_actions(binding.gesture)
        .contains(&binding.action);
    if !allowed {
        return Err(unsupported());
    }
    Ok([
        1,
        match binding.side {
            EarbudSide::Left => 1,
            EarbudSide::Right => 2,
        },
        1,
        match binding.gesture {
            TapGesture::Double => 2,
            TapGesture::Triple => 3,
        },
        match binding.action {
            Disabled => 0,
            PlayPause => 1,
            VoiceAssistant => 3,
            PreviousTrack => 5,
            NextTrack => 6,
            GameMode => 17,
        },
    ])
}
pub fn tap_bindings(payload: &[u8]) -> Result<Vec<TapBinding>> {
    let (&count, entries) = payload.split_first().ok_or_else(invalid)?;
    check(count > 0 && entries.len() == usize::from(count) * 4)?;
    let mut out: Vec<TapBinding> = Vec::new();
    for &[side, button, gesture, action] in entries.as_chunks::<4>().0 {
        // Preserve other button groups and fixed single/hold slots by never writing them.
        if button != 1 || !(1..=2).contains(&side) || !matches!(gesture, 2 | 3) {
            continue;
        }
        let binding = TapBinding {
            side: if side == 1 {
                EarbudSide::Left
            } else {
                EarbudSide::Right
            },
            gesture: if gesture == 2 {
                TapGesture::Double
            } else {
                TapGesture::Triple
            },
            action: tap_action(action)?,
        };
        check(
            !out.iter()
                .any(|b| b.side == binding.side && b.gesture == binding.gesture),
        )?;
        out.push(binding);
    }
    Ok(out)
}

pub struct Buds {
    seq: u8,
    caps: DeviceCapabilities,
    decoder: Decoder,
}
impl Buds {
    /// Read only the TL product identity, after verifying the advertised vendor service.
    pub fn identify(link: &mut dyn Transport) -> Result<Option<DeviceModel>> {
        Ok((Self::product_id(link)? == 0x066c12).then_some(DeviceModel::RealmeBudsAir8Pro))
    }
    pub fn product_id(link: &mut dyn Transport) -> Result<u32> {
        let mut query = Self {
            seq: 0,
            caps: DeviceCapabilities::default(),
            decoder: Decoder::default(),
        };
        let payload = query.exchange(link, PRODUCT, &[])?;
        let [a, b, c] = payload.as_slice() else {
            return Err(invalid());
        };
        Ok(u32::from_le_bytes([*a, *b, *c, 0]))
    }
    pub fn open(model: DeviceModel, link: &mut dyn Transport) -> Result<Self> {
        if model != DeviceModel::RealmeBudsAir8Pro {
            return Err(unsupported());
        }
        let mut buds = Self {
            seq: 0,
            caps: DeviceCapabilities::default(),
            decoder: Decoder::default(),
        };
        let bitmap = buds.exchange(link, INFO, &[])?;
        check(!bitmap.is_empty() && bitmap.len() <= 32)?;
        let bit = |i: usize| bitmap.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0);
        buds.caps = DeviceCapabilities {
            battery: true,
            anc: bit(8),
            low_latency: bit(7),
            codec: bit(17) && bit(37),
            tap_bindings: bit(3),
            ..Default::default()
        };
        Ok(buds)
    }
    fn exchange(&mut self, link: &mut dyn Transport, cmd: u16, data: &[u8]) -> Result<Vec<u8>> {
        self.seq = if self.seq >= 0xbf { 1 } else { self.seq + 1 };
        let replies = Replies::new(link);
        let outgoing = frame(cmd, self.seq, data)?;
        let trace = std::env::var_os("PLUGBAY_REALME_TRACE").is_some_and(|v| v == "1");
        if trace {
            eprintln!("realme TX {outgoing:02x?}");
        }
        link.write(&outgoing)?;
        loop {
            let raw = replies.read(link)?;
            if trace {
                eprintln!("realme RX {raw:02x?}");
            }
            let Some(packet) = self.decoder.decode(&raw)? else {
                continue;
            };
            if packet.cmd != cmd | 0x8000 || packet.seq != self.seq {
                continue;
            }
            let (&status, payload) = packet.payload.split_first().ok_or_else(invalid)?;
            if status != 0 {
                return Err(io::Error::new(
                    if status == 1 {
                        ErrorKind::Unsupported
                    } else {
                        ErrorKind::ConnectionRefused
                    },
                    if cmd == SET_ANC && status == 0x0e {
                        "realme: наденьте наушники для переключения ANC (статус 0e)".into()
                    } else {
                        format!("realme: команда {cmd:04x}, статус {status:02x}")
                    },
                ));
            }
            return Ok(payload.to_vec());
        }
    }
    fn set(&mut self, link: &mut dyn Transport, cmd: u16, data: &[u8]) -> Result<()> {
        check(self.exchange(link, cmd, data)?.is_empty())
    }
    fn read_codec(&mut self, link: &mut dyn Transport) -> Result<CodecInfo> {
        let available = codecs(&self.exchange(link, CODECS, &[])?)?;
        let current = codec(&self.exchange(link, CODEC, &[])?)?;
        Ok(CodecInfo { current, available })
    }
}
impl DeviceDriver for Buds {
    fn capabilities(&self) -> DeviceCapabilities {
        self.caps
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        if !self.caps.supports(op) {
            return Err(unsupported());
        }
        match op {
            Command::Battery => battery(&self.exchange(link, BATTERY, &[])?).map(Report::Battery),
            Command::ReadAnc | Command::Anc(_) => {
                if let Command::Anc(mode) = op {
                    self.set(link, SET_ANC, &[1, 1, anc_value(mode)])?;
                }
                anc(&self.exchange(link, ANC, &[1, 1])?).map(Report::Anc)
            }
            Command::ReadLatency | Command::Latency(_) => {
                if let Command::Latency(enabled) = op {
                    self.set(link, SET_SWITCH, &[GAME_MODE, u8::from(enabled)])?;
                }
                game_mode(&self.exchange(link, SWITCHES, &[1, GAME_MODE])?).map(Report::Latency)
            }
            Command::ReadCodec => self.read_codec(link).map(Report::Codec),
            Command::Codec(selected) => {
                let current = self.read_codec(link)?;
                if !current.available.contains(&selected) {
                    return Err(unsupported());
                }
                if current.current == selected {
                    return Ok(Report::Codec(current));
                }
                self.set(
                    link,
                    SET_CODEC,
                    &[
                        codec_value(selected),
                        u8::from(selected == AudioCodec::LhdcV5),
                        0,
                    ],
                )?;
                // Codec writes reboot the buds. Never invent a readback or replay the write.
                Ok(Report::CodecPending(selected))
            }
            Command::ReadTapBindings | Command::TapBinding(_) => {
                if let Command::TapBinding(binding) = op {
                    self.set(link, SET_TAP, &tap_payload(binding)?)?;
                }
                let bindings = tap_bindings(&self.exchange(link, TAPS, &TAP_QUERY)?)?;
                if let Command::TapBinding(binding) = op
                    && !bindings.contains(&binding)
                {
                    return Err(ErrorKind::ConnectionRefused.into());
                }
                Ok(Report::TapBindings(bindings))
            }
            _ => Err(unsupported()),
        }
    }
}

#[cfg(test)]
mod tests;
