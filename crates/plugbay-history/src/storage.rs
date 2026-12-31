use crate::{Dashboard, Result, gadgetbridge, model::DeviceHistory};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

fn problem(error: impl std::fmt::Display) -> String {
    format!("Не удалось открыть историю Plugbay: {error}")
}

fn same_file(source: &Path, archive: &Path) -> Result<bool> {
    if !archive.try_exists().map_err(problem)? {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let a = fs::metadata(source).map_err(problem)?;
        let b = fs::metadata(archive).map_err(problem)?;
        Ok(a.dev() == b.dev() && a.ino() == b.ino())
    }
    #[cfg(not(unix))]
    {
        Ok(source.canonicalize().map_err(problem)? == archive.canonicalize().map_err(problem)?)
    }
}

/// Use the same bounded reader for CLI inspection and file import.
pub fn read_companion_file(path: &Path) -> Result<Vec<u8>> {
    let metadata = fs::metadata(path).map_err(|_| "Не удалось открыть JSON Companion")?;
    if !metadata.is_file() {
        return Err("Выберите обычный файл JSON Companion".into());
    }
    let file = open_input(path).map_err(|_| "Не удалось открыть JSON Companion")?;
    if !file.metadata().map_err(problem)?.is_file() {
        return Err("Выберите обычный файл JSON Companion".into());
    }
    read_bounded(file)
}

pub(crate) fn open_input(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A file replaced by a FIFO between metadata and open must not block.
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

fn read_bounded(input: impl Read) -> Result<Vec<u8>> {
    use crate::companion::MAX_BODY;
    let mut data = Vec::new();
    input
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Не удалось прочитать JSON Companion")?;
    if data.len() > MAX_BODY {
        return Err("Пакет Companion больше 2 МБ".into());
    }
    Ok(data)
}

/// Only whitelisted measurements are retained, never the source database or its settings.
pub fn import(source: &Path, archive: &Path) -> Result<Dashboard> {
    if same_file(source, archive)? {
        return Err("Выберите экспорт Gadgetbridge или JSON Companion, а не архив Plugbay".into());
    }
    if source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        let data = read_companion_file(source)?;
        return crate::companion::import_companion(&data, archive);
    }
    let devices = gadgetbridge::read(source)?; // Validate everything before modifying the archive.
    save(devices, archive, None)
}

pub(crate) fn open_archive(archive: &Path, flags: OpenFlags) -> Result<Connection> {
    let writable = flags.contains(OpenFlags::SQLITE_OPEN_READ_WRITE);
    let mut options = fs::OpenOptions::new();
    options.read(true).write(writable);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(archive).map_err(problem)?;
    let metadata = file.metadata().map_err(problem)?;
    if !metadata.is_file() {
        return Err("История Plugbay должна быть обычным файлом".into());
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&metadata) != 1 {
        return Err("У файла истории Plugbay несколько имён".into());
    }
    #[cfg(unix)]
    if writable {
        use std::os::unix::fs::PermissionsExt;
        // Set permissions on the checked descriptor, never through a symlink.
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(problem)?;
    }
    // Resolve platform aliases such as macOS /tmp only for the parent. Never
    // interpret the archive name as a SQLite URI or follow a final symlink.
    let parent = archive
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let path = parent
        .canonicalize()
        .map_err(problem)?
        .join(archive.file_name().ok_or("Некорректное имя архива")?);
    let db = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)
        .map_err(problem)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(problem)?;
    db.pragma_update(None, "trusted_schema", false)
        .map_err(problem)?;
    if writable {
        // SQLite commits the whole archive with its rollback journal. Replacing
        // the database with a renamed copy would bypass locks held by readers.
        db.pragma_update(None, "journal_mode", "DELETE")
            .map_err(problem)?;
        db.pragma_update(None, "synchronous", "EXTRA")
            .map_err(problem)?;
        #[cfg(target_os = "macos")]
        db.pragma_update(None, "fullfsync", true).map_err(problem)?;
    }
    // A Gadgetbridge activity row may yield both a step and a pulse reading.
    db.set_limit(
        rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH,
        64 * 1024 * 1024,
    )
    .map_err(problem)?;
    let started = Instant::now();
    db.progress_handler(
        10_000,
        Some(move || started.elapsed() >= Duration::from_secs(20)),
    );
    Ok(db)
}

pub(crate) fn create_archive(archive: &Path) -> Result<Connection> {
    let parent = archive
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(problem)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Err(error) = options.open(archive)
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(problem(error));
    }
    open_archive(archive, OpenFlags::SQLITE_OPEN_READ_WRITE)
}

pub(crate) fn save(
    devices: Vec<DeviceHistory>,
    archive: &Path,
    window: Option<(i64, i64)>,
) -> Result<Dashboard> {
    let mut db = create_archive(archive)?;
    let transaction = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(problem)?;
    let version: u32 = transaction
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(problem)?;
    if version > 1 {
        return Err("История создана более новой версией Plugbay".into());
    }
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
                let previous = decode_history(&device.id, &previous)?;
                crate::companion::merge(&mut device, previous, start, end)?;
            }
        }
        let payload = serde_json::to_string(&device).map_err(problem)?;
        transaction.execute("INSERT INTO watch_history(source_id,payload) VALUES(?1,?2) ON CONFLICT(source_id) DO UPDATE SET payload=excluded.payload", params![device.id, payload]).map_err(problem)?;
    }
    // A failed dashboard read must not leave an import committed behind the caller's back.
    let dashboard = read_dashboard(&transaction)?;
    transaction.commit().map_err(problem)?;
    Ok(dashboard)
}

fn decode_history(id: &str, payload: &str) -> Result<DeviceHistory> {
    let device: DeviceHistory = serde_json::from_str(payload).map_err(problem)?;
    if device.id != id {
        return Err("Идентификатор строки не совпадает с источником истории Plugbay".into());
    }
    // One Gadgetbridge activity row can contribute both steps and pulse.
    if device.records() > 2 * gadgetbridge::MAX_RECORDS {
        return Err("В истории источника слишком много измерений".into());
    }
    for span in device
        .sleep_sessions
        .iter()
        .chain(device.sleep_stages.iter().map(|s| &s.interval))
    {
        if !matches!(span.end.checked_sub(span.start), Some(1..=129_600_000)) {
            return Err("Некорректный интервал сна в истории Plugbay".into());
        }
    }
    Ok(device)
}

pub fn load(archive: &Path) -> Result<Dashboard> {
    let missing = match fs::symlink_metadata(archive) {
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => return Err(problem(error)),
    };
    if missing {
        return Ok(Dashboard {
            experimental: true,
            watches: vec![],
        });
    }
    let db = open_archive(archive, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(problem)?;
    if version != 1 {
        return Err("Неподдерживаемая версия истории Plugbay".into());
    }
    read_dashboard(&db)
}

fn read_dashboard(db: &Connection) -> Result<Dashboard> {
    let mut statement = db
        .prepare("SELECT source_id, payload FROM watch_history ORDER BY source_id LIMIT 65")
        .map_err(problem)?;
    let mut rows = statement.query([]).map_err(problem)?;
    let mut watches = Vec::new();
    while let Some(row) = rows.next().map_err(problem)? {
        let id = row.get_ref(0).map_err(problem)?.as_str().map_err(problem)?;
        let payload = row.get_ref(1).map_err(problem)?.as_str().map_err(problem)?;
        let device = decode_history(id, payload)?;
        watches.push(device.summary());
        if watches.len() > 64 {
            return Err("В истории поддерживается до 64 источников".into());
        }
    }
    Ok(Dashboard {
        experimental: true,
        watches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn archive_writes_use_private_permissions_and_durable_sqlite_commits() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("history.db");
        fs::write(&archive, []).unwrap();
        fs::set_permissions(&archive, fs::Permissions::from_mode(0o644)).unwrap();
        let db = open_archive(&archive, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        assert_eq!(
            fs::metadata(&archive).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            db.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
                .unwrap(),
            "delete"
        );
        assert_eq!(
            db.pragma_query_value(None, "synchronous", |r| r.get::<_, u32>(0))
                .unwrap(),
            3
        );
        #[cfg(target_os = "macos")]
        assert!(
            db.pragma_query_value(None, "fullfsync", |r| r.get::<_, bool>(0))
                .unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_replaced_input_cannot_block_opening_a_fifo() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.json");
        let name = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a NUL-terminated path in this test's private temporary directory.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(!open_input(&path).unwrap().metadata().unwrap().is_file());
        assert!(read_companion_file(&path).is_err());
    }
    #[test]
    fn bounded_reader_stops_after_one_excess_byte() {
        let limit = crate::companion::MAX_BODY as u64;
        assert_eq!(
            read_bounded(std::io::repeat(1).take(limit)).unwrap().len() as u64,
            limit
        );
        let mut large = std::io::repeat(1).take(limit * 3);
        assert!(read_bounded(&mut large).is_err());
        assert_eq!(large.limit(), 2 * limit - 1);
        let dir = tempfile::tempdir().unwrap();
        assert!(read_companion_file(dir.path()).is_err());
    }
}
