//! Wire examples from omarchy-headphones/PROTOCOL.md, independent of MockTransport.
use hex_literal::hex;
use plugbay_core::{BatteryInfo, Command, DeviceModel as M, NoiseControlMode as Mode, Report};
use plugbay_protocols::{
    DeviceDriver, Result, Transport, bose::Bmap, earbuds::Earbuds, gatt::Headphones, soundcore,
};
use std::{collections::VecDeque, io::ErrorKind};
#[derive(Default)]
struct Recording {
    sent: Vec<Vec<u8>>,
    packets: VecDeque<Vec<u8>>,
}
impl Transport for Recording {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        self.sent.push(frame.to_vec());
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        self.packets
            .pop_front()
            .ok_or_else(|| ErrorKind::UnexpectedEof.into())
    }
    fn settle(&mut self, _: std::time::Duration) {}
}
fn packets(data: &[&[u8]]) -> Recording {
    Recording {
        packets: data.iter().map(|d| d.to_vec()).collect(),
        ..Default::default()
    }
}
fn battery(driver: &mut dyn DeviceDriver, t: &mut Recording) -> BatteryInfo {
    let Report::Battery(b) = driver.execute(t, Command::Battery).unwrap() else {
        panic!()
    };
    b
}
#[test]
fn oppo_skips_stale_response_and_leaves_missing_case_unknown() {
    let mut t = packets(&[
        &hex!("aa0d00000681030600000201500250"),
        &hex!("aa0d00000681010600000201500250"),
        &hex!("aa080000048402010000"),
        &hex!("aa0c00000c810305000001011000"),
    ]);
    let mut driver = Earbuds::new(M::OppoEncoAir3Pro).unwrap();
    let b = battery(&mut driver, &mut t);
    assert_eq!((b.left, b.right, b.case), (Some(80), Some(80), None));
    assert_eq!(
        driver.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Anc(Mode::On)
    );
    assert_eq!(t.sent[1], hex!("aa0a00000404020300010102"));
}
#[test]
fn redmi_attributes_and_interleaved_announcements() {
    let mut t = packets(&[
        &hex!(
            "fedcba0002002c000105011038103805032717506a0204010205000306103804074b5064020802020900020c00020d02020e00ef"
        ),
        &hex!("fedcbac70e000404020401ef"),
        &hex!("fedcbac7f400060504000b0100ef"),
        &hex!("fedcba00f200020002ef"),
        &hex!("fedcba00f30007000304000b0100ef"),
    ]);
    let mut driver = Earbuds::new(M::RedmiBuds5).unwrap();
    let b = battery(&mut driver, &mut t);
    assert_eq!((b.left, b.right, b.case), (Some(75), Some(80), Some(100)));
    assert_eq!(
        driver.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Anc(Mode::On)
    );
    assert_eq!(t.sent[0], hex!("fedcbac002000501ffffffffef"));
    let mut bad = packets(&[&hex!("fedcba00020005000404074bef")]);
    assert_eq!(
        driver
            .execute(&mut bad, Command::Battery)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidData
    );
}
#[test]
fn redmi_8_pro_acknowledges_notifications_and_preserves_anc_level() {
    // MIWEAR 2717:50E3 fields from redmi-buds-bar/PROTOCOL.md; shortened
    // device-info, with sequence numbers assigned in this conversation.
    use plugbay_core::NoiseTuning as T;
    let mut t = packets(&[
        &hex!("fedcba0002000d00010503271750e30407645fffef"),
        &hex!("fedcba00f30007000204000b0113ef"),
        &hex!("fedcba00f30006000303002500ef"),
        &hex!("fedcbac7f400060504000b0100ef"),
        &hex!("fedcba00f200020004ef"),
        &hex!("fedcba00f30007000504000b0200ef"),
        &hex!("fedcba00f200020006ef"),
        &hex!("fedcba00f30007000704000b0113ef"),
        &hex!("fedcba00f30006000803002500ef"),
    ]);
    let mut d = Earbuds::new(M::RedmiBuds8Pro).unwrap();
    let b = battery(&mut d, &mut t);
    assert_eq!(
        (b.left, b.right, b.case, b.device),
        (Some(100), Some(95), None, Some(95))
    );
    assert_eq!(
        d.execute(&mut t, Command::ReadAnc).unwrap(),
        Report::Tuned(T::Anc(20))
    );
    assert_eq!(
        d.execute(&mut t, Command::Anc(Mode::Transparency)).unwrap(),
        Report::Tuned(T::Transparency(0))
    );
    assert_eq!(t.sent[4], hex!("fedcba00f400020005ef"));
    assert_eq!(
        d.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Tuned(T::Anc(20))
    );
    assert_eq!(t.sent[6], hex!("fedcbac0f200060604000b0113ef"));
}
#[test]
fn earfun_waits_for_actual_switch() {
    let mut t = packets(&[
        &hex!("ff030002000a83060064"),
        &hex!("ff030002000a83070064"),
        &hex!("ff030002000a8317005a"),
        &hex!("ff030002000a83150000"),
        &hex!("ff030002000a83150001"),
    ]);
    let mut driver = Earbuds::new(M::EarFunAirPro4).unwrap();
    let b = battery(&mut driver, &mut t);
    assert_eq!((b.left, b.right, b.case), (Some(100), Some(100), Some(90)));
    assert_eq!(
        driver.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Anc(Mode::On)
    );
    assert_eq!(t.sent[3], hex!("ff040001000a031401"));
    assert_eq!(t.sent[5], hex!("ff040000000a0315"));
}
#[test]
fn bose_rejects_impossible_modes_and_requires_status() {
    let mut t = packets(&[
        &hex!("00010305312e312e30"),
        &hex!("020203045affff00"),
        &hex!("1f030700"),
        &hex!("1f03030100"),
    ]);
    let mut driver = Bmap::open(M::BoseQc45, &mut t).unwrap();
    assert_eq!(battery(&mut driver, &mut t).device, Some(90));
    assert!(driver.execute(&mut t, Command::Anc(Mode::Off)).is_err());
    assert_eq!(
        driver.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Anc(Mode::On)
    );
    assert_eq!(t.sent[2], hex!("1f0305020000"));
    let mut t = packets(&[
        &hex!("00010305312e312e30"),
        &hex!("01060302030b"),
        &hex!("01060302000b"),
        &hex!("01060302030b"),
    ]);
    let mut driver = Bmap::open(M::BoseQc35, &mut t).unwrap();
    assert!(
        driver
            .execute(&mut t, Command::Anc(Mode::Transparency))
            .is_err()
    );
    for command in [
        Command::ReadAnc,
        Command::Anc(Mode::Off),
        Command::Anc(Mode::On),
    ] {
        driver.execute(&mut t, command).unwrap();
    }
    assert_eq!(t.sent[3], hex!("0106020103"));
}
#[test]
fn ble_respects_notification_lengths_and_checksum() {
    let mut t = packets(&[
        &hex!("aa9b03020100"),
        &hex!("aa250d0100000a1e004e100e780ecc0c"),
        &hex!("aa910712010002010300"),
    ]);
    let mut driver = Headphones::open(M::JblTune230Nc, &mut t).unwrap();
    let b = battery(&mut driver, &mut t);
    assert_eq!((b.left, b.right, b.case), (Some(10), Some(30), Some(78)));
    assert_eq!(
        driver.execute(&mut t, Command::ReadAnc).unwrap(),
        Report::Anc(Mode::Transparency)
    );
    let mut t = packets(&[
        &hex!("0002026464c8"),
        &hex!("0002026464c9"),
        &hex!("0002036464c8"),
    ]);
    let mut driver = Headphones::open(M::TozoNc9Pro, &mut t).unwrap();
    let b = battery(&mut driver, &mut t);
    assert_eq!((b.left, b.right, b.case), (Some(100), Some(100), None));
    for _ in 0..2 {
        assert_eq!(
            driver.execute(&mut t, Command::Battery).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}

// Model layouts from OpenSCQ30 b9d2bab; fixed vectors are independent of our encoder
// and MockTransport. The state packets retain just the battery prefix used here.
#[test]
fn q20i_keeps_the_other_sound_settings_when_switching_anc() {
    let mut t = packets(&[
        &hex!("09ff00000101010c0005001c"),
        &hex!("09ff00000106010e000202010023"),
        &hex!("09ff00000106010e000002010021"),
    ]);
    let mut driver = soundcore::profile(M::SoundcoreQ20i).unwrap();
    assert_eq!(battery(&mut driver, &mut t).device, Some(100));
    assert_eq!(
        driver.execute(&mut t, Command::Anc(Mode::On)).unwrap(),
        Report::Anc(Mode::On)
    );
    assert_eq!(t.sent[0], hex!("08ee00000001010a0002"));
    assert_eq!(t.sent[2], hex!("08ee00000006810e00000201008e"));
}

#[test]
fn space_one_updates_both_ambient_bytes_and_preserves_wind_and_levels() {
    let mut t = packets(&[
        &hex!("09ff00000101010c0004001b"),
        &hex!("09ff000001060110000253020101037c"),
        &hex!("09ff000001060110000153010101037a"),
    ]);
    let mut driver = soundcore::profile(M::SoundcoreSpaceOne).unwrap();
    assert_eq!(battery(&mut driver, &mut t).device, Some(80));
    assert_eq!(
        driver
            .execute(&mut t, Command::Anc(Mode::Transparency))
            .unwrap(),
        Report::Anc(Mode::Transparency)
    );
    assert_eq!(t.sent[1], hex!("08ee00000006010a0007"));
    assert_eq!(t.sent[2], hex!("08ee00000006811000015301010103e7"));
    assert_eq!(t.sent[3], t.sent[1]);
}
