use serde::Deserialize;
use std::{env, fs, io, path::Path, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Deserialize, serde::Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub emulator_mode: bool,
    pub theme: Option<crate::theme::Mode>,
    pub reduce_motion: bool,
    pub disable_polling: bool,
}

fn path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let root = env::home_dir()?.join("Library/Application Support");
    #[cfg(not(target_os = "macos"))]
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))?;
    Some(root.join("plugbay/settings.toml"))
}

impl Settings {
    fn parse(input: &str) -> Result<Self, String> {
        toml::from_str(input).map_err(|error| error.to_string())
    }

    pub fn load() -> Result<Self, String> {
        let Some(file) = path() else {
            return Ok(Self::default());
        };
        Self::load_from(&file)
    }

    fn load_from(file: &Path) -> Result<Self, String> {
        match fs::read_to_string(file) {
            Ok(input) => {
                Self::parse(&input).map_err(|error| format!("{}: {error}", file.display()))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", file.display())),
        }
    }

    pub fn emulator_enabled(self, command_line_override: bool) -> bool {
        command_line_override || self.emulator_mode
    }

    pub fn save(self) -> Result<(), String> {
        let file =
            path().ok_or_else(|| "Не удалось определить каталог настроек Plugbay".to_string())?;
        self.save_to(&file)
    }

    fn save_to(self, file: &Path) -> Result<(), String> {
        let parent = file
            .parent()
            .ok_or_else(|| "Не удалось определить каталог настроек Plugbay".to_string())?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let data = toml::to_string(&self).map_err(|error| error.to_string())?;
        // Each writer owns an exclusive 0600 temporary file in the same directory.
        // A second instance or stale symlink cannot truncate a shared temp file.
        let mut temporary =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        use std::io::Write;
        temporary
            .write_all(data.as_bytes())
            .map_err(|error| error.to_string())?;
        temporary.flush().map_err(|error| error.to_string())?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        temporary
            .persist(file)
            .map_err(|error| error.error.to_string())?;
        fs::File::open(parent)
            .and_then(|dir| dir.sync_all())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_saves_leave_one_complete_document() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.toml");
        let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
        let writers: Vec<_> = [false, true]
            .into_iter()
            .map(|enabled| {
                let file = file.clone();
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    Settings {
                        emulator_mode: enabled,
                        disable_polling: enabled,
                        ..Settings::default()
                    }
                    .save_to(&file)
                    .unwrap();
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let saved = Settings::load_from(&file).unwrap();
        assert_eq!(saved.emulator_mode, saved.disable_polling);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_temporary_symlink_never_redirects_settings_writes() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("original");
        fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join("settings.toml.tmp")).unwrap();
        let file = dir.path().join("settings.toml");
        Settings::default().save_to(&file).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"keep");
        assert_eq!(Settings::load_from(&file).unwrap(), Settings::default());
    }

    #[test]
    fn emulator_mode_defaults_to_off() {
        assert!(!Settings::default().emulator_mode);
        let settings = Settings::parse("").unwrap();
        assert!(!settings.emulator_enabled(false));
        assert!(settings.emulator_enabled(true));
    }

    #[test]
    fn emulator_mode_persists_and_rejects_unknown_fields() {
        assert!(
            Settings::parse("emulator_mode = true")
                .unwrap()
                .emulator_mode
        );
        assert!(
            !Settings::parse("emulator_mode = false")
                .unwrap()
                .emulator_mode
        );
        assert!(Settings::parse("emulator = true").is_err());
    }

    #[test]
    fn settings_round_trip_uses_private_file_permissions() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = env::temp_dir().join(format!("plugbay-settings-{stamp}"));
        let file = directory.join("settings.toml");
        let settings = Settings {
            emulator_mode: true,
            theme: Some(crate::theme::Mode::Light),
            reduce_motion: true,
            disable_polling: true,
        };
        settings.save_to(&file).unwrap();
        assert_eq!(Settings::load_from(&file).unwrap(), settings);
        assert!(Settings::load_from(&file).unwrap().emulator_mode);
        Settings::default().save_to(&file).unwrap();
        assert!(!Settings::load_from(&file).unwrap().emulator_mode);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
