use super::*;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|v| u8::from_str_radix(v, 16).unwrap())
        .collect()
}

#[test]
fn published_wire_vectors_and_air8_pro_control_payloads() {
    // Protocol vectors from realme-buds-desktop/proto.rs; controls below are synthetic.
    assert_eq!(
        frame(BATTERY, 255, &[]).unwrap(),
        hex("aa 07 00 00 06 01 ff 00 00")
    );
    assert_eq!(
        frame(SET_ANC, 5, &[1, 1, 8]).unwrap(),
        hex("aa 0a 00 00 04 04 05 03 00 01 01 08")
    );
    assert_eq!(
        frame(SET_CODEC, 7, &[8, 1, 0]).unwrap(),
        hex("aa 0a 00 00 1a 04 07 03 00 08 01 00")
    );
    assert_eq!(
        frame(SET_CODEC, 8, &[2, 0, 0]).unwrap(),
        hex("aa 0a 00 00 1a 04 08 03 00 02 00 00")
    );
    let binding = TapBinding {
        side: EarbudSide::Left,
        gesture: TapGesture::Double,
        action: TapAction::NextTrack,
    };
    assert_eq!(
        frame(SET_TAP, 9, &tap_payload(binding).unwrap()).unwrap(),
        hex("aa 0c 00 00 01 04 09 05 00 01 01 01 02 06")
    );
    let raw = hex("aa 0f 00 00 06 81 01 08 00 00 03 01 64 02 d0 03 ff");
    let packet = Decoder::default().decode(&raw).unwrap().unwrap();
    assert_eq!((packet.cmd, packet.seq), (0x8106, 1));
    let b = battery(&packet.payload[1..]).unwrap();
    assert_eq!(
        (b.left, b.right, b.case, b.device),
        (Some(100), Some(80), None, Some(80))
    );
    assert_eq!(b.status.right.charging, Some(true));
    assert_eq!(b.status.case.active, Some(false));
}

#[test]
fn leb128_lengths_and_malformed_frames_are_bounded() {
    for n in [0, 1, 120, 121, 124, 250, 660, MAX_BODY - 7] {
        let payload = vec![0x5a; n];
        let raw = frame(0x8108, 3, &payload).unwrap();
        let packet = Decoder::default().decode(&raw).unwrap().unwrap();
        assert_eq!(packet.payload, payload);
        assert_eq!(frame_size(&raw).unwrap(), Some(raw.len()));
        for end in 0..raw.len() {
            assert!(
                Decoder::default().decode(&raw[..end]).is_err(),
                "n={n}, prefix={end}"
            );
        }
        let mut extra = raw;
        extra.push(0);
        assert!(Decoder::default().decode(&extra).is_err());
    }
    assert_eq!(
        &frame(SET_TAP, 3, &[0; 124]).unwrap()[..3],
        &[0xaa, 0x83, 1]
    );
    assert!(frame(BATTERY, 0, &[0; MAX_BODY - 6]).is_err());
    for raw in [
        hex("00"),
        hex("aa 00"),
        hex("aa 01"),
        hex("aa 80 80 80"),
        hex("aa 81 20"),
        hex("aa 87 00"),
    ] {
        assert!(frame_size(&raw).is_err(), "{raw:x?}");
    }
    assert_eq!(frame_size(&[]).unwrap(), None);
    assert_eq!(frame_size(&[0xaa, 0x83]).unwrap(), None);
    let mut raw = frame(BATTERY, 1, &[]).unwrap();
    raw[3] = 1;
    assert!(Decoder::default().decode(&raw).is_err());
}

#[test]
fn only_documented_codec_replies_tolerate_the_paylen_undercount() {
    for (cmd, data) in [(0x8114, vec![0, 8]), (0x8123, vec![0, 0x83, 0])] {
        let mut raw = frame(cmd, 1, &data).unwrap();
        raw[7] -= 1;
        assert_eq!(
            Decoder::default().decode(&raw).unwrap().unwrap().payload,
            data
        );
        raw[7] -= 1;
        assert!(Decoder::default().decode(&raw).is_err());
    }
    let mut raw = frame(0x8106, 1, &[0, 1, 1, 80]).unwrap();
    raw[7] -= 1;
    assert!(Decoder::default().decode(&raw).is_err());
}

fn slice(kind: u8, seq: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() < 125);
    [&[0xaa, (3 + data.len()) as u8, kind, 0, seq][..], data].concat()
}
#[test]
fn protocol_slices_validate_order_and_recover_after_an_error() {
    let raw = hex("aa 0d 00 00 08 81 02 06 00 00 01 02 01 03 11");
    let mut decoder = Decoder::default();
    assert_eq!(decoder.decode(&slice(1, 0, &raw[4..7])).unwrap(), None);
    let notice = frame(0x0204, 0, &[3, 1, 1, 2]).unwrap();
    assert_eq!(decoder.decode(&notice).unwrap().unwrap().cmd, 0x0204);
    assert_eq!(decoder.decode(&slice(2, 1, &raw[7..10])).unwrap(), None);
    let result = decoder.decode(&slice(3, 2, &raw[10..])).unwrap().unwrap();
    assert_eq!(result, Decoder::default().decode(&raw).unwrap().unwrap());
    assert!(decoder.decode(&slice(3, 2, &raw[10..])).is_err());
    decoder.decode(&slice(1, 0, &raw[4..7])).unwrap();
    assert!(decoder.decode(&slice(3, 3, &raw[7..])).is_err());
    assert!(decoder.decode(&slice(3, 1, &raw[7..])).is_err());
    assert!(decoder.decode(&slice(1, 1, &raw[4..])).is_err());
    assert!(decoder.decode(&slice(1, 0, &[])).is_err());
    assert!(decoder.decode(&raw).unwrap().is_some());
    // Bounded accumulated message, including many valid-size middle slices.
    decoder.decode(&slice(1, 0, &[0; 120])).unwrap();
    for i in 1..34 {
        decoder.decode(&slice(2, i, &[0; 120])).unwrap();
    }
    assert!(decoder.decode(&slice(2, 34, &[0; 120])).is_err());
    let mut flagged = raw;
    flagged[2] = 8;
    assert!(decoder.decode(&flagged).unwrap().is_some());
}

#[test]
fn missing_unknown_and_zero_cells_do_not_erase_saved_battery() {
    let mut b = BatteryInfo::default();
    b.merge(battery(&[3, 1, 80, 2, 70, 3, 60]).unwrap());
    b.merge(battery(&[3, 1, 79, 2, 0xff, 3, 0]).unwrap());
    assert_eq!((b.left, b.right, b.case), (Some(79), Some(70), Some(60)));
    assert!(b.status.right.stale && b.status.case.stale);
    b.merge(battery(&[1, 2, 69]).unwrap());
    assert!(b.status.left.stale && !b.status.right.stale);
    for level in [5, 4, 3, 2, 1] {
        let b = battery(&[1, 1, level]).unwrap();
        assert_eq!(b.left, Some(level));
    }
    b.merge(battery(&[1, 1, 0x80]).unwrap());
    assert_eq!(b.left, Some(0));
    assert_eq!(b.status.left.charging, Some(true));
    assert!(!b.status.left.stale);
    let missing = battery(&[2, 1, 101, 255, 80]).unwrap();
    assert!(!missing.has_levels());
    for payload in [
        &[][..],
        &[0],
        &[1, 1],
        &[1, 1, 50, 2, 60],
        &[2, 1, 50, 1, 60],
    ] {
        assert!(battery(payload).is_err(), "{payload:?}");
    }
}

#[test]
fn realme_modes_are_distinct_from_heymelody_modes_and_hold_masks() {
    for (value, mode) in [
        (1, Mode::Off),
        (2, Mode::Transparency),
        (4, Mode::On),
        (8, Mode::On),
        (16, Mode::On),
        (32, Mode::On),
    ] {
        assert_eq!(anc(&[1, 1, value]).unwrap(), mode);
        assert_eq!(anc(&[1, 1, value, 0]).unwrap(), mode);
    }
    assert_eq!(
        [
            anc_value(Mode::Off),
            anc_value(Mode::Transparency),
            anc_value(Mode::On)
        ],
        [1, 2, 8]
    );
    for p in [
        &[][..],
        &[1, 1],
        &[2, 1, 11],
        &[4, 1, 16],
        &[1, 1, 3],
        &[1, 1, 0, 1],
    ] {
        assert!(anc(p).is_err());
    }
    assert!(!game_mode(&[1, 6, 0]).unwrap());
    assert!(game_mode(&[2, 0x18, 0, 6, 1]).unwrap());
    for p in [
        &[][..],
        &[0],
        &[1, 6, 2],
        &[1, 0x18, 1],
        &[2, 6, 0, 6, 1],
        &[2, 6, 1],
    ] {
        assert!(game_mode(p).is_err());
    }
}

#[test]
fn codec_mask_and_tap_tables_are_model_scoped() {
    assert_eq!(
        codecs(&[0x83, 0]).unwrap(),
        [AudioCodec::Sbc, AudioCodec::Aac, AudioCodec::LhdcV5]
    );
    assert_eq!(
        codecs(&[0x86, 1]).unwrap(),
        [AudioCodec::Aac, AudioCodec::LhdcV5]
    );
    assert!(codecs(&[4, 0]).is_err()); // LDAC is not an Air8 Pro codec.
    assert!(codecs(&[0x83]).is_err());
    for c in [AudioCodec::Sbc, AudioCodec::Aac, AudioCodec::LhdcV5] {
        assert_eq!(codec(&[codec_value(c)]).unwrap(), c);
        for hires in [0, 1] {
            assert_eq!(codec(&[codec_value(c), hires]).unwrap(), c);
        }
    }
    for p in [&[][..], &[3], &[7], &[8, 2], &[2, 0, 0]] {
        assert!(codec(p).is_err());
    }
    let bindings = tap_bindings(&[4, 1, 1, 2, 1, 2, 1, 3, 17, 1, 6, 2, 29, 2, 1, 4, 8]).unwrap();
    assert_eq!(
        bindings,
        [
            TapBinding {
                side: EarbudSide::Left,
                gesture: TapGesture::Double,
                action: TapAction::PlayPause
            },
            TapBinding {
                side: EarbudSide::Right,
                gesture: TapGesture::Triple,
                action: TapAction::GameMode
            },
        ]
    );
    assert_eq!(
        tap_bindings(&[1, 1, 1, 2, 4]).unwrap()[0].action,
        TapAction::VoiceAssistant
    );
    for p in [&[][..], &[0], &[1, 1, 1, 2], &[2, 1, 1, 2, 0, 1, 1, 2, 1]] {
        assert!(tap_bindings(p).is_err());
    }
    assert!(tap_bindings(&[1, 1, 1, 2, 0xfe]).is_err());
    for (gesture, action) in [
        (TapGesture::Double, TapAction::GameMode),
        (TapGesture::Triple, TapAction::PlayPause),
    ] {
        assert!(
            tap_payload(TapBinding {
                side: EarbudSide::Left,
                gesture,
                action
            })
            .is_err()
        );
    }
}

#[test]
fn live_air8_codec_replies_keep_the_hires_byte_and_undercounted_length() {
    let current = hex("aa 0a 00 00 14 81 06 02 00 00 02 00");
    let packet = Decoder::default().decode(&current).unwrap().unwrap();
    assert_eq!(codec(&packet.payload[1..]).unwrap(), AudioCodec::Aac);
    let offered = hex("aa 0a 00 00 23 81 05 02 00 00 83 00");
    let packet = Decoder::default().decode(&offered).unwrap().unwrap();
    assert_eq!(
        codecs(&packet.payload[1..]).unwrap(),
        [AudioCodec::Sbc, AudioCodec::Aac, AudioCodec::LhdcV5]
    );
}

#[test]
fn renamed_device_requires_exact_product_identity_before_model_controls() {
    for (payload, expected) in [
        (vec![0, 0x12, 0x6c, 6], Some(DeviceModel::RealmeBudsAir8Pro)),
        (vec![0, 0x12, 0x4c, 6], None),
    ] {
        let mut link = Script::new(vec![]);
        link.steps = [(PRODUCT, vec![], payload)].into();
        assert_eq!(Buds::identify(&mut link).unwrap(), expected);
        link.done();
    }
}

type Step = (u16, Vec<u8>, Vec<u8>);
struct Script {
    steps: VecDeque<Step>,
    incoming: VecDeque<Vec<u8>>,
    seq: u8,
}
impl Script {
    fn new(steps: Vec<Step>) -> Self {
        let mut all = VecDeque::from([(INFO, vec![], vec![0, 0x8a, 1, 2, 0, 0x20])]);
        all.extend(steps);
        Self {
            steps: all,
            incoming: VecDeque::new(),
            seq: 0,
        }
    }
    fn done(&self) {
        assert!(self.steps.is_empty() && self.incoming.is_empty());
    }
}
impl Transport for Script {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.seq = if self.seq >= 0xbf { 1 } else { self.seq + 1 };
        let (cmd, request, reply) = self.steps.pop_front().expect("unexpected wire write");
        assert_eq!(bytes, frame(cmd, self.seq, &request).unwrap());
        // Unsolicited pushes and an old, refused reply must not satisfy this exchange.
        self.incoming
            .push_back(frame(0x0204, self.seq, &[3, 2, 1, 11]).unwrap());
        self.incoming
            .push_back(frame(cmd | 0x8000, self.seq.wrapping_add(1), &[2]).unwrap());
        self.incoming
            .push_back(frame(cmd | 0x8000, self.seq, &reply).unwrap());
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        self.incoming.pop_front().ok_or(ErrorKind::TimedOut.into())
    }
}
fn open(link: &mut Script) -> Buds {
    Buds::open(DeviceModel::RealmeBudsAir8Pro, link).unwrap()
}

#[test]
fn handshake_is_read_only_and_limits_advertised_controls() {
    let mut link = Script::new(vec![]);
    assert!(Buds::open(DeviceModel::OppoEncoAir3Pro, &mut link).is_err());
    link.steps[0].2 = vec![0, 0];
    let mut driver = open(&mut link);
    assert!(driver.capabilities().battery);
    assert!(!driver.capabilities().anc);
    for op in [
        Command::ReadAnc,
        Command::ReadCodec,
        Command::ReadTapBindings,
        Command::Latency(true),
    ] {
        assert_eq!(
            driver.execute(&mut link, op).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
    link.done();
}

#[test]
fn driver_reads_all_noise_modes_back_and_correlates_replies() {
    let mut steps = vec![(BATTERY, vec![], vec![0, 3, 1, 80, 2, 70, 3, 60])];
    for value in [1, 2, 8] {
        steps.push((SET_ANC, vec![1, 1, value], vec![0]));
        steps.push((ANC, vec![1, 1], vec![0, 1, 1, value]));
    }
    let mut link = Script::new(steps);
    let mut driver = open(&mut link);
    assert!(
        matches!(driver.execute(&mut link, Command::Battery).unwrap(), Report::Battery(b) if b.device == Some(70))
    );
    for mode in [Mode::Off, Mode::Transparency, Mode::On] {
        assert_eq!(
            driver.execute(&mut link, Command::Anc(mode)).unwrap(),
            Report::Anc(mode)
        );
    }
    link.done();
}

#[test]
fn game_mode_publishes_the_readback_and_not_the_set_value() {
    let mut link = Script::new(vec![
        (SET_SWITCH, vec![6, 1], vec![0]),
        (SWITCHES, vec![1, 6], vec![0, 1, 6, 0]),
    ]);
    let mut driver = open(&mut link);
    assert_eq!(
        driver.execute(&mut link, Command::Latency(true)).unwrap(),
        Report::Latency(false)
    );
    link.done();
}

#[test]
fn codec_selection_requires_offered_codec_and_stops_after_restart_ack() {
    let mut link = Script::new(vec![
        (CODECS, vec![], vec![0, 0x83, 0]),
        (CODEC, vec![], vec![0, 2]),
        (SET_CODEC, vec![8, 1, 0], vec![0]),
    ]);
    let mut driver = open(&mut link);
    assert_eq!(
        driver
            .execute(&mut link, Command::Codec(AudioCodec::LhdcV5))
            .unwrap(),
        Report::CodecPending(AudioCodec::LhdcV5)
    );
    link.done();
    let mut link = Script::new(vec![
        (CODECS, vec![], vec![0, 2, 0]),
        (CODEC, vec![], vec![0, 2]),
    ]);
    let mut driver = open(&mut link);
    assert_eq!(
        driver
            .execute(&mut link, Command::Codec(AudioCodec::LhdcV5))
            .unwrap_err()
            .kind(),
        ErrorKind::Unsupported
    );
    link.done();
    let mut link = Script::new(vec![
        (CODECS, vec![], vec![0, 2, 0]),
        (CODEC, vec![], vec![0, 2]),
    ]);
    let mut driver = open(&mut link);
    assert!(
        matches!(driver.execute(&mut link, Command::Codec(AudioCodec::Aac)).unwrap(), Report::Codec(c) if c.current == AudioCodec::Aac)
    );
    link.done();
}

#[test]
fn tap_write_changes_one_slot_and_requires_matching_readback() {
    let binding = TapBinding {
        side: EarbudSide::Right,
        gesture: TapGesture::Triple,
        action: TapAction::GameMode,
    };
    for (actual, accepted) in [(17, true), (6, false)] {
        let mut link = Script::new(vec![
            (SET_TAP, vec![1, 2, 1, 3, 17], vec![0]),
            (
                TAPS,
                TAP_QUERY.to_vec(),
                vec![0, 2, 1, 1, 2, 1, 2, 1, 3, actual],
            ),
        ]);
        let mut driver = open(&mut link);
        let result = driver.execute(&mut link, Command::TapBinding(binding));
        if accepted {
            assert!(matches!(result.unwrap(), Report::TapBindings(v) if v.contains(&binding)));
        } else {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::ConnectionRefused);
        }
        link.done();
    }
    let mut link = Script::new(vec![]);
    let mut driver = open(&mut link);
    let invalid = TapBinding {
        gesture: TapGesture::Double,
        ..binding
    };
    assert_eq!(
        driver
            .execute(&mut link, Command::TapBinding(invalid))
            .unwrap_err()
            .kind(),
        ErrorKind::Unsupported
    );
    link.done();
}

#[test]
fn refused_and_malformed_acks_never_trigger_a_readback() {
    for (ack, kind) in [
        (vec![1], ErrorKind::Unsupported),
        (vec![2], ErrorKind::ConnectionRefused),
        (vec![14], ErrorKind::ConnectionRefused),
        (vec![], ErrorKind::InvalidData),
        (vec![0, 8], ErrorKind::InvalidData),
    ] {
        let mut link = Script::new(vec![(SET_ANC, vec![1, 1, 8], ack)]);
        let mut driver = open(&mut link);
        assert_eq!(
            driver
                .execute(&mut link, Command::Anc(Mode::On))
                .unwrap_err()
                .kind(),
            kind
        );
        link.done();
    }
}

#[test]
fn unsolicited_stream_obeys_the_transport_deadline() {
    struct Endless(Instant);
    impl Transport for Endless {
        fn deadline(&self) -> Option<Instant> {
            Some(self.0)
        }
        fn write(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn read(&mut self) -> Result<Vec<u8>> {
            frame(0x0204, 0, &[1, 1, 1, 90])
        }
    }
    let mut link = Endless(Instant::now() + Duration::from_millis(5));
    let error = Buds::open(DeviceModel::RealmeBudsAir8Pro, &mut link)
        .err()
        .unwrap();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
}
