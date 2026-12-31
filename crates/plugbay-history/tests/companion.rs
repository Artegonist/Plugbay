use plugbay_history::{import_companion, inspect_companion, load};
use serde_json::Value;

const EXAMPLE: &[u8] =
    include_bytes!("../../../mobile/apple/Tests/PlugbayBridgeCoreTests/Fixtures/snapshot-v1.json");
fn example() -> Value {
    serde_json::from_slice(EXAMPLE).unwrap()
}

#[test]
fn apple_contract_preserves_day_totals_and_source_identity() {
    let dashboard = inspect_companion(EXAMPLE).unwrap();
    assert!(dashboard.experimental);
    let watch = &dashboard.watches[0];
    assert!(watch.phone_days);
    assert!(watch.source.contains("Plugbay Companion"));
    assert_eq!(watch.steps.unwrap().value, 1500);
    assert_eq!(watch.heart_rate.unwrap().value, 72);
    assert_eq!(watch.days.last().unwrap().steps, Some(1500));
    assert_eq!(watch.sleep.as_ref().unwrap().recorded_seconds, Some(2700));
}

#[test]
fn replay_replaces_totals_without_summing_and_empty_metrics_preserve_history() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    let first = import_companion(EXAMPLE, &archive).unwrap();
    let repeat = import_companion(EXAMPLE, &archive).unwrap();
    assert_eq!(first.watches[0].records, repeat.watches[0].records);
    let mut updated = example();
    updated["days"][0]["steps"] = 1800.into();
    updated["heart_rate"] = serde_json::json!([]);
    updated["sleep_stages"] = serde_json::json!([]);
    let latest = import_companion(&serde_json::to_vec(&updated).unwrap(), &archive).unwrap();
    assert_eq!(latest.watches[0].steps.unwrap().value, 1800);
    assert_eq!(latest.watches[0].heart_rate.unwrap().value, 72);
    assert!(latest.watches[0].sleep.is_some());
    let before = std::fs::read(&archive).unwrap();
    updated["days"] = serde_json::json!([]);
    assert!(import_companion(&serde_json::to_vec(&updated).unwrap(), &archive).is_err());
    assert_eq!(before, std::fs::read(&archive).unwrap());
}

#[test]
fn different_phones_and_actual_sources_do_not_mix_and_old_snapshots_fail() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    import_companion(EXAMPLE, &archive).unwrap();
    let mut other = example();
    other["source"]["app_id"] = "test.other.health".into();
    other["source"]["transport"] = "FMC Companion".into();
    other["days"][0]["steps"] = 9999.into();
    assert_eq!(
        import_companion(&serde_json::to_vec(&other).unwrap(), &archive)
            .unwrap()
            .watches
            .len(),
        2
    );
    let mut phone = example();
    phone["installation_id"] = "00000000-0000-4000-8000-000000000002".into();
    assert_eq!(
        import_companion(&serde_json::to_vec(&phone).unwrap(), &archive)
            .unwrap()
            .watches
            .len(),
        3
    );
    let mut older = example();
    older["generated_at"] = 1_767_000_059_000_i64.into();
    assert!(import_companion(&serde_json::to_vec(&older).unwrap(), &archive).is_err());
    assert_eq!(load(&archive).unwrap().watches.len(), 3);
}

#[test]
fn invalid_units_windows_duplicate_days_and_unknown_fields_are_rejected() {
    for field in ["version", "generated_at"] {
        let mut value = example();
        value[field] = 0.into();
        assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    let mut value = example();
    value["heart_rate"][0]["timestamp"] = 1_767_000_000_i64.into();
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut value = example();
    let day = value["days"][0].clone();
    value["days"].as_array_mut().unwrap().push(day);
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut value = example();
    value["unexpected"] = true.into();
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut value = example();
    value["heart_rate"][0]["unexpected"] = true.into();
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut value = example();
    value["source"]["time_zone"] = "Unknown/Zone".into();
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut value = example();
    value["generated_at"] = (chrono::Utc::now().timestamp_millis() + 600_000).into();
    assert!(inspect_companion(&serde_json::to_vec(&value).unwrap()).is_err());
    assert!(inspect_companion(&vec![b' '; 2 * 1024 * 1024 + 1]).is_err());
}

#[test]
fn newer_pulse_keeps_its_phone_calendar_day_even_when_steps_are_older() {
    let mut value = example();
    let pulse_time = chrono::DateTime::parse_from_rfc3339("2025-12-30T16:05:00Z")
        .unwrap()
        .timestamp_millis();
    value["source"]["time_zone"] = "Asia/Tokyo".into();
    value["heart_rate"][0]["timestamp"] = pulse_time.into();
    value["period"]["end"] = (pulse_time + 60_000).into();
    value["generated_at"] = (pulse_time + 60_000).into();
    let dashboard = inspect_companion(&serde_json::to_vec(&value).unwrap()).unwrap();
    let days = &dashboard.watches[0].days;
    assert_eq!(days.last().unwrap().date, "2025-12-31");
    assert_eq!(days.last().unwrap().heart_rate, Some(72));
    assert_eq!(days.last().unwrap().steps, None);
    assert_eq!(
        days.iter().find(|d| d.date == "2025-12-29").unwrap().steps,
        Some(1500)
    );
}

#[test]
fn broken_neighbor_rolls_back_the_entire_import() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    import_companion(EXAMPLE, &archive).unwrap();
    let db = rusqlite::Connection::open(&archive).unwrap();
    db.execute("INSERT INTO watch_history VALUES('other','{')", [])
        .unwrap();
    let mut updated = example();
    updated["days"][0]["steps"] = 8000.into();
    assert!(import_companion(&serde_json::to_vec(&updated).unwrap(), &archive).is_err());
    db.execute("DELETE FROM watch_history WHERE source_id='other'", [])
        .unwrap();
    assert_eq!(
        load(&archive).unwrap().watches[0].steps.unwrap().value,
        1500
    );
}

#[test]
fn parallel_imports_do_not_lose_sources() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    let barrier = std::sync::Barrier::new(4);
    std::thread::scope(|pool| {
        for index in 0..4 {
            let gate = &barrier;
            let path = &archive;
            pool.spawn(move || {
                let mut value = example();
                value["source"]["app_id"] = format!("test.parallel.{index}").into();
                gate.wait();
                import_companion(&serde_json::to_vec(&value).unwrap(), path).unwrap();
            });
        }
    });
    assert_eq!(load(&archive).unwrap().watches.len(), 4);
}

#[test]
fn partial_night_keeps_both_tails_and_rebuilds_one_session() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    let mut value = example();
    let start = value["sleep_stages"][0]["start"].as_i64().unwrap();
    value["sleep_stages"].as_array_mut().unwrap().truncate(1);
    import_companion(&serde_json::to_vec(&value).unwrap(), &archive).unwrap();
    value["days"] = serde_json::json!([]);
    value["heart_rate"] = serde_json::json!([]);
    value["period"] = serde_json::json!({"start":start+600_000,"end":start+1_200_000});
    value["sleep_stages"] =
        serde_json::json!([{"start":start+600_000,"end":start+1_200_000,"kind":4}]);
    for _ in 0..2 {
        let dashboard = import_companion(&serde_json::to_vec(&value).unwrap(), &archive).unwrap();
        let sleep = dashboard.watches[0].sleep.as_ref().unwrap();
        assert_eq!((sleep.start, sleep.end), (start, start + 3_600_000));
        assert_eq!(sleep.recorded_seconds, Some(3000));
        assert_eq!(dashboard.watches[0].records, 6);
    }
}

#[test]
fn corrupt_archived_duration_is_rejected_before_summary_or_merge() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    import_companion(EXAMPLE, &archive).unwrap();
    let db = rusqlite::Connection::open(&archive).unwrap();
    let raw: String = db
        .query_row("SELECT payload FROM watch_history", [], |r| r.get(0))
        .unwrap();
    let mut value: Value = serde_json::from_str(&raw).unwrap();
    let span = serde_json::json!({"start":i64::MIN,"end":i64::MAX});
    value["sleep_sessions"][0] = span.clone();
    value["sleep_stages"][0]["interval"] = span;
    db.execute("UPDATE watch_history SET payload=?1", [value.to_string()])
        .unwrap();
    assert!(load(&archive).is_err());
    assert!(import_companion(EXAMPLE, &archive).is_err());
}

#[cfg(unix)]
#[test]
fn archive_cannot_redirect_writes_or_overwrite_the_selected_json() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("history.db");
    let source = dir.path().join("data.json");
    std::fs::write(&source, EXAMPLE).unwrap();
    assert!(plugbay_history::import(&source, &source).is_err());
    assert_eq!(std::fs::read(&source).unwrap(), EXAMPLE);
    let target = dir.path().join("target.db");
    std::os::unix::fs::symlink(&target, &archive).unwrap();
    assert!(load(&archive).is_err());
    assert!(import_companion(EXAMPLE, &archive).is_err());
    assert!(!target.exists());
    import_companion(EXAMPLE, &target).unwrap();
    let before = std::fs::read(&target).unwrap();
    assert!(load(&archive).is_err());
    assert!(import_companion(EXAMPLE, &archive).is_err());
    let alias = dir.path().join("alias.db");
    std::fs::hard_link(&target, &alias).unwrap();
    assert!(import_companion(EXAMPLE, &alias).is_err());
    assert_eq!(std::fs::read(target).unwrap(), before);
}

#[test]
fn mismatched_source_is_not_merged_and_metadata_is_never_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("db/history.db");
    let mut value = example();
    value["source"]["app_id"] = "../outside.db".into();
    let raw = serde_json::to_vec(&value).unwrap();
    import_companion(&raw, &archive).unwrap();
    assert!(!dir.path().join("outside.db").exists());
    let db = rusqlite::Connection::open(&archive).unwrap();
    db.execute(
        "UPDATE watch_history SET payload=json_set(payload, '$.id', 'unrelated')",
        [],
    )
    .unwrap();
    assert!(load(&archive).is_err());
    assert!(import_companion(&raw, &archive).is_err());
    let saved: String = db
        .query_row(
            "SELECT json_extract(payload, '$.id') FROM watch_history",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(saved, "unrelated");
}
