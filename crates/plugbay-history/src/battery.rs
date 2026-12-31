use crate::{Result, storage};
use plugbay_core::{BatteryInfo, DeviceId, DeviceModel};
use rusqlite::{OpenFlags, OptionalExtension, params};
use std::path::PathBuf;

/// Last valid percentages only. Presence and charging never survive a session.
pub struct BatteryCache {
    path: PathBuf,
}

impl BatteryCache {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_path() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        let root = std::env::home_dir().map(|p| p.join("Library/Application Support"));
        #[cfg(not(target_os = "macos"))]
        let root = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")));
        root.map(|p| p.join("plugbay/battery-cache.sqlite3"))
    }

    pub fn load(&self, id: &DeviceId, model: DeviceModel) -> Result<Option<BatteryInfo>> {
        match std::fs::symlink_metadata(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            Ok(_) => {}
        }
        let db = storage::open_archive(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='battery_cache')", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if !exists {
            return Ok(None);
        }
        let mut battery: Option<BatteryInfo> = db
            .query_row(
                "SELECT device, left_level, right_level, case_level
             FROM battery_cache WHERE id=?1 AND model=?2",
                params![id.0, model.name()],
                |r| {
                    Ok(BatteryInfo {
                        device: r.get(0)?,
                        left: r.get(1)?,
                        right: r.get(2)?,
                        case: r.get(3)?,
                        ..Default::default()
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(b) = &mut battery {
            if [b.device, b.left, b.right, b.case]
                .into_iter()
                .flatten()
                .any(|n| n > 100)
            {
                return Err("Некорректный заряд в кэше Plugbay".into());
            }
            b.mark_stale();
        }
        Ok(battery)
    }

    pub fn save(&self, id: &DeviceId, model: DeviceModel, battery: &BatteryInfo) -> Result<()> {
        if !battery.has_levels() {
            return Ok(());
        }
        let mut db = storage::create_archive(&self.path)?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS battery_cache (
            id TEXT PRIMARY KEY NOT NULL, model TEXT NOT NULL,
            device INTEGER CHECK(device BETWEEN 0 AND 100),
            left_level INTEGER CHECK(left_level BETWEEN 0 AND 100),
            right_level INTEGER CHECK(right_level BETWEEN 0 AND 100),
            case_level INTEGER CHECK(case_level BETWEEN 0 AND 100));",
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO battery_cache (id,model,device,left_level,right_level,case_level)
            VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET
            model=excluded.model, device=excluded.device, left_level=excluded.left_level,
            right_level=excluded.right_level, case_level=excluded.case_level",
            params![
                id.0,
                model.name(),
                battery.device,
                battery.left,
                battery.right,
                battery.case
            ],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_restores_only_valid_levels_for_the_same_model() {
        let dir = tempfile::tempdir().unwrap();
        let cache = BatteryCache::new(dir.path().join("battery.sqlite3"));
        let id = DeviceId("fixture".into());
        let model = DeviceModel::HuaweiFreeBuds5i;
        assert!(cache.load(&id, model).unwrap().is_none());
        let mut b = BatteryInfo::default();
        b.merge(BatteryInfo {
            left: Some(0),
            right: Some(4),
            case: Some(60),
            ..Default::default()
        });
        b.status.left.charging = Some(true);
        cache.save(&id, model, &b).unwrap();
        let restored = cache.load(&id, model).unwrap().unwrap();
        assert_eq!(
            (restored.left, restored.right, restored.case),
            (Some(0), Some(4), Some(60))
        );
        assert_eq!(restored.status.left.active, Some(false));
        assert!(restored.status.left.stale && restored.status.right.stale);
        assert_eq!(restored.status.left.charging, None);
        assert!(cache.load(&id, DeviceModel::NothingEarA).unwrap().is_none());
        b.left = Some(101);
        assert!(cache.save(&id, model, &b).is_err());
        assert_eq!(cache.load(&id, model).unwrap().unwrap(), restored);
    }

    #[cfg(unix)]
    #[test]
    fn cache_rejects_symlinks_and_keeps_private_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("battery.sqlite3");
        let cache = BatteryCache::new(path.clone());
        let b = BatteryInfo {
            device: Some(30),
            ..Default::default()
        };
        let id = DeviceId("fixture".into());
        let model = DeviceModel::SonyXm5;
        cache.save(&id, model, &b).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let link = dir.path().join("link.sqlite3");
        symlink(&path, &link).unwrap();
        let linked = BatteryCache::new(link);
        assert!(linked.load(&id, model).is_err());
        assert!(linked.save(&id, model, &b).is_err());
    }
}
