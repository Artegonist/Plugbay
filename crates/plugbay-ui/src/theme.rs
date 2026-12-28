use crate::design_tokens::{DARK, LIGHT, Palette};
use iced::Color;
use serde::Deserialize;
use std::{collections::BTreeMap, env, fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    mode: Mode,
    dark: BTreeMap<String, String>,
    light: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub mode: Mode,
    dark: Palette,
    light: Palette,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            mode: Mode::Dark,
            dark: DARK,
            light: LIGHT,
        }
    }
}

fn path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let root = env::home_dir()?.join("Library/Application Support");
    #[cfg(not(target_os = "macos"))]
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))?;
    Some(root.join("plugbay/theme.toml"))
}

impl Theme {
    pub fn load() -> Result<Self, String> {
        let Some(file) = path() else {
            return Ok(Self::default());
        };
        match fs::read_to_string(&file) {
            Ok(data) => Self::parse(&data).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    fn parse(data: &str) -> Result<Self, String> {
        let cfg: Config = toml::from_str(data).map_err(|e| e.to_string())?;
        let mut result = Self {
            mode: cfg.mode,
            ..Self::default()
        };
        for (palette, overrides) in [(&mut result.dark, cfg.dark), (&mut result.light, cfg.light)] {
            for (role, value) in overrides {
                let rgb = value
                    .strip_prefix('#')
                    .filter(|v| v.len() == 6 && v.bytes().all(|c| c.is_ascii_hexdigit()))
                    .and_then(|v| u32::from_str_radix(v, 16).ok())
                    .ok_or_else(|| format!("{role}: ожидается #RRGGBB"))?;
                let [_, r, g, b] = rgb.to_be_bytes();
                palette.set(&role, Color::from_rgb8(r, g, b))?;
            }
        }
        Ok(result)
    }

    pub fn palette(self) -> Palette {
        match self.mode {
            Mode::Dark => self.dark,
            Mode::Light => self.light,
        }
    }
    pub fn toggle(&mut self) {
        self.mode = match self.mode {
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Light,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_palettes_are_distinct() {
        let mut t = Theme::parse("").unwrap();
        assert_eq!(t.palette(), DARK);
        assert_ne!(DARK.accent, LIGHT.accent);
        t.toggle();
        assert_eq!(t.palette(), LIGHT);
        assert_eq!(LIGHT.surface, Color::WHITE);
    }
    #[test]
    fn overrides_are_independent() {
        let mut t = Theme::parse("mode='light'\n[light]\naccent='#0123ab'\n[dark]\ntext='#efefef'")
            .unwrap();
        assert_eq!(
            t.palette(),
            Palette {
                accent: iced::color!(0x0123ab),
                ..LIGHT
            }
        );
        t.toggle();
        assert_eq!(
            t.palette(),
            Palette {
                text: iced::color!(0xefefef),
                ..DARK
            }
        );
    }
    #[test]
    fn rejects_typos_and_invalid_rgb() {
        for s in [
            "mode='blue'",
            "[dakr]",
            "[dark]\ntypo='#112233'",
            "[light]\ntext='123456'",
            "[dark]\naccent='#00gg00'",
        ] {
            assert!(Theme::parse(s).is_err());
        }
    }
    #[test]
    fn example_loads() {
        let t = Theme::parse(include_str!("../../../examples/bloodsnow.toml")).unwrap();
        assert_eq!(t.palette().primary, iced::color!(0xc8102e));
    }
}
