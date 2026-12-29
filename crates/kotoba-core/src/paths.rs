//! Filesystem layout for Kotoba.
//!
//! Everything Kotoba owns lives under `~/.alkaline/kotoba` (mode 0700),
//! in the studio's folder beside its other apps'. A `~/.kotoba` from
//! before the move is moved there whole at the first launch with no other
//! copy running (`settle`).
//! Kotoba stands alone: it never reads Emaki's data, even where the files
//! are the same.
//!
//! ```text
//! ~/.alkaline/kotoba/
//!   config.json                   the settings, under `app`
//!   models/<file>                 speech and post-processing models
//!   dictation/history.jsonl       what dictation wrote, a line each
//!   writing/preferences.md        what post-processing follows (`told`)
//!   writing/terms.toml            words written as saved
//!   writing/avoid.toml            words never written
//!   state/update.json             when the newest release was last asked for, and what it was
//!   state/ui.json                 what the file browser remembers
//!   cache/updates/                an installer while it is fetched
//! ```

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

fn env_path(name: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(name)?;
    if raw.is_empty() {
        return None;
    }
    let s = raw.to_string_lossy();
    Some(expand_tilde(&s))
}

pub fn expand_tilde(s: &str) -> PathBuf {
    if let Some(rest) = s.strip_prefix("~/") {
        home().join(rest)
    } else if s == "~" {
        home()
    } else {
        PathBuf::from(s)
    }
}

/// The studio's folder in the home folder, where each of its apps keeps
/// a folder of its own.
pub fn studio() -> PathBuf {
    home().join(".alkaline")
}

/// The data folder. `KOTOBA_HOME` overrides (tests and probes use it).
/// It is `~/.alkaline/kotoba`; a folder from before the move, `~/.kotoba`,
/// is moved there whole at the first launch with no other copy running
/// (`settle`, `other_copy_running`). It is worked out once a run; each
/// call after is a copy of the name. Another copy is looked for only when
/// there is a folder to move: the look takes about 25 ms, at the launch.
pub fn root() -> PathBuf {
    if let Some(p) = env_path("KOTOBA_HOME") {
        return p;
    }
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let (new, old) = (studio().join("kotoba"), vec![home().join(".kotoba")]);
        if !new.exists() {
            if let Some(from) = old.iter().find(|p| p.is_dir()) {
                if other_copy_running() {
                    return from.clone();
                }
            }
        }
        settle(&new, &old)
    })
    .clone()
}

/// Whether a copy of Kotoba other than this process runs now: the
/// installed app beside a dev build, or the one a new launch is about to
/// end. It works in the folder from before and opens its files there by
/// name, so the move waits for a launch with none, and this run uses the
/// folder from before too: moved under it, that copy would make an empty
/// folder at the old place and write there. A Mac's `pgrep` leaves out
/// its own ancestors unless asked (`-a`, which on Linux means something
/// else). Off Unix none is known.
fn other_copy_running() -> bool {
    if !cfg!(unix) {
        return false;
    }
    let args: &[&str] = if cfg!(target_os = "macos") { &["-a", "-i", "-x", "Kotoba"] } else { &["-i", "-x", "Kotoba"] };
    let Ok(out) = std::process::Command::new("pgrep").args(args).output() else { return false };
    let own = std::process::id();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_whitespace().next()?.parse::<u32>().ok()).any(|pid| pid != own)
}

/// Where the data is: `new`, moved there from the first of `old` that is
/// a folder when `new` is not there yet. The move is a rename, whole, so
/// the data is never half in each; nothing is copied. A move that fails
/// leaves the data where it was and that folder is used, so nothing goes
/// missing; another copy of the app that moved it first is no failure.
pub fn settle(new: &Path, old: &[PathBuf]) -> PathBuf {
    if new.exists() {
        return new.to_path_buf();
    }
    let Some(from) = old.iter().find(|p| p.is_dir()) else {
        return new.to_path_buf();
    };
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::rename(from, new) {
        Ok(()) => new.to_path_buf(),
        Err(_) if new.exists() => new.to_path_buf(),
        Err(_) => from.clone(),
    }
}

pub fn config_file() -> PathBuf {
    root().join("config.json")
}
pub fn state_dir() -> PathBuf {
    root().join("state")
}
pub fn cache_dir() -> PathBuf {
    root().join("cache")
}
/// The downloaded models, speech and post-processing alike.
pub fn models_dir() -> PathBuf {
    root().join("models")
}
/// Where the dictation's history is kept.
pub fn dictation_dir() -> PathBuf {
    root().join("dictation")
}

/// Create the whole tree with private permissions. Idempotent.
pub fn ensure_dirs() -> std::io::Result<()> {
    let r = root();
    fs::create_dir_all(&r)?;
    chmod700(&r);
    for d in [state_dir(), cache_dir(), models_dir(), dictation_dir()] {
        fs::create_dir_all(&d)?;
        chmod700(&d);
    }
    Ok(())
}

fn chmod700(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

pub fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// What a file of settings or of state holds, written by this version or
/// another. A value this one cannot take is left at its default by itself:
/// with the whole file dropped for one, an update that changes the shape of
/// a value would put back everything else a person has chosen.
pub fn read_as<T: serde::Serialize + serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    read_json(path).map(taken).unwrap_or_default()
}

pub(crate) fn taken<T: serde::Serialize + serde::de::DeserializeOwned + Default>(v: Value) -> T {
    if let Ok(whole) = serde_json::from_value(v.clone()) {
        return whole;
    }
    // Each value of `from` put into `all` at `at`, whole where it can be
    // read, else what is in it one by one.
    fn lay(all: &mut Value, at: &str, from: &Value, reads: &dyn Fn(&Value) -> bool) {
        let Value::Object(from) = from else { return };
        for (key, value) in from {
            let Some(Value::Object(here)) = all.pointer_mut(at) else { return };
            let was = here.insert(key.clone(), value.clone());
            if reads(all) {
                continue;
            }
            let Some(Value::Object(here)) = all.pointer_mut(at) else { return };
            match was {
                Some(was) => here.insert(key.clone(), was),
                None => here.remove(key),
            };
            lay(all, &format!("{at}/{}", key.replace('~', "~0").replace('/', "~1")), value, reads);
        }
    }
    let Ok(mut all) = serde_json::to_value(T::default()) else { return T::default() };
    lay(&mut all, "", &v, &|v| serde_json::from_value::<T>(v.clone()).is_ok());
    serde_json::from_value(all).unwrap_or_default()
}

pub fn write_json(path: &Path, data: &Value) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(data)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

/// Write via a sibling temp file and rename, so a reader sees either the old
/// file or the new one and never a half-written one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!("{name}.tmp{}", std::process::id()));
    let result = (|| {
        let mut fh = fs::File::create(&tmp)?;
        fh.write_all(bytes)?;
        fh.sync_all().ok();
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::settle;
    use std::fs;

    #[test]
    fn an_old_folder_is_moved_whole() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(".kotoba");
        fs::create_dir_all(old.join("models")).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();
        let new = dir.path().join(".alkaline").join("kotoba");
        assert_eq!(settle(&new, std::slice::from_ref(&old)), new);
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "{}");
        assert!(new.join("models").is_dir());
        assert!(!old.exists());
    }

    #[test]
    fn a_new_folder_is_kept_and_the_old_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(".kotoba");
        let new = dir.path().join(".alkaline").join("kotoba");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "old").unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("config.json"), "new").unwrap();
        assert_eq!(settle(&new, std::slice::from_ref(&old)), new);
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), "old");
    }

    #[test]
    fn with_neither_the_new_folder_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(".kotoba");
        let new = dir.path().join(".alkaline").join("kotoba");
        assert_eq!(settle(&new, &[old]), new);
        assert!(!new.exists());
    }

    #[test]
    fn a_move_that_cannot_happen_keeps_the_old_folder() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(".kotoba");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();
        // The studio's folder is a file, so nothing can go in it.
        fs::write(dir.path().join(".alkaline"), "").unwrap();
        let new = dir.path().join(".alkaline").join("kotoba");
        assert_eq!(settle(&new, std::slice::from_ref(&old)), old);
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), "{}");
    }

    /// What a person chose stays, whatever became of another value.
    #[test]
    fn one_value_that_cannot_be_read_takes_no_other_with_it() {
        #[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default)]
        struct In {
            size: f32,
            name: String,
        }
        #[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default)]
        struct All {
            out: Option<bool>,
            place: Option<[f32; 2]>,
            app: In,
        }
        let read: All = super::taken(serde_json::json!({ "out": true, "place": "left", "app": { "size": "large", "name": "a" }, "gone": 1 }));
        assert_eq!(read, All { out: Some(true), place: None, app: In { size: 0., name: "a".into() } });
        assert_eq!(super::taken::<All>(serde_json::to_value(&read).unwrap()), read);
        assert_eq!(super::taken::<All>(serde_json::json!([1])), All::default());
    }
}
