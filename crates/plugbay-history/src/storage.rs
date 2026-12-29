use crate::{Dashboard, Result, gadgetbridge, model::DeviceHistory};
use rusqlite::{Connection, OpenFlags, params};
use std::{fs, path::Path, time::Duration};

fn problem(error: impl std::fmt::Display) -> String {
    format!("Не удалось открыть историю Plugbay: {error}")
}

/// Only whitelisted measurements are retained, never the source database or its settings.
pub fn import(source: &Path, archive: &Path) -> Result<Dashboard> {
    if source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        if fs::metadata(source).map_err(problem)?.len() > crate::companion::MAX_BODY as u64 {
            return Err("Пакет Companion больше 2 МБ".into());
        }
        let data = fs::read(source).map_err(problem)?;
        return crate::companion::import_companion(&data, archive);
    }
    let devices = gadgetbridge::read(source)?; // Validate everything before modifying the archive.
    if source.canonicalize().ok() == archive.canonicalize().ok() && archive.exists() {
        return Err("Выберите экспорт Gadgetbridge, а не архив Plugbay".into());
    }
    save(devices, archive, None)
}

pub(crate) fn save(
    devices: Vec<DeviceHistory>,
    archive: &Path,
    window: Option<(i64, i64)>,
) -> Result<Dashboard> {
    let parent = archive
        .parent()
        .ok_or("Не удалось определить каталог истории")?;
    fs::create_dir_all(parent).map_err(problem)?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let _file = options.open(archive).map_err(problem)?;
    let mut db = Connection::open(archive).map_err(problem)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(problem)?;
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(problem)?;
    if version > 1 {
        return Err("История создана более новой версией Plugbay".into());
    }
    let transaction = db.transaction().map_err(problem)?;
    transaction.execute_batch("CREATE TABLE IF NOT EXISTS watch_history (source_id TEXT PRIMARY KEY NOT NULL, payload TEXT NOT NULL); PRAGMA user_version=1;").map_err(problem)?;
    for mut device in devices {
        if let Some((start, end)) = window {
            use rusqlite::OptionalExtension;
            let previous: Option<String> = transaction
                .query_row(
                    "SELECT payload FROM watch_history WHERE source_id=?1",
                    [&device.id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(problem)?;
            if let Some(previous) = previous {
                let previous: DeviceHistory = serde_json::from_str(&previous).map_err(problem)?;
                crate::companion::merge(&mut device, previous, start, end)?;
            }
        }
        let payload = serde_json::to_string(&device).map_err(problem)?;
        transaction.execute("INSERT INTO watch_history(source_id,payload) VALUES(?1,?2) ON CONFLICT(source_id) DO UPDATE SET payload=excluded.payload", params![device.id, payload]).map_err(problem)?;
    }
    let count: i64 = transaction
        .query_row("SELECT COUNT(*) FROM watch_history", [], |row| row.get(0))
        .map_err(problem)?;
    if count > 64 {
        return Err("В истории поддерживается до 64 источников".into());
    }
    transaction.commit().map_err(problem)?;
    load(archive)
}

pub fn load(archive: &Path) -> Result<Dashboard> {
    if !archive.try_exists().map_err(problem)? {
        return Ok(Dashboard {
            experimental: true,
            watches: vec![],
        });
    }
    let db =
        Connection::open_with_flags(archive, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(problem)?;
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(problem)?;
    if version != 1 {
        return Err("Неподдерживаемая версия истории Plugbay".into());
    }
    let mut statement = db
        .prepare("SELECT payload FROM watch_history ORDER BY source_id LIMIT 65")
        .map_err(problem)?;
    let rows = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(problem)?;
    let mut watches = Vec::new();
    for row in rows {
        let payload = row.map_err(problem)?;
        let device: DeviceHistory = serde_json::from_str(&payload).map_err(problem)?;
        watches.push(device.summary());
        if watches.len() > 64 {
            return Err("В истории слишком много источников".into());
        }
    }
    Ok(Dashboard {
        experimental: true,
        watches,
    })
}
