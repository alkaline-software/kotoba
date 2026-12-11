//! What the person tells dictation, kept as files: the preferences
//! post-processing follows, the terms written as saved, and the words
//! never written.
//!
//! The three are files of fixed names (`preferences.md`, `terms.toml`,
//! `avoid.toml`) in one folder: Kotoba's own, `~/.alkaline/kotoba/writing`,
//! or any folder the person chose (`app.writing_folder`), such as one in
//! a repository kept the same across their Macs. A file the folder lacks
//! is empty until something is written to it.
//!
//! They are kept as Onyx keeps a note, which is Obsidian's way: a file is
//! written whole, a temp file and a rename (`write`), never in place; the
//! folder is watched while the settings are open (`watch`), and a change
//! another app made is taken in, joined with what was typed and not yet
//! written (`merge`). When the window writes is the window's
//! (`Kotoba::save_preferences`). A list is TOML,
//! one array of strings (`terms = ["Kestrel", "Acme Cloud"]`), and is
//! read from a plain list too: a word a line, or between commas.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::{AppConfig, Config};
use crate::paths;

/// One of the three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Preferences,
    Terms,
    Avoid,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Preferences, Part::Terms, Part::Avoid];

    /// Its file's name in Kotoba's folder, and the name an export is
    /// offered under.
    pub fn file_name(self) -> &'static str {
        match self {
            Part::Preferences => "preferences.md",
            Part::Terms => "terms.toml",
            Part::Avoid => "avoid.toml",
        }
    }

    /// The key of a list's array in its TOML.
    fn key(self) -> &'static str {
        match self {
            Part::Preferences => "preferences",
            Part::Terms => "terms",
            Part::Avoid => "avoid",
        }
    }
}

/// Kotoba's own folder for the three, the default.
pub fn default_dir() -> PathBuf {
    paths::root().join("writing")
}

/// Kotoba's own file of a part.
pub fn own(part: Part) -> PathBuf {
    default_dir().join(part.file_name())
}

/// The person's folder in use in place of Kotoba's, when there is one.
pub fn chosen_dir(app: &AppConfig) -> Option<PathBuf> {
    let path = app.writing_folder.trim();
    (!path.is_empty()).then(|| paths::expand_tilde(path))
}

/// The folder the three are read from and written to.
pub fn dir(app: &AppConfig) -> PathBuf {
    chosen_dir(app).unwrap_or_else(default_dir)
}

/// The file a part is read from and written to.
pub fn file(part: Part, app: &AppConfig) -> PathBuf {
    dir(app).join(part.file_name())
}

/// The folder used from now on: `None` for Kotoba's own. A folder
/// chosen is kept to be offered again (`writing_folder_last`).
pub fn choose_dir(to: Option<&Path>) -> io::Result<()> {
    let to = to.map(|p| p.display().to_string());
    Config::edit(move |c| {
        if let Some(path) = &to {
            c.app.writing_folder_last = path.clone();
        }
        c.app.writing_folder = to.unwrap_or_default();
    })
}

/// A path as a person reads it: the home folder as `~`.
pub fn shown(path: &Path) -> String {
    match path.strip_prefix(paths::home()) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// The three as they are on disk now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    pub preferences: String,
    pub terms: Vec<String>,
    pub avoid: Vec<String>,
}

impl Told {
    pub fn words(&self, part: Part) -> &[String] {
        match part {
            Part::Terms => &self.terms,
            Part::Avoid => &self.avoid,
            Part::Preferences => &[],
        }
    }
}

/// The three read from the files in use. A file that cannot be read is
/// empty.
pub fn load(app: &AppConfig) -> Told {
    Told { preferences: fs::read_to_string(file(Part::Preferences, app)).unwrap_or_default(), terms: read_words(&file(Part::Terms, app)), avoid: read_words(&file(Part::Avoid, app)) }
}

fn read_words(path: &Path) -> Vec<String> {
    fs::read_to_string(path).map(|text| words_in(&text)).unwrap_or_default()
}

/// The words in a list's text: TOML's first array of strings, or else a
/// word a line, or between commas, a Markdown list's dash and a heading
/// passed over. Each once, the first spelling kept.
pub fn words_in(text: &str) -> Vec<String> {
    let found: Vec<String> = match text.parse::<toml_edit::DocumentMut>() {
        Ok(doc) => doc.iter().find_map(|(_, item)| item.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())).unwrap_or_default(),
        Err(_) => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#'))
            .flat_map(|l| l.trim_start_matches(['-', '*', '+']).split([',', '，', '、']).map(str::to_string).collect::<Vec<_>>())
            .collect(),
    };
    let mut words: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for word in found {
        let word = word.trim().trim_matches(['"', '\'', '“', '”']).trim().to_string();
        if !word.is_empty() && seen.insert(word.to_lowercase()) {
            words.push(word);
        }
    }
    words
}

/// A list as its TOML, a word a line. `before`, the file's text as it was,
/// keeps what else the person wrote in it (a comment, the array's name).
pub fn words_toml(part: Part, words: &[String], before: Option<&str>) -> String {
    let mut doc = before.and_then(|t| t.parse::<toml_edit::DocumentMut>().ok()).unwrap_or_default();
    let key = doc.iter().find(|(_, item)| item.is_array()).map(|(k, _)| k.to_string()).unwrap_or_else(|| part.key().to_string());
    let mut array = toml_edit::Array::new();
    for word in words {
        array.push_formatted(toml_edit::Value::from(word.as_str()).decorated("\n  ", ""));
    }
    if !words.is_empty() {
        array.set_trailing_comma(true);
        array.set_trailing("\n");
    }
    doc[key.as_str()] = toml_edit::value(array);
    doc.to_string()
}

/// The preferences written to the file in use.
pub fn save_preferences(app: &AppConfig, text: &str) -> io::Result<()> {
    write(&file(Part::Preferences, app), text)
}

/// A list written to the file in use, keeping what else is in it.
pub fn save_words(part: Part, app: &AppConfig, words: &[String]) -> io::Result<()> {
    let path = file(part, app);
    let before = fs::read_to_string(&path).ok();
    write(&path, &words_toml(part, words, before.as_deref()))
}

/// The preferences written over `base`, what the file held when last
/// read or written: when it holds another text now, from another app
/// and not yet read, the two are joined (`merge::merge`) and the joined
/// written, so an edit made elsewhere is never written over. A file gone
/// is no edit. Gives back what the file holds after, and whether it was
/// joined.
pub fn save_preferences_over(app: &AppConfig, base: &str, mine: &str) -> io::Result<(String, bool)> {
    let path = file(Part::Preferences, app);
    let theirs = fs::read_to_string(&path).unwrap_or_else(|_| base.to_string());
    if theirs == mine {
        return Ok((theirs, false));
    }
    let (text, joined) = if theirs == base { (mine.to_string(), false) } else { (crate::merge::merge(base, mine, &theirs).0, true) };
    write(&path, &text)?;
    Ok((text, joined))
}

/// A list written over `base`, as the preferences are: a word another app
/// added since is kept, and one it took out stays out, a word's
/// capitals aside. Gives back the list written, and whether it was joined.
pub fn save_words_over(part: Part, app: &AppConfig, base: &[String], mine: &[String]) -> io::Result<(Vec<String>, bool)> {
    let path = file(part, app);
    let before = fs::read_to_string(&path).ok();
    let mut words = mine.to_vec();
    let mut joined = false;
    if let Some(theirs) = before.as_deref().map(words_in).filter(|t| t != base) {
        let has = |list: &[String], w: &str| list.iter().any(|x| x.to_lowercase() == w.to_lowercase());
        let kept = words.len();
        words.retain(|w| has(&theirs, w) || !has(base, w));
        joined |= words.len() != kept;
        for w in &theirs {
            if !has(base, w) && !has(&words, w) {
                words.push(w.clone());
                joined = true;
            }
        }
    }
    write(&path, &words_toml(part, &words, before.as_deref()))?;
    Ok((words, joined))
}

/// Written whole, through a temp file beside it and a rename, so another
/// app reading it, or a sync, sees the old file or the new one and never
/// half. A folder no longer there is never made again by a write, as
/// Onyx's `vault::write` refuses to, but Kotoba's own, which is its to
/// make.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.is_dir() && dir != default_dir() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "its folder is no longer there"));
        }
    }
    paths::write_atomic(path, text.as_bytes())
}

/// What watches the folder: it watches while it is kept.
pub type Watcher = notify::RecommendedWatcher;

/// The folder watched for a change to one of the three, by another app or
/// by Kotoba's own write, which the window knows by what it wrote last.
/// `on_change` is called on the watcher's thread. A read, or a file's
/// times, rights or extended attributes (which iCloud and Spotlight touch
/// all day) are no change, as Onyx's `vault::quiet` has it. The folder
/// alone, not what is in its folders: a write is a rename, which the
/// system reports in the folder.
pub fn watch(dir: &Path, on_change: impl Fn() + Send + 'static) -> Result<Watcher, String> {
    use notify::Watcher as _;
    let names: Vec<&'static str> = Part::ALL.iter().map(|p| p.file_name()).collect();
    let mut watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_) | notify::EventKind::Modify(notify::event::ModifyKind::Metadata(_))) {
            return;
        }
        if ev.paths.iter().any(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.contains(&n))) {
            on_change();
        }
    })
    .map_err(|e| e.to_string())?;
    watcher.watch(dir, notify::RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
    Ok(watcher)
}

/// A file's content taken into the one in use: the preferences replaced
/// by its text, a list joined by its words that are not in it yet.
pub fn import(part: Part, app: &AppConfig, from: &Path) -> io::Result<()> {
    let text = fs::read_to_string(from)?;
    match part {
        Part::Preferences => save_preferences(app, &text),
        _ => {
            let mut words = load(app).words(part).to_vec();
            for word in words_in(&text) {
                if !words.iter().any(|w| w.to_lowercase() == word.to_lowercase()) {
                    words.push(word);
                }
            }
            save_words(part, app, &words)
        }
    }
}

/// The file in use copied to `to`, as it is: where the save panel
/// pointed, the person's choice, so written there whole whatever the rule
/// for the folder in use.
pub fn export(part: Part, app: &AppConfig, to: &Path) -> io::Result<()> {
    let from = file(part, app);
    let text = match fs::read_to_string(&from) {
        Ok(text) => text,
        Err(_) if part == Part::Preferences => String::new(),
        Err(_) => words_toml(part, &[], None),
    };
    paths::write_atomic(to, text.as_bytes())
}

/// Kotoba's three files made, at launch: what the settings held before
/// the files moved into them (`clean_prompt`, `dictate_terms`,
/// `dictate_avoid` in `config.json`), or nothing, so the folder always
/// holds all three. A file there already is left as it is. Read from the
/// file as it is on disk, since the settings no longer know the old
/// names.
pub fn settle() {
    let before = paths::read_json(&paths::config_file()).unwrap_or_default();
    let app = &before["app"];
    let list = |name: &str| -> Vec<String> { app[name].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    for part in Part::ALL {
        let path = own(part);
        if path.exists() {
            continue;
        }
        let text = match part {
            Part::Preferences => app["clean_prompt"].as_str().unwrap_or_default().to_string(),
            Part::Terms => words_toml(part, &list("dictate_terms"), None),
            Part::Avoid => words_toml(part, &list("dictate_avoid"), None),
        };
        if let Err(e) = write(&path, &text) {
            eprintln!("kotoba: could not write {}: {e}", path.display());
        }
    }
}
