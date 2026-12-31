use crate::{
    Dashboard, Result,
    model::{DeviceHistory, Interval, Reading, Stage},
};
use rusqlite::{Connection, OpenFlags, limits::Limit};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

const MAX_FILE: u64 = 512 * 1024 * 1024;
pub(crate) const MAX_RECORDS: usize = 500_000;
const MAX_TIME: i64 = 4_102_444_800_000; // 2100-01-01 UTC
const MIN_TIME: i64 = 946_684_800_000; // 2000-01-01 UTC

/// Inspect an exported activity database without changing it or the Plugbay archive.
pub fn inspect(path: &Path) -> Result<Dashboard> {
    Ok(Dashboard {
        experimental: true,
        watches: read(path)?.iter().map(DeviceHistory::summary).collect(),
    })
}

fn problem(error: impl std::fmt::Display) -> String {
    format!("Не удалось прочитать экспорт Gadgetbridge: {error}")
}

fn exists(db: &Connection, table: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [table],
        |r| r.get(0),
    )
    .map_err(problem)
}

fn timestamp(value: i64, seconds: bool) -> Option<i64> {
    let value = if seconds {
        value.checked_mul(1000)?
    } else {
        value
    };
    (MIN_TIME..MAX_TIME).contains(&value).then_some(value)
}

pub(crate) fn read(path: &Path) -> Result<Vec<DeviceHistory>> {
    let metadata = fs::metadata(path)
        .map_err(|_| "Не удалось открыть файл экспорта Gadgetbridge".to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_FILE {
        return Err("Выберите базу активности Gadgetbridge размером до 512 МБ".into());
    }
    let mut header = [0; 16];
    crate::storage::open_input(path)
        .and_then(|mut f| {
            let metadata = f.metadata()?;
            if !metadata.is_file() || metadata.len() > MAX_FILE {
                return Err(std::io::ErrorKind::InvalidInput.into());
            }
            f.read_exact(&mut header)
        })
        .map_err(problem)?;
    if &header != b"SQLite format 3\0" {
        return Err("Нужен Database export Gadgetbridge (.db), а не ZIP или файл настроек".into());
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(problem)?;
    db.pragma_update(None, "trusted_schema", false)
        .map_err(problem)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1024 * 1024)
        .map_err(problem)?;
    let started = Instant::now();
    db.progress_handler(
        10_000,
        Some(move || started.elapsed() > Duration::from_secs(20)),
    );
    db.execute_batch("BEGIN").map_err(problem)?;
    if !exists(&db, "DEVICE")? {
        return Err("В файле не найдена база устройств Gadgetbridge".into());
    }
    let mut statement = db.prepare("SELECT _id, IDENTIFIER, NAME FROM DEVICE WHERE TYPE_NAME='NOTHING_CMF_WATCH_PRO_2' LIMIT 17").map_err(problem)?;
    let devices = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(problem)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(problem)?;
    if devices.len() > 16 {
        return Err("В одном экспорте поддерживается до 16 часов".into());
    }
    if devices.is_empty() {
        return Err("В экспорте нет CMF Watch Pro 2. Другие модели пока не поддерживаются".into());
    }
    let imported_at = chrono::Utc::now().timestamp_millis();
    let mut output = Vec::new();
    let mut total = 0;
    let mut identifiers = BTreeSet::new();
    for (device, identifier, name) in devices {
        if identifier.trim().is_empty() || identifier.len() > 256 || name.len() > 512 {
            return Err("Некорректное описание часов в экспорте".into());
        }
        if identifier.starts_with("companion:") || !identifiers.insert(identifier.clone()) {
            return Err("Конфликт идентификаторов источников в экспорте Gadgetbridge".into());
        }
        let mut history = DeviceHistory {
            id: identifier,
            name,
            imported_at,
            steps: vec![],
            heart_rate: vec![],
            battery: vec![],
            sleep_stages: vec![],
            sleep_sessions: vec![],
            skipped: 0,
            source: None,
            day_totals: vec![],
            generated_at: None,
            time_zone: None,
        };
        let mut pulse = BTreeMap::new();
        if exists(&db, "CMF_ACTIVITY_SAMPLE")? {
            rows(
                &db,
                "SELECT TIMESTAMP, STEPS, HEART_RATE FROM CMF_ACTIVITY_SAMPLE WHERE DEVICE_ID=?1 ORDER BY TIMESTAMP LIMIT 500001",
                device,
                &mut total,
                |r| {
                    let ts = r.get(0)?;
                    let steps: Option<i64> = r.get(1)?;
                    let hr: Option<i64> = r.get(2)?;
                    if let Some(ts) = timestamp(ts, true) {
                        match steps {
                            Some(value @ 0..=1_000_000) => history.steps.push(Reading {
                                timestamp: ts,
                                value: value as u32,
                            }),
                            Some(-1) | None => {}
                            _ => history.skipped += 1,
                        }
                        if let Some(value @ 1..=254) = hr {
                            pulse.insert(ts, value as u32);
                        }
                    } else {
                        history.skipped += 1;
                    }
                    Ok(())
                },
            )?;
        }
        if exists(&db, "CMF_HEART_RATE_SAMPLE")? {
            rows(
                &db,
                "SELECT TIMESTAMP, HEART_RATE FROM CMF_HEART_RATE_SAMPLE WHERE DEVICE_ID=?1 ORDER BY TIMESTAMP LIMIT 500001",
                device,
                &mut total,
                |r| {
                    let value: Option<i64> = r.get(1)?;
                    if let (Some(ts), Some(value @ 1..=254)) = (timestamp(r.get(0)?, false), value)
                    {
                        pulse.insert(ts, value as u32);
                    } else {
                        history.skipped += 1;
                    }
                    Ok(())
                },
            )?;
        }
        history.heart_rate = pulse
            .into_iter()
            .map(|(timestamp, value)| Reading { timestamp, value })
            .collect();
        if exists(&db, "CMF_SLEEP_STAGE_SAMPLE")? {
            rows(
                &db,
                "SELECT TIMESTAMP, DURATION, STAGE FROM CMF_SLEEP_STAGE_SAMPLE WHERE DEVICE_ID=?1 ORDER BY TIMESTAMP LIMIT 500001",
                device,
                &mut total,
                |r| {
                    let duration: i64 = r.get(1)?;
                    let kind: i64 = r.get(2)?;
                    if let (Some(start), 1..=129_600, 1..=4) =
                        (timestamp(r.get(0)?, false), duration, kind)
                    {
                        if let Some(end) =
                            start.checked_add(duration * 1000).filter(|v| *v < MAX_TIME)
                        {
                            history.sleep_stages.push(Stage {
                                interval: Interval { start, end },
                                kind: kind as u8,
                            });
                        } else {
                            history.skipped += 1;
                        }
                    } else {
                        history.skipped += 1;
                    }
                    Ok(())
                },
            )?;
        }
        if exists(&db, "CMF_SLEEP_SESSION_SAMPLE")? {
            rows(
                &db,
                "SELECT TIMESTAMP, WAKEUP_TIME FROM CMF_SLEEP_SESSION_SAMPLE WHERE DEVICE_ID=?1 ORDER BY TIMESTAMP LIMIT 500001",
                device,
                &mut total,
                |r| {
                    let wake: Option<i64> = r.get(1)?;
                    if let (Some(start), Some(end)) = (
                        timestamp(r.get(0)?, false),
                        wake.and_then(|v| timestamp(v, false)),
                    ) {
                        if (1..=129_600_000).contains(&(end - start)) {
                            history.sleep_sessions.push(Interval { start, end });
                        } else {
                            history.skipped += 1;
                        }
                    } else {
                        history.skipped += 1;
                    }
                    Ok(())
                },
            )?;
        }
        if exists(&db, "BATTERY_LEVEL")? {
            rows(
                &db,
                "SELECT TIMESTAMP, LEVEL FROM BATTERY_LEVEL WHERE DEVICE_ID=?1 AND BATTERY_INDEX=0 ORDER BY TIMESTAMP LIMIT 500001",
                device,
                &mut total,
                |r| {
                    let level: i64 = r.get(1)?;
                    if let (Some(ts), 0..=100) = (timestamp(r.get(0)?, true), level) {
                        history.battery.push(Reading {
                            timestamp: ts,
                            value: level as u32,
                        });
                    } else {
                        history.skipped += 1;
                    }
                    Ok(())
                },
            )?;
        }
        if history.records() > 0 {
            output.push(history);
        }
    }
    if output.is_empty() {
        return Err("В экспорте пока нет измерений CMF Watch Pro 2. Синхронизируйте часы в Gadgetbridge и повторите экспорт".into());
    }
    Ok(output)
}

fn rows(
    db: &Connection,
    sql: &str,
    device: i64,
    total: &mut usize,
    mut consume: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<()>,
) -> Result<()> {
    let mut statement = db.prepare(sql).map_err(problem)?;
    let mut rows = statement.query([device]).map_err(problem)?;
    while let Some(row) = rows.next().map_err(problem)? {
        *total += 1;
        if *total > MAX_RECORDS {
            return Err(
                "В экспорте больше 500 000 записей CMF. Такой объём пока не поддерживается".into(),
            );
        }
        consume(row).map_err(problem)?;
    }
    Ok(())
}
