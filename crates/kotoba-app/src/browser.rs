//! The file browser: the panel that asks for a file, a folder or a place to
//! save, the studio's own (`crates/file-browser`, one source for every
//! product), with what is Kotoba's of it: the language, where its state is
//! kept, and which names each asking takes. The person may have the
//! system's in its place (Settings, Files).

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use file_browser::{Ask, Host, Kept, Want};
use gpui::{App, Div, InteractiveElement as _, Stateful, Window};
use kotoba_core::{paths, told::Part};
use serde::{Deserialize, Serialize};

use crate::i18n::t;
use crate::sys;

/// `file_browser` in the settings, for the system's.
pub const SYSTEM: &str = "system";

/// Which of the two it is: asked while the app itself is at work, so it is
/// not read out of it.
static IS_SYSTEM: AtomicBool = AtomicBool::new(false);

pub fn take(kind: &str) {
    IS_SYSTEM.store(kind == SYSTEM, Ordering::Relaxed);
}

pub fn install(cx: &mut App) {
    file_browser::install(Rc::new(Kotoba), cx);
    cx.bind_keys(file_browser::key_bindings());
}

/// What the panel remembers from one launch to the next, in
/// `state/ui.json`. A file that cannot be read is the defaults.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct UiState {
    browser: Kept,
}

fn file() -> PathBuf {
    paths::state_dir().join("ui.json")
}

struct Kotoba;

impl Host for Kotoba {
    fn app(&self) -> &'static str {
        "Kotoba"
    }

    fn language(&self) -> &'static str {
        crate::i18n::lang()
    }

    fn hold(&self) -> PathBuf {
        paths::state_dir().join("held")
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        sys::trash(path)
    }

    fn reveal(&self, path: &Path) {
        sys::reveal(path);
    }

    fn kept(&self) -> Kept {
        paths::read_as::<UiState>(&file()).browser
    }

    fn keep(&self, kept: Kept, _: &mut App) {
        if let Ok(v) = serde_json::to_value(UiState { browser: kept }) {
            if let Err(e) = paths::write_json(&file(), &v) {
                eprintln!("kotoba: the file browser's state: {e}");
            }
        }
    }

    fn system(&self, _: &App) -> bool {
        // The system's own dialog comes in front, whatever the app is.
        IS_SYSTEM.load(Ordering::Relaxed) && !sys::behind()
    }

    fn root(&self, panel: Stateful<Div>) -> Stateful<Div> {
        panel.on_action(|_: &crate::kotoba::CloseWindow, window, _| window.remove_window())
    }

    fn opened(&self, window: &mut Window) {
        if sys::apart() {
            sys::keep_on_top(window);
        }
    }

    fn comes_forward(&self) -> bool {
        !crate::sys::behind()
    }
}

/// The one chosen; none where the person let it be.
async fn one(answer: file_browser::Answer) -> Option<PathBuf> {
    answer.await.ok()??.files().into_iter().next()
}

/// A file to take a part from.
pub fn import(part: Part, cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    one(file_browser::ask(Ask::new("import", Want::Files { many: false }, t("Import"), "icons/file-import.svg", t("Import")).takes(move |name| holds(part, name)), cx))
}

/// A place for a copy of a part's file.
pub fn export(part: Part, cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let start = paths::home().join("Documents");
    one(file_browser::ask(Ask::new("export", Want::Save { name: part.file_name().into() }, t("Export"), "icons/file-export.svg", t("Export")).start(Some(start)), cx))
}

/// A place for a copy of a dictation's recording.
pub fn recording(name: String, cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let start = paths::home().join("Documents");
    one(file_browser::ask(Ask::new("recording", Want::Save { name }, t("Save Recording"), "icons/file-export.svg", t("Save")).start(Some(start)), cx))
}

/// The folder the preferences and the lists are kept in, beginning at the
/// one in use.
pub fn folder(now: Option<PathBuf>, cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    one(file_browser::ask(Ask::new("folder", Want::Folder, t("Choose Folder"), "icons/folder-open.svg", t("Choose")).start(now), cx))
}

/// Whether a file of this name can hold a part: words in plain text, which
/// a list may have in a table too.
fn holds(part: Part, name: &str) -> bool {
    let Some((_, end)) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) else { return true };
    let plain = ["md", "markdown", "qmd", "txt", "text", "toml"];
    plain.iter().any(|e| e.eq_ignore_ascii_case(end)) || part != Part::Preferences && end.eq_ignore_ascii_case("csv")
}

#[cfg(test)]
mod tests {
    use super::{holds, Part};

    #[test]
    fn a_file_is_taken_by_its_name() {
        assert!(holds(Part::Preferences, "How I Write.MD") && holds(Part::Terms, "terms.toml") && holds(Part::Avoid, "words"));
        assert!(holds(Part::Terms, "words.csv") && !holds(Part::Preferences, "words.csv") && !holds(Part::Terms, "words.pdf"));
    }
}
