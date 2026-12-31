//! Transition fixtures are synthetic. Published captures remain in headphone_captures.
use plugbay_core::BatteryInfo;
use plugbay_protocols::{huawei_freebuds as h, nothing_cmf_buds as n};

fn huawei(overall: u8, levels: [u8; 3], charging: [u8; 3]) -> BatteryInfo {
    let wire = h::frame(h::BATTERY, &[(1, &[overall]), (2, &levels), (3, &charging)]).unwrap();
    h::parse(&wire).unwrap().battery().unwrap()
}

#[test]
fn huawei_open_closed_single_ear_reopen_and_depletion() {
    let mut b = BatteryInfo::default();
    b.merge(huawei(79, [82, 79, 64], [0; 3]));
    assert_eq!(
        (
            b.status.left.active,
            b.status.right.active,
            b.status.case.active
        ),
        (Some(true), Some(true), Some(true))
    );
    b.merge(huawei(78, [81, 78, 0], [0; 3]));
    assert_eq!(b.case, Some(64));
    assert!(b.status.case.stale);
    // An aggregate zero must not revive the absent left bud beside a live right.
    b.merge(huawei(0, [0, 77, 0], [0; 3]));
    assert_eq!((b.left, b.right, b.case), (Some(81), Some(77), Some(64)));
    assert_eq!(
        (
            b.status.left.active,
            b.status.right.active,
            b.status.case.active
        ),
        (Some(false), Some(true), Some(false))
    );
    b.merge(huawei(77, [83, 77, 63], [1, 0, 0]));
    assert_eq!(
        (b.left, b.case, b.status.left.charging),
        (Some(83), Some(63), Some(true))
    );
    assert!(!b.status.left.stale && !b.status.case.stale);
    for level in [5, 4, 3, 2, 1] {
        b.merge(huawei(level, [255, level, 255], [0; 3]));
        assert_eq!(b.right, Some(level));
        assert!(!b.status.right.stale);
    }
    b.merge(huawei(0, [255, 0, 255], [0; 3]));
    assert_eq!(b.right, Some(0));
    assert_eq!(b.status.right.active, Some(true));
    assert!(!b.status.right.stale);
    b.merge(huawei(20, [0, 20, 0], [1, 0, 1]));
    assert_eq!((b.left, b.case), (Some(0), Some(0)));
    assert!(!b.status.left.stale && !b.status.case.stale);
}

#[test]
fn ntlink_missing_charging_sentinels_and_zero_have_distinct_meanings() {
    let mut b = BatteryInfo::default();
    b.merge(n::battery(&[3, 2, 80, 3, 70, 4, 60]).unwrap());
    b.merge(n::battery(&[2, 2, 255, 3, 69]).unwrap());
    assert_eq!((b.left, b.right, b.case), (Some(80), Some(69), Some(60)));
    assert!(b.status.left.stale && b.status.case.stale);
    b.merge(n::battery(&[2, 2, 128, 3, 0]).unwrap());
    assert_eq!((b.left, b.right), (Some(0), Some(0)));
    assert_eq!(
        (b.status.left.charging, b.status.right.charging),
        (Some(true), Some(false))
    );
    assert!(!b.status.left.stale && !b.status.right.stale);
}

#[test]
fn huawei_legacy_overall_zero_and_high_bit_charging() {
    let wire = h::frame(h::BATTERY, &[(1, &[0])]).unwrap();
    let mut b = BatteryInfo::default();
    b.merge(h::parse(&wire).unwrap().battery().unwrap());
    assert_eq!(b.device, Some(0));
    assert!(!b.status.device.stale);
    b.merge(huawei(50, [0, 50, 0], [128, 0, 128]));
    assert_eq!((b.left, b.case), (Some(0), Some(0)));
    assert_eq!(b.status.case.charging, Some(true));
}
