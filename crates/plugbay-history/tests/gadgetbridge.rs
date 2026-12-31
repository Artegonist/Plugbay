use plugbay_history::{import, inspect, load};
use rusqlite::{Connection, params};
use std::path::PathBuf;

const T: i64 = 1_767_000_000_000;
const SCHEMA: &str = r#"
CREATE TABLE DEVICE (_id INTEGER PRIMARY KEY, IDENTIFIER TEXT NOT NULL, NAME TEXT NOT NULL, TYPE_NAME TEXT NOT NULL);
CREATE TABLE CMF_ACTIVITY_SAMPLE (TIMESTAMP INTEGER NOT NULL, DEVICE_ID INTEGER NOT NULL, USER_ID INTEGER NOT NULL, STEPS INTEGER NOT NULL, HEART_RATE INTEGER NOT NULL, PRIMARY KEY(TIMESTAMP,DEVICE_ID)) WITHOUT ROWID;
CREATE TABLE CMF_HEART_RATE_SAMPLE (TIMESTAMP INTEGER NOT NULL, DEVICE_ID INTEGER NOT NULL, USER_ID INTEGER NOT NULL, HEART_RATE INTEGER NOT NULL, PRIMARY KEY(TIMESTAMP,DEVICE_ID)) WITHOUT ROWID;
CREATE TABLE CMF_SLEEP_STAGE_SAMPLE (TIMESTAMP INTEGER NOT NULL, DEVICE_ID INTEGER NOT NULL, DURATION INTEGER NOT NULL, STAGE INTEGER NOT NULL, PRIMARY KEY(TIMESTAMP,DEVICE_ID)) WITHOUT ROWID;
CREATE TABLE CMF_SLEEP_SESSION_SAMPLE (TIMESTAMP INTEGER NOT NULL, DEVICE_ID INTEGER NOT NULL, WAKEUP_TIME INTEGER, PRIMARY KEY(TIMESTAMP,DEVICE_ID)) WITHOUT ROWID;
CREATE TABLE BATTERY_LEVEL (TIMESTAMP INTEGER NOT NULL, DEVICE_ID INTEGER NOT NULL, LEVEL INTEGER NOT NULL, BATTERY_INDEX INTEGER NOT NULL, PRIMARY KEY(TIMESTAMP,DEVICE_ID,BATTERY_INDEX)) WITHOUT ROWID;
INSERT INTO DEVICE VALUES(1,'synthetic-a','Watch A','NOTHING_CMF_WATCH_PRO_2');
INSERT INTO DEVICE VALUES(2,'synthetic-b','Watch B','NOTHING_CMF_WATCH_PRO_2');
INSERT INTO DEVICE VALUES(3,'synthetic-other','Other model','NOTHING_CMF_WATCH_PRO');
-- An unrelated settings table must not be copied into the Plugbay archive.
CREATE TABLE unrelated_settings (value TEXT);
INSERT INTO unrelated_settings VALUES('fixture-setting-do-not-copy');

"#;

fn fixture() -> (tempfile::TempDir, PathBuf, Connection) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("gadgetbridge.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(SCHEMA).unwrap();
    (directory, path, db)
}

fn activity(db: &Connection, id: i64, ts: i64, steps: i64, hr: i64) {
    db.execute(
        "INSERT OR REPLACE INTO CMF_ACTIVITY_SAMPLE VALUES(?1,?2,1,?3,?4)",
        params![ts / 1000, id, steps, hr],
    )
    .unwrap();
}

#[test]
fn isolates_devices_and_normalizes_seconds_without_summing_counters() {
    let (_dir, path, db) = fixture();
    activity(&db, 1, T, 1000, 60);
    activity(&db, 1, T + 60_000, 1500, 65);
    activity(&db, 2, T, 9000, 80);
    activity(&db, 3, T, 999_999, 99);
    db.execute(
        "INSERT INTO CMF_HEART_RATE_SAMPLE VALUES(?1,1,1,72)",
        [T + 60_000],
    )
    .unwrap();
    db.execute(
        "INSERT INTO CMF_HEART_RATE_SAMPLE VALUES(?1,1,1,255)",
        [T + 120_000],
    )
    .unwrap();
    db.execute("INSERT INTO BATTERY_LEVEL VALUES(?1,1,0,0)", [T / 1000])
        .unwrap();
    db.execute(
        "INSERT INTO BATTERY_LEVEL VALUES(?1,1,100,1)",
        [T / 1000 + 60],
    )
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let dashboard = inspect(&path).unwrap();
    assert!(dashboard.experimental);
    assert_eq!(dashboard.watches.len(), 2);
    let a = &dashboard.watches[0];
    assert_eq!(a.steps.unwrap().value, 1500);
    assert_eq!(a.days.last().unwrap().steps, Some(1500));
    assert_eq!(a.steps.unwrap().timestamp, T + 60_000);
    assert_eq!(a.heart_rate.unwrap().value, 72);
    assert_eq!(a.heart_rate.unwrap().timestamp, T + 60_000);
    assert_eq!(a.battery.unwrap().value, 0);
    assert_eq!(a.skipped, 1);
    assert_eq!(dashboard.watches[1].steps.unwrap().value, 9000);
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn sleep_clips_unions_and_excludes_awake_and_unknown_stages() {
    let (_dir, path, db) = fixture();
    db.execute(
        "INSERT INTO CMF_SLEEP_SESSION_SAMPLE VALUES(?1,1,?2)",
        params![T, T + 7_200_000],
    )
    .unwrap();
    for (offset, seconds, kind) in [
        (-1_800_000, 5400, 1),
        (1_800_000, 3600, 2),
        (5_400_000, 1800, 4),
        (6_000_000, 600, 9),
    ] {
        db.execute(
            "INSERT INTO CMF_SLEEP_STAGE_SAMPLE VALUES(?1,1,?2,?3)",
            params![T + offset, seconds, kind],
        )
        .unwrap();
    }
    let data = inspect(&path).unwrap();
    let sleep = data.watches[0].sleep.as_ref().unwrap();
    assert_eq!(sleep.recorded_seconds, Some(5400));
    assert_eq!(sleep.start, T);
    assert_eq!(sleep.end, T + 7_200_000);
    assert_eq!(data.watches[0].skipped, 1);
    db.execute(
        "INSERT INTO CMF_SLEEP_STAGE_SAMPLE VALUES(?1,1,900,4)",
        [T + 2_700_000],
    )
    .unwrap();
    assert_eq!(
        inspect(&path).unwrap().watches[0]
            .sleep
            .as_ref()
            .unwrap()
            .recorded_seconds,
        Some(4500)
    );
    db.execute("DELETE FROM CMF_SLEEP_STAGE_SAMPLE", [])
        .unwrap();
    let data = inspect(&path).unwrap();
    assert!(
        data.watches[0]
            .sleep
            .as_ref()
            .unwrap()
            .recorded_seconds
            .is_none()
    );
}

#[test]
fn reimport_replaces_snapshot_and_bad_import_preserves_archive() {
    let (dir, path, db) = fixture();
    let archive = dir.path().join("plugbay/history.sqlite3");
    activity(&db, 1, T, 1000, 60);
    activity(&db, 2, T, 9000, 80);
    import(&path, &archive).unwrap();
    let first = load(&archive).unwrap();
    import(&path, &archive).unwrap();
    let repeated = load(&archive).unwrap();
    assert_eq!(first.watches[0].records, repeated.watches[0].records);
    activity(&db, 1, T, 1100, 70);
    db.execute("DELETE FROM CMF_ACTIVITY_SAMPLE WHERE DEVICE_ID=2", [])
        .unwrap();
    let updated = import(&path, &archive).unwrap();
    assert_eq!(updated.watches[0].steps.unwrap().value, 1100);
    assert_eq!(updated.watches[1].steps.unwrap().value, 9000);
    let before = std::fs::read(&archive).unwrap();
    let invalid = dir.path().join("not-an-export.db");
    std::fs::write(&invalid, b"not a database").unwrap();
    assert!(import(&invalid, &archive).is_err());
    assert_eq!(std::fs::read(&archive).unwrap(), before);
    assert!(!String::from_utf8_lossy(&before).contains("fixture-setting-do-not-copy"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&archive).unwrap().permissions().mode() & 0o077,
            0
        );
    }
}

#[test]
fn unsupported_empty_and_broken_schemas_are_actionable() {
    let (dir, path, db) = fixture();
    assert!(inspect(&path).unwrap_err().contains("пока нет измерений"));
    db.execute("DELETE FROM DEVICE WHERE _id IN (1,2)", [])
        .unwrap();
    assert!(inspect(&path).unwrap_err().contains("Другие модели"));
    db.execute("UPDATE DEVICE SET TYPE_NAME='NOTHING_CMF_WATCH_PRO_2'", [])
        .unwrap();
    db.execute(
        "ALTER TABLE CMF_ACTIVITY_SAMPLE RENAME COLUMN STEPS TO UNKNOWN",
        [],
    )
    .unwrap();
    assert!(inspect(&path).unwrap_err().contains("Не удалось прочитать"));
    let archive = dir.path().join("new/history.sqlite3");
    assert!(import(&path, &archive).is_err());
    assert!(!archive.exists());
}

#[test]
fn missing_values_are_not_zero_and_invalid_times_are_skipped() {
    let (_dir, path, db) = fixture();
    activity(&db, 1, T, -1, -1);
    activity(&db, 1, T + 60_000, 0, 0);
    activity(&db, 1, 1000, 1234, 80);
    let data = inspect(&path).unwrap();
    let watch = &data.watches[0];
    assert_eq!(watch.steps.unwrap().value, 0);
    assert!(watch.heart_rate.is_none());
    assert!(watch.battery.is_none());
    assert_eq!(watch.skipped, 1);
    assert_eq!(watch.days.iter().filter(|d| d.steps.is_some()).count(), 1);
}

#[test]
fn conflicting_identifiers_never_overwrite_another_watch() {
    let (dir, path, db) = fixture();
    let archive = dir.path().join("archive.db");
    activity(&db, 1, T, 1000, 60);
    activity(&db, 2, T, 9000, 80);
    import(&path, &archive).unwrap();
    let before = std::fs::read(&archive).unwrap();
    for id in [
        "synthetic-a",
        "companion:00000000-0000-4000-8000-000000000001:test",
    ] {
        db.execute("UPDATE DEVICE SET IDENTIFIER=?1 WHERE _id=2", [id])
            .unwrap();
        assert!(import(&path, &archive).is_err());
        assert_eq!(std::fs::read(&archive).unwrap(), before);
    }
}

#[cfg(unix)]
#[test]
fn hard_link_to_export_cannot_be_used_as_archive() {
    let (dir, path, db) = fixture();
    activity(&db, 1, T, 123, 65);
    let archive = dir.path().join("alias.db");
    std::fs::hard_link(&path, &archive).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(import(&path, &archive).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
