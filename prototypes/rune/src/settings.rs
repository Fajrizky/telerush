use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
const O_NOFOLLOW_ANY: i32 = 0x20000000;
#[cfg(all(unix, not(target_os = "macos")))]
const O_NOFOLLOW_ANY: i32 = 0x20000;
#[cfg(target_os = "macos")]
const SETTINGS_REL: &str = "Library/Application Support/TeleRush/settings.json";
#[cfg(target_os = "linux")]
const SETTINGS_REL: &str = ".config/telerush/settings.json";
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const SETTINGS_REL: &str = "AppData/Roaming/TeleRush/settings.json";
const MAX_SETTINGS_BYTES: u64 = 16 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Appearance: System",
            Self::Light => "Appearance: Light",
            Self::Dark => "Appearance: Dark",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn from_key(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextScale {
    Small,
    #[default]
    Default,
    Large,
    ExtraLarge,
}

impl TextScale {
    pub fn factor(self) -> f32 {
        match self {
            Self::Small => 0.9,
            Self::Default => 1.0,
            Self::Large => 1.15,
            Self::ExtraLarge => 1.3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Default => "Default",
            Self::Large => "Large",
            Self::ExtraLarge => "Extra Large",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Default => "default",
            Self::Large => "large",
            Self::ExtraLarge => "extra_large",
        }
    }

    fn from_key(s: &str) -> Self {
        match s {
            "small" => Self::Small,
            "large" => Self::Large,
            "extra_large" => Self::ExtraLarge,
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub fn name(self) -> &'static str {
        match self {
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
        }
    }

    pub fn row_height(self, scale: f32) -> f32 {
        let base = match self {
            Self::Comfortable => 64.0,
            Self::Compact => 54.0,
        };
        base * scale.max(1.0)
    }

    pub fn speaker_gap(self) -> f32 {
        match self {
            Self::Comfortable => 12.0,
            Self::Compact => 8.0,
        }
    }

    pub fn bubble_padding(self) -> (f32, f32) {
        match self {
            Self::Comfortable => (14.0, 10.0),
            Self::Compact => (10.0, 7.0),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }

    fn from_key(s: &str) -> Self {
        match s {
            "compact" => Self::Compact,
            _ => Self::Comfortable,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendShortcut {
    #[default]
    ReturnSends,
    CmdReturnSends,
}

impl SendShortcut {
    pub fn name(self) -> &'static str {
        match self {
            Self::ReturnSends => "Return sends",
            Self::CmdReturnSends => "Cmd+Return sends",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::ReturnSends => "return",
            Self::CmdReturnSends => "cmd_return",
        }
    }

    fn from_key(s: &str) -> Self {
        match s {
            "cmd_return" => Self::CmdReturnSends,
            _ => Self::ReturnSends,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarWidth {
    Compact,
    #[default]
    Standard,
    Wide,
}

impl SidebarWidth {
    pub fn width(self) -> f32 {
        match self {
            Self::Compact => 240.0,
            Self::Standard => 280.0,
            Self::Wide => 340.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Standard => "Standard",
            Self::Wide => "Wide",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Standard => "standard",
            Self::Wide => "wide",
        }
    }

    fn from_key(s: &str) -> Self {
        match s {
            "compact" => Self::Compact,
            "wide" => Self::Wide,
            _ => Self::Standard,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppConfig {
    pub appearance: Appearance,
    pub text_scale: TextScale,
    pub density: Density,
    pub send_shortcut: SendShortcut,
    pub sidebar_width: SidebarWidth,
}

impl AppConfig {
    fn default_path() -> Option<PathBuf> {
        std::env::home_dir().map(|home| home.join(SETTINGS_REL))
    }

    pub fn load() -> Self {
        Self::default_path()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(path) = Self::default_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        opts.custom_flags(O_NOFOLLOW_ANY);
        let Ok(file) = opts.open(path) else {
            return Self::default();
        };
        let Ok(meta) = file.metadata() else {
            return Self::default();
        };
        if !meta.is_file() || meta.len() > MAX_SETTINGS_BYTES {
            return Self::default();
        }
        let Ok(value) = serde_json::from_reader::<_, Value>(file) else {
            return Self::default();
        };
        Self {
            appearance: value["appearance"]
                .as_str()
                .map(Appearance::from_key)
                .unwrap_or_default(),
            text_scale: value["text_scale"]
                .as_str()
                .map(TextScale::from_key)
                .unwrap_or_default(),
            density: value["density"]
                .as_str()
                .map(Density::from_key)
                .unwrap_or_default(),
            send_shortcut: value["send_shortcut"]
                .as_str()
                .map(SendShortcut::from_key)
                .unwrap_or_default(),
            sidebar_width: value["sidebar_width"]
                .as_str()
                .map(SidebarWidth::from_key)
                .unwrap_or_default(),
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = json!({
            "appearance": self.appearance.key(),
            "text_scale": self.text_scale.key(),
            "density": self.density.key(),
            "send_shortcut": self.send_shortcut.key(),
            "sidebar_width": self.sidebar_width.key(),
        });
        let bytes = serde_json::to_vec_pretty(&payload)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        opts.mode(0o600).custom_flags(O_NOFOLLOW_ANY);
        let mut file = opts.open(path)?;
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&bytes)?;
        file.sync_all()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("telerush-settings-{}", getrandom::u64().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trips_config_with_0600_mode() {
        let dir = temp_dir();
        let path = dir.join("settings.json");
        let cfg = AppConfig {
            appearance: Appearance::Dark,
            text_scale: TextScale::Large,
            density: Density::Compact,
            send_shortcut: SendShortcut::CmdReturnSends,
            sidebar_width: SidebarWidth::Wide,
        };
        cfg.save_to(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(AppConfig::load_from(&path), cfg);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_corrupt_and_symlink_fall_back_to_default() {
        let dir = temp_dir();
        let missing = dir.join("missing.json");
        assert_eq!(AppConfig::load_from(&missing), AppConfig::default());
        let corrupt = dir.join("corrupt.json");
        fs::write(&corrupt, b"{not json").unwrap();
        assert_eq!(AppConfig::load_from(&corrupt), AppConfig::default());
        let target = dir.join("target.json");
        fs::write(&target, b"{\"appearance\":\"dark\"}").unwrap();
        let link = dir.join("link.json");
        symlink(&target, &link).unwrap();
        assert_eq!(AppConfig::load_from(&link), AppConfig::default());
        assert!(AppConfig::default().save_to(&link).is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
