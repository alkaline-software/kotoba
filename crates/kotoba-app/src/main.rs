//! Kotoba (言葉): dictation anywhere on this Mac. A key pressed in any
//! app starts it, a local model writes down what was said, and the words
//! are pasted where the cursor is. A menu bar app: a click on its item
//! opens the settings window, Kotoba's only window, and the other click
//! its menu. It runs on macOS alone.

mod act;
mod agent;
#[allow(dead_code)] // the studio's, one file in every product
mod ambient;
mod assets;
mod browser;
mod controls;
mod fonts;
mod glow;
mod history;
mod i18n;
mod kotoba;
mod licenses;
mod look;
mod pill;
mod player;
#[allow(dead_code)] // the studio's, one file in every product
mod scroll;
mod settings;
mod sys;
mod widgets;
mod writes;

use gpui::*;
use i18n::{t, tf};
use kotoba_core::config::AppConfig;
use kotoba::{CloseWindow, Control, Dictate, Escape, Find, Kotoba, KEY_CONTEXT};

actions!(kotoba_app, [Quit, OpenSettings, Hide, HideOthers, ShowAll, Minimize, Zoom, About, CheckUpdates, ReleaseNotes, ReportProblem, CopyLast]);

/// The app's one `Kotoba`, for an action that reached no view.
struct App_(Entity<Kotoba>);

impl Global for App_ {}

fn key_bindings() -> Vec<KeyBinding> {
    let mut keys = vec![
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-h", Hide, None),
        KeyBinding::new("secondary-alt-h", HideOthers, None),
        KeyBinding::new("secondary-w", CloseWindow, None),
        KeyBinding::new("secondary-m", Minimize, None),
        KeyBinding::new("escape", Escape, Some(KEY_CONTEXT)),
        KeyBinding::new("secondary-f", Find, Some(KEY_CONTEXT)),
        // The same action as a field's, which has it first.
        KeyBinding::new("secondary-z", gpui_component::input::Undo, Some(KEY_CONTEXT)),
    ];
    // Dictation starts and stops on the key the settings give it, one
    // global binding, while Kotoba is in front; the event tap has it in
    // every other app (`sys::outside_keys`). A tap of modifiers alone is
    // no binding: `Kotoba` watches for it.
    let app = with_keys(kotoba_core::config::Config::load().app);
    keys.extend(stroke(&app.dictate_key).map(|_| KeyBinding::new(&app.dictate_key, Dictate, None)));
    keys.extend(stroke(&app.control_key).map(|_| KeyBinding::new(&app.control_key, Control, None)));
    keys
}

/// The settings with two keys that can be pressed: one that is neither a
/// binding nor a tap this version knows (a file written by hand, or by a
/// later version) is the first one, which may be either itself.
pub fn with_keys(mut app: AppConfig) -> AppConfig {
    let first = AppConfig::default();
    for (key, first) in [(&mut app.dictate_key, first.dictate_key), (&mut app.control_key, first.control_key)] {
        if kotoba_core::dictate::tap(key).is_none() && stroke(key).is_none() {
            *key = first;
        }
    }
    // The first key may be the other's by choice: control moves aside.
    if app.dictate_key == app.control_key {
        app.control_key = kotoba_core::config::EARLIER_CONTROL_KEY.into();
    }
    app
}

/// Dictation's key or control's as a key gpui binds and the tap over other
/// apps matches; none for modifiers tapped alone (`dictate::tap`), which
/// `Kotoba` watches for.
pub fn stroke(key: &str) -> Option<Keystroke> {
    if key.starts_with(kotoba_core::dictate::TAP_PREFIX) {
        return None;
    }
    Keystroke::parse(key).ok().filter(|k| !k.key.is_empty())
}

/// Control moved from the key `old` to `new`, as `move_dictate_key`.
pub fn move_control_key(old: &str, new: &str, cx: &mut App) {
    let old = stroke(old).map(|_| KeyBinding::new(old, NoAction, None));
    let new = stroke(new).map(|_| KeyBinding::new(new, Control, None));
    cx.bind_keys(old.into_iter().chain(new));
}

/// Dictation moved from the key `old` to `new`, at once: the old key's
/// binding is put out by a later one to nothing, which gpui ranks above
/// it, and the new key is bound after that.
pub fn move_dictate_key(old: &str, new: &str, cx: &mut App) {
    let old = stroke(old).map(|_| KeyBinding::new(old, NoAction, None));
    let new = stroke(new).map(|_| KeyBinding::new(new, Dictate, None));
    cx.bind_keys(old.into_iter().chain(new));
}

/// The action a key already has in the app, by its name, when it has
/// one: a key for dictation must be one nothing else has.
pub fn key_taken(binding: &str) -> Option<&'static str> {
    let asked = Keystroke::parse(binding).ok()?.unparse(gpui::OperatingSystem::Mac);
    key_bindings().into_iter().filter(|b| b.action().name() != Dictate.name() && b.action().name() != Control.name()).find(|b| b.keystrokes().len() == 1 && b.keystrokes()[0].unparse(gpui::OperatingSystem::Mac) == asked).map(|b| b.action().name())
}

/// The menus at the screen's top, there while the settings window is open
/// and Kotoba is in the Dock (`sys::in_dock`), in the language in use.
fn app_menus() -> Vec<Menu> {
    use gpui_component::input;
    let menu = |name: &str, items: Vec<MenuItem>| Menu { name: name.to_string().into(), items, disabled: false };
    vec![
        menu(
            "Kotoba",
            vec![
                MenuItem::action(t("About Kotoba"), About),
                MenuItem::action(t("Check for Updates…"), CheckUpdates),
                MenuItem::separator(),
                MenuItem::action(t("Settings…"), OpenSettings),
                MenuItem::separator(),
                MenuItem::action(t("Hide Kotoba"), Hide),
                MenuItem::action(t("Hide Others"), HideOthers),
                MenuItem::action(t("Show All"), ShowAll),
                MenuItem::separator(),
                MenuItem::action(t("Quit Kotoba"), Quit),
            ],
        ),
        menu(t("File"), vec![MenuItem::action(t("Close Window"), CloseWindow)]),
        menu(
            t("Edit"),
            vec![
                MenuItem::os_action(t("Undo"), input::Undo, OsAction::Undo),
                MenuItem::os_action(t("Redo"), input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(t("Cut"), input::Cut, OsAction::Cut),
                MenuItem::os_action(t("Copy"), input::Copy, OsAction::Copy),
                MenuItem::os_action(t("Paste"), input::Paste, OsAction::Paste),
                MenuItem::os_action(t("Select All"), input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(t("Copy Last Dictation"), CopyLast),
            ],
        ),
        menu(t("Window"), vec![MenuItem::action(t("Minimize"), Minimize), MenuItem::action(t("Zoom"), Zoom)]),
        menu(t("Help"), vec![MenuItem::action(t("Release Notes"), ReleaseNotes), MenuItem::action(t("Report a Problem…"), ReportProblem)]),
    ]
}

/// The menus put in place, made again when the language changes, and the
/// Window and Help menus named to the system, which fills them in.
pub fn set_menus(cx: &mut App) {
    cx.set_menus(app_menus());
    sys::name_window_menu(t("Window"));
    sys::name_help_menu(t("Help"));
}

/// The menu bar item's menu: the last dictation to copy, when there is one
/// (`last`); each section of the settings with the rail's icon; the look
/// for a newer version, or the one that waits (`found`), with About; Quit.
pub fn menu_lines(last: bool, found: Option<&str>) -> Vec<sys::MenuLine> {
    let line = |key: &'static str, title: String, icon: &str| sys::MenuLine { key, title, icon: assets::Assets.load(icon).ok().flatten().unwrap_or_default(), keys: "", gap: false, live: true };
    let mut lines = vec![sys::MenuLine { live: last, ..line("copy-last", t("Copy Last Dictation").into(), "icons/copy.svg") }];
    for (ix, &(key, title, icon)) in kotoba::SECTIONS.iter().enumerate() {
        if key == "about" {
            let (title, icon) = match found {
                Some(v) => (tf("Update to {v}", &[("v", &v)]), "icons/download.svg"),
                None => (t("Check for Updates…").to_string(), "icons/refresh.svg"),
            };
            lines.push(sys::MenuLine { gap: true, ..line("update", title, icon) });
        }
        lines.push(sys::MenuLine { gap: ix == 0, ..line(key, t(title).into(), icon) });
    }
    lines.push(sys::MenuLine { keys: "q", gap: true, ..line("quit", t("Quit Kotoba").into(), "icons/logout.svg") });
    lines
}

/// What an action asks of the app's one `Kotoba`.
fn with_kotoba(cx: &mut App, f: impl FnOnce(&mut Kotoba, &mut Context<Kotoba>)) {
    if let Some(k) = cx.try_global::<App_>().map(|a| a.0.clone()) {
        k.update(cx, f);
    }
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    let Some(w) = cx.active_window() else { return };
    cx.defer(move |cx| {
        let _ = w.update(cx, |_, window, _| f(window));
    });
}

fn main() {
    // A first launch is one with no settings written yet: it opens the
    // settings on Permissions when something is still to be given.
    let first = !kotoba_core::paths::config_file().exists();
    // A run a script drives leaves the person's clipboard alone.
    if sys::apart() {
        // SAFETY: nothing else has been started that reads the environment.
        unsafe { std::env::set_var("GPUI_OWN_PASTEBOARD", "1") };
    }
    let mut app = gpui_platform::application().with_assets(assets::Assets);
    if sys::behind() {
        // Not in the Dock for a moment either, as gpui starts.
        app = app.with_windowing(WindowingRequest::Headless);
    }
    // Opened again from Finder or Spotlight while running: the settings.
    app.on_reopen(|cx| {
        with_kotoba(cx, |k, cx| k.show_settings(None, cx));
    });
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::tooltip::set_label(|text, window, cx| widgets::tip(text, window, cx));
        i18n::set(&i18n::chosen());
        sys::stay_in_menu_bar();
        sys::stay_behind();
        sys::hover_only_in_sight();
        // One Kotoba at a time, the one opened last, before this one's tap
        // takes the key. A probe copy, with a home of its own, leaves the
        // others be.
        if std::env::var_os("KOTOBA_HOME").is_none() && !sys::behind() {
            sys::end_other_kotobas();
        }
        // Written once, so the next launch is not a first one, and before
        // anything else is put in the folder: what is in one with no
        // settings says Kotoba was used before (`Config::load`).
        if first {
            let _ = kotoba_core::config::Config::edit(|_| {});
        }
        // The preferences, terms and words to avoid in their files, made
        // from the settings that held them before v0.2.0. Before any edit
        // of the settings there are, which drops those.
        kotoba_core::told::settle();
        // Whisper's models, taken out in v0.2.0: their files deleted and a
        // setting that names one moved to a model offered.
        kotoba_core::dictate::retire();
        kotoba_core::config::Config::settle_keys();
        let cfg = kotoba_core::config::Config::load();
        fonts::install(cx);
        look::install(cx);
        look::apply(&cfg.app.appearance, None, cx);

        let kotoba = cx.new(Kotoba::new);
        cx.set_global(App_(kotoba.clone()));

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &Hide, cx| cx.hide());
        // The other apps are not for a copy out of the person's way to touch.
        if !sys::behind() {
            cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
            cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        }
        cx.on_action(|_: &OpenSettings, cx| with_kotoba(cx, |k, cx| k.show_settings(None, cx)));
        cx.on_action(|_: &About, cx| with_kotoba(cx, |k, cx| k.show_settings(Some("about"), cx)));
        cx.on_action(|_: &CheckUpdates, cx| with_kotoba(cx, |k, cx| k.ask_updates(cx)));
        cx.on_action(|_: &CopyLast, cx| with_kotoba(cx, |k, cx| k.copy_last(cx)));
        cx.on_action(|_: &ReleaseNotes, _| crate::sys::open(&kotoba_core::update::release_page(kotoba_core::update::current_version())));
        cx.on_action(|_: &ReportProblem, _| crate::sys::open(&format!("{}/issues", kotoba_core::update::repo_page())));
        // ⌘W closes the settings; a sheet over them is the window's own
        // to close first, by Escape.
        cx.on_action(|_: &CloseWindow, cx| with_active_window(cx, |w| w.remove_window()));
        cx.on_action(|_: &Minimize, cx| with_active_window(cx, |w| w.minimize_window()));
        cx.on_action(|_: &Zoom, cx| with_active_window(cx, |w| w.zoom_window()));
        // The key, pressed while no view heard it.
        cx.on_action(|_: &Dictate, cx| with_kotoba(cx, |k, cx| k.toggle_dictation(cx)));
        cx.on_action(|_: &Control, cx| with_kotoba(cx, |k, cx| k.toggle_control(cx)));
        // ggml aborts the process at exit while a model holds the GPU's
        // memory, so each is let go first, what is being written given up
        // on and waited for.
        cx.on_app_quit(|cx| {
            with_kotoba(cx, |k, cx| {
                // Typing not yet written goes to its file first.
                k.save_preferences(cx);
                k.finish_told_jobs();
                k.stop_writing();
            });
            kotoba_core::dictate::unload();
            kotoba_core::clean::unload();
            async {}
        })
        .detach();
        browser::take(&cfg.app.file_browser);
        browser::install(cx);
        cx.bind_keys(key_bindings());
        set_menus(cx);

        // The menu bar item: one click opens the settings, the other
        // shows its menu (`menu_lines`).
        let mut picks = sys::menu_bar(&menu_lines(false, None), cfg.app.bar_swap, cfg.app.bar_icon);
        let k = kotoba.clone();
        cx.spawn(async move |cx| {
            use futures::StreamExt as _;
            while let Some(pick) = picks.next().await {
                let _ = k.update(cx, |k, cx| match pick {
                    sys::MenuPick::Settings => k.show_settings(None, cx),
                    sys::MenuPick::Line("quit") => cx.quit(),
                    sys::MenuPick::Line("copy-last") => k.copy_last(cx),
                    sys::MenuPick::Line("update") => k.ask_updates(cx),
                    sys::MenuPick::Line(section) => k.show_settings(Some(section), cx),
                });
            }
        })
        .detach();

        kotoba.update(cx, |k, _| k.name_menu());

        // `KOTOBA_SETTINGS=<section>` opens the settings on that section;
        // the first launch opens them where the permissions are given.
        let asked = std::env::var("KOTOBA_SETTINGS").ok();
        kotoba.update(cx, |k, cx| {
            if let Some(section) = asked {
                let section = kotoba::section_named(&section);
                k.show_settings(section.or(Some("general")), cx);
            } else if first && !(crate::sys::trusted() && crate::sys::mic() == sys::Mic::Allowed) {
                k.show_settings(Some("general"), cx);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's glob brings its own `test` attribute.
    use super::{stroke, with_keys};
    use crate::widgets::dictate_key_signs;
    use kotoba_core::{config::AppConfig, dictate};

    /// The first keys are ones the app can use: two taps, which no binding
    /// and no key of the tap over other apps is made for.
    #[test]
    fn the_first_keys_can_be_pressed() {
        let first = AppConfig::default();
        for (key, signs) in [(&first.dictate_key, "Right ⌘"), (&first.control_key, "Right ⌥")] {
            assert!(dictate::tap(key).is_some() && stroke(key).is_none());
            assert_eq!(dictate_key_signs(key), signs);
            assert!(!crate::kotoba::key_has_use(key), "the Mac has no use for it alone");
        }
        assert_ne!(first.dictate_key, first.control_key);
    }

    /// A key that is none this version can read is the first one, and one
    /// that is stays, a binding or a tap.
    #[test]
    fn a_key_that_cannot_be_read_is_the_first() {
        let first = AppConfig::default();
        let read = |dictate: &str, control: &str| {
            let app = with_keys(AppConfig { dictate_key: dictate.into(), control_key: control.into(), ..AppConfig::default() });
            (app.dictate_key, app.control_key)
        };
        for lost in ["", "tap:right-hand"] {
            assert_eq!(read(lost, lost), (first.dictate_key.clone(), first.control_key.clone()), "{lost:?}");
        }
        // One lost, and the other on its first key by choice: still two keys.
        assert_eq!(read("tap:right-alt", ""), ("tap:right-alt".into(), "secondary-alt-k".into()));
        assert_eq!(read("", "tap:right-cmd"), ("tap:right-cmd".into(), "secondary-alt-k".into()));
        assert_eq!(read("secondary-shift-d", "tap:fn"), ("secondary-shift-d".into(), "tap:fn".into()));
        assert_eq!(read("f13", "secondary-alt-k"), ("f13".into(), "secondary-alt-k".into()));
    }
}
