//! Configuration: defaults and `~/.alkaline/kotoba/config.json`, the
//! settings under `app`. Loading never fails: a malformed file falls back
//! to the defaults, and a value this version cannot read to its own
//! default, every other left as the person has it (`paths::read_as`).

use serde::{Deserialize, Serialize};

use crate::paths;

/// Dictation's key in every version before v0.2.1, ⌘⇧D. Mail sends with
/// it, so it is no new install's any more (the default is Right ⌘ tapped
/// alone), and whoever used Kotoba then goes on with it (`Config::load`).
pub const EARLIER_DICTATE_KEY: &str = "secondary-shift-d";

/// Control's key in every version before v0.2.1, ⌥⌘K, kept the same way: a
/// new install's is Right ⌥ tapped alone, beside dictation's.
pub const EARLIER_CONTROL_KEY: &str = "secondary-alt-k";

/// What the settings hold. Every field has a spelled-out default so a
/// hand-edited `config.json` with one of them missing still loads.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// `system` follows the OS; `light` and `dark` pin one look.
    pub appearance: String,
    /// Ask GitHub for the newest release once a day and say so in the
    /// settings window when there is one. Nothing is installed unasked.
    pub check_updates: bool,
    /// The dictation's model, by `dictate::MODELS`' keys: one at a time.
    pub dictate_model: String,
    /// The key that starts and stops dictation, as gpui writes a binding
    /// (`secondary-shift-d`: ⌘⇧D), or modifiers alone as
    /// `tap:<key>` (`dictate::TAPS`). Right ⌘ alone, unless Kotoba was
    /// used before that was so (`EARLIER_DICTATE_KEY`).
    pub dictate_key: String,
    /// How long the dictation's history keeps what it wrote, by
    /// `dictate::KEEPS`' keys.
    pub dictate_keep: String,
    /// The microphone dictation listens to, by the system's id for it
    /// (`dictate::Microphone`), and its name for when it is not there;
    /// empty for the one the system has for input.
    pub dictate_mic: String,
    pub dictate_mic_name: String,
    /// The key that starts and stops control, as `dictate_key` is kept.
    /// Right ⌥ alone, unless Kotoba was used before that was so
    /// (`EARLIER_CONTROL_KEY`).
    pub control_key: String,
    /// Who takes over what needs the screen read: the person's own
    /// `claude` or `codex`, or empty for no one, so nothing leaves the Mac.
    pub control_agent: String,
    /// Whether what dictation writes is cleaned up by a model after
    /// (`clean`), and by which, by `clean::MODELS`' keys.
    pub clean_on: bool,
    pub clean_model: String,
    /// The folder that holds the preferences, the terms and the words to
    /// avoid (`told`), by its path; empty for Kotoba's own, `writing/`.
    /// The three are kept in files, never here. `writing_folder_last` is
    /// the folder chosen last, offered again while Kotoba's is in use.
    pub writing_folder: String,
    pub writing_folder_last: String,
    /// A left click on the menu bar's icon shows its menu, and a right
    /// click opens the settings; off, the other way round.
    pub bar_swap: bool,
    /// Whether the icon is in the menu bar. Hidden, Kotoba is reached by
    /// opening it again, from Finder or Spotlight.
    pub bar_icon: bool,
    /// The window's language: `system` follows the system's preferred
    /// languages, or a code of one Kotoba speaks (`ja`, `zh-Hant`). On a
    /// Mac the app's own `AppleLanguages` is what is read, the setting
    /// System Settings gives each app; this is kept beside it.
    pub language: String,
    /// What asks for a file or a folder: `builtin`, the studio's panel, or
    /// `system`.
    pub file_browser: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            appearance: "system".into(),
            check_updates: true,
            dictate_model: crate::dictate::DEFAULT_MODEL.into(),
            dictate_key: "tap:right-cmd".into(),
            dictate_keep: crate::dictate::DEFAULT_KEEP.into(),
            dictate_mic: String::new(),
            dictate_mic_name: String::new(),
            control_key: "tap:right-alt".into(),
            control_agent: String::new(),
            clean_on: false,
            clean_model: crate::clean::DEFAULT_MODEL.into(),
            writing_folder: String::new(),
            writing_folder_last: String::new(),
            bar_swap: false,
            bar_icon: true,
            language: "system".into(),
            file_browser: "builtin".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub app: AppConfig,
}

impl Config {
    /// The settings as they are on the disk. Where a key is not among them
    /// and the folder holds anything (settings without it, a broken file,
    /// models, a history), Kotoba was used before its first keys changed,
    /// and the key is the one it was then.
    pub fn load() -> Config {
        let on_disk = paths::read_json(&paths::config_file());
        let named = |key: &str| on_disk.as_ref().is_some_and(|v| names(v, key));
        let (dictate, control) = (named("dictate_key"), named("control_key"));
        let mut config: Config = on_disk.map(paths::taken).unwrap_or_default();
        if !(dictate && control) && used() {
            for (named, key, earlier) in [(dictate, &mut config.app.dictate_key, EARLIER_DICTATE_KEY), (control, &mut config.app.control_key, EARLIER_CONTROL_KEY)] {
                if !named {
                    *key = earlier.into();
                }
            }
        }
        config
    }

    /// The two keys written down where the settings do not name them, so
    /// they are settled whatever a later version's defaults are. Once at
    /// launch, after what reads a setting an edit drops (`told::settle`). A
    /// file that cannot be read is left as it is.
    pub fn settle_keys() {
        if paths::read_json(&paths::config_file()).is_some_and(|v| v.is_object() && !(names(&v, "dictate_key") && names(&v, "control_key"))) {
            let _ = Config::edit(|_| {});
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        paths::ensure_dirs()?;
        paths::write_json(&paths::config_file(), &serde_json::to_value(self)?)
    }

    /// Change the file on disk: what is there now is read, changed and
    /// written back through a temp file and a rename, so a reader never
    /// sees half of it.
    pub fn edit(change: impl FnOnce(&mut Config)) -> std::io::Result<()> {
        let mut on_disk = Config::load();
        change(&mut on_disk);
        on_disk.save()
    }
}

fn names(settings: &serde_json::Value, key: &str) -> bool {
    settings["app"][key].is_string()
}

/// Whether anything is in the data folder: a new install's is not made yet,
/// or is empty. What the system leaves in a folder begins with a dot.
fn used() -> bool {
    std::fs::read_dir(paths::root()).is_ok_and(|all| all.flatten().any(|e| !e.file_name().to_string_lossy().starts_with('.')))
}
