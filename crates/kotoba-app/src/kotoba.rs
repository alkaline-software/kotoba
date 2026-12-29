//! The app: one `Kotoba` for the process's life. It runs dictation from
//! the shortcut, in whatever app is in front, and it is what the settings
//! window draws while that window is open (`settings.rs`). The window
//! comes and goes; dictation does not go with it, so nothing here waits on
//! a window: its work runs on the app's own clock.
//!
//! Dictation is Emaki's, lifted from its workbench with the composer taken
//! out: the words always go to the app in front, by a paste, and the pill
//! at the top of the screen is the only sign that it is on
//! (`docs/dictation.md`).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::*;
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::Root;
use kotoba_core::config::Config;
use kotoba_core::{dictate, told, update};

use crate::i18n::{t, tf};
use crate::history::History;
use crate::scroll::Scrollers;
use settings_panel::{Said, LEAST, SIZE};
use crate::writes::{Escaped, Writes, LONG};
use crate::widgets::{binding_signs, dictate_key_signs, Flyout, Glide, Motion, FOLD_ANIM};

/// The settings' sections, in the rail's order: key, name, icon. What every
/// product has is the same in all of them (`settings_panel::amiss`).
pub const SECTIONS: &[(&str, &str, &str)] = &[
    ("general", "General", "icons/settings.svg"),
    ("dictation", "Dictation", "icons/microphone.svg"),
    ("control", "Control", "icons/device-desktop.svg"),
    ("models", "Models", "icons/cpu.svg"),
    ("about", "About", "icons/info.svg"),
];

/// What the system's settings call the list Accessibility is given in.
pub fn access_name() -> &'static str {
    if crate::sys::device_control() { t("Device Control and Data Access") } else { t("Accessibility") }
}

/// A section by its key. Files, from before, leads to General, where its rows
/// went.
pub fn section_named(key: &str) -> Option<&'static str> {
    let key = if key == "files" { "general" } else { key };
    SECTIONS.iter().find(|(k, _, _)| *k == key).map(|(k, _, _)| *k)
}

/// Dictation's two sounds, Emaki's own (`scripts/dictate-sounds.py`): a
/// chime of two notes rising as it starts to listen, and falling as it
/// stops. A short system sound was tried and read as the Mac's alert.
const DICTATE_START: &[u8] = include_bytes!("../assets/sounds/dictate-start.wav");
const DICTATE_STOP: &[u8] = include_bytes!("../assets/sounds/dictate-stop.wav");
/// Control's own (`scripts/control-sounds.R`): a low tap, then a higher
/// one as it starts to listen, and the other way round as it stops.
const CONTROL_START: &[u8] = include_bytes!("../assets/sounds/control-start.wav");
const CONTROL_STOP: &[u8] = include_bytes!("../assets/sounds/control-stop.wav");

/// How many of the microphone's last moments the pill's bars show.
const MIC_BARS: usize = crate::pill::BARS;

/// How long a notice stands at the head of the settings.
const NOTICE_FOR: Duration = Duration::from_secs(8);

/// A model unused this long is let go: each holds a gigabyte or more.
const IDLE_MODEL: Duration = Duration::from_secs(10 * 60);

/// The key context of the settings window, where Escape is bound.
pub const KEY_CONTEXT: &str = "Kotoba";

actions!(kotoba, [Dictate, Control, Escape, Find, CloseWindow]);

/// Which of the two keys a field, a list or a tap is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    Dictate,
    Control,
}

/// Where dictation is: listening while the person speaks, then the model
/// writing it down (`toggle_dictation`). Off a Mac it is never on.
pub enum Dictation {
    Off,
    /// The microphone asked for and not yet on.
    Starting,
    /// While what was said before may still be written (`Kotoba::writes`).
    Listening(dictate::Recorder),
    /// Nothing is listened to, and words are written, or a step of control's
    /// carried out.
    Writing,
}

/// The person's two lists of words, in Dictation: the terms written
/// their way, and the words never written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WordList {
    Terms,
    Avoid,
}

impl WordList {
    pub fn key(self) -> &'static str {
        match self {
            WordList::Terms => "terms",
            WordList::Avoid => "avoid",
        }
    }

    /// Its file's part.
    pub fn part(self) -> told::Part {
        match self {
            WordList::Terms => told::Part::Terms,
            WordList::Avoid => told::Part::Avoid,
        }
    }
}

/// The two halves of Models: the models that write down what is said,
/// and the ones that clean it up after.
#[derive(Clone, Copy, PartialEq)]
pub enum Lane {
    Speech,
    Clean,
}

impl Lane {
    pub fn models(self) -> &'static [dictate::Model] {
        match self {
            Lane::Speech => dictate::MODELS,
            Lane::Clean => kotoba_core::clean::MODELS,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Lane::Speech => "speech",
            Lane::Clean => "clean",
        }
    }
}

/// Which list a field opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PickFor {
    /// Dictation's key as a key pressed alone, chosen by its kind
    /// (`KeyGroup`): the More beside its field.
    DictateKey,
    /// Control's key, the same way.
    ControlKey,
    /// How long dictation's history keeps what it wrote.
    DictateKeep,
    /// The microphone dictation listens to.
    Mic,
    /// The window's language, at General's top.
    Language,
    /// What can be done with a part's file (File, at the part's head).
    File(told::Part),
    /// The folder the preferences and the lists are kept in.
    Folder,
    /// What can be done with one dictation, by when it was said: its More,
    /// or a right click on its row.
    Said(i64),
}

/// Whether the Mac may do something else with dictation's key, said
/// under its row: Fn, which can have a job of its own, and F1 to F12,
/// which on an Apple keyboard do what is printed on them unless Fn is
/// held. F13 to F20 have no other use.
pub fn key_has_use(key: &str) -> bool {
    dictate::tap(key).is_some_and(|t| t.key == "fn") || dictate::f_key(key).is_some_and(|n| n <= 12)
}

/// The kinds of key More offers for dictation, each a list of its own
/// beside More's: one modifier tapped alone, two tapped together, or an
/// F key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyGroup {
    One,
    Two,
    F,
}

impl KeyGroup {
    pub const ALL: [KeyGroup; 3] = [KeyGroup::One, KeyGroup::Two, KeyGroup::F];

    /// The kind a dictation key is, when More has it.
    pub fn of(key: &str) -> Option<KeyGroup> {
        match dictate::tap(key) {
            Some(tap) if tap.pair() => Some(KeyGroup::Two),
            Some(_) => Some(KeyGroup::One),
            None => dictate::f_key(key).map(|_| KeyGroup::F),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            KeyGroup::One => t("One Modifier"),
            KeyGroup::Two => t("Two Modifiers"),
            KeyGroup::F => t("F Keys"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            KeyGroup::One => "one",
            KeyGroup::Two => "two",
            KeyGroup::F => "f",
        }
    }
}

/// A field's list while it is open: every choice, the current one ticked,
/// by the field it hangs off.
#[derive(Clone)]
pub struct PickMenu {
    pub what: PickFor,
    pub rows: Rc<Vec<PickRow>>,
    pub current: String,
    /// The row of the one that is set, where the keys begin.
    pub on: Option<usize>,
    /// Where that field was as it opened, and what keeps the list by it since.
    pub by: Bounds<Pixels>,
    pub hung: Hung,
    pub serial: u32,
    /// When it was first drawn: its coming is drawn off this.
    pub born: Rc<Cell<Option<Instant>>>,
}

impl PickMenu {
    /// Whether it is More's list of kinds of key.
    pub fn keys(&self) -> bool {
        matches!(self.what, PickFor::DictateKey | PickFor::ControlKey)
    }
}

/// One choice on a list: its key, its name, and a line above it when it
/// is the first of another group.
#[derive(Clone)]
pub struct PickRow {
    pub key: String,
    pub name: String,
    pub rule: bool,
    /// An icon before the words: a list of things to do rather than of
    /// choices, drawn as a menu (`render_menu`). Empty on a list of
    /// choices.
    pub icon: &'static str,
    /// A language's flag, a picture before its letters.
    pub flag: &'static str,
}

/// What the settings say of updates: the check, what it found, and the
/// download and install as they go.
#[derive(Default)]
pub struct UpdateView {
    pub checking: bool,
    /// A check has come back since the button was pressed.
    pub answered: bool,
    /// The check under way is the daily one, which speaks only when it
    /// finds something.
    pub automatic: bool,
    pub available: Option<String>,
    pub error: String,
    pub installing: bool,
    pub install_error: String,
    pub progress: Option<(u64, Option<u64>)>,
    pub last_check: f64,
    /// Where the note beside "Updates" is in its time
    /// (`settings::passing`); `New` again at each new answer.
    pub said: std::cell::Cell<Said>,
}

/// What the update thread says as it goes.
enum UpdateEvent {
    Checked(Result<String, String>),
    Downloading { done: u64, total: Option<u64> },
    Installing,
    Relaunch,
    InstallFailed(String),
}

/// A line at the head of the settings: something done or refused.
#[derive(Clone)]
pub struct Notice {
    pub words: SharedString,
    pub error: bool,
    pub at: Instant,
}

/// How long after the first change not yet written the preferences are
/// written, as Onyx writes a note and Obsidian does.
const SAVE_AFTER: Duration = Duration::from_secs(2);

/// A job for a thread of its own (`jobs_thread`).
type ToldJob = Box<dyn FnOnce() + Send>;

/// A thread for jobs one after another, in the order sent: the files' and
/// the writer's.
fn jobs_thread(name: &str) -> std::sync::mpsc::Sender<ToldJob> {
    let (tx, rx) = std::sync::mpsc::channel::<ToldJob>();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                job();
            }
        })
        .expect("a thread of our own");
    tx
}

/// The writer's thread, at the priority of what the person waits for.
fn writer() -> std::sync::mpsc::Sender<ToldJob> {
    let jobs = jobs_thread("writer");
    let _ = jobs.send(Box::new(crate::sys::waited_for));
    jobs
}

pub struct Kotoba {
    pub cfg: Config,
    /// The preferences, terms and words to avoid, as their files held
    /// them when last read (`told`): at launch, as dictation or control
    /// starts, and when the window comes back.
    pub told: told::Told,
    /// What is told changed from outside the Preferences field (a file
    /// used, imported, edited elsewhere): the field takes it at the next
    /// draw.
    pub told_reload: bool,
    /// The three as last written or read: what a change on the disk is
    /// told from, and the base a merge joins two sides against (Onyx's
    /// `Tab::saved`). Kotoba's own write coming back is no change.
    told_saved: told::Told,
    /// The preferences have typing not yet written, and the write due.
    prefs_dirty: bool,
    prefs_save_due: Option<Task<()>>,
    /// The text of the preferences on its way to the disk, so a second
    /// save of the same is not asked.
    prefs_writing: Option<String>,
    /// Each list on its way to the disk, Terms then Avoid.
    words_writing: [Option<Vec<String>>; 2],
    /// The folder watched while the settings are open.
    told_watch: Option<told::Watcher>,
    /// The one thread the three files are read and written on, in the
    /// order asked (`on_told_thread`).
    told_jobs: std::sync::mpsc::Sender<ToldJob>,

    // Dictation as it runs.
    pub dictation: Dictation,
    /// When the microphone came on, for Escape.
    listening: Instant,
    /// The recordings being written down, and the thread they are written
    /// on, one after another as they were spoken.
    writes: Writes,
    write_jobs: std::sync::mpsc::Sender<ToldJob>,
    /// The way out of what control carries out, while it does.
    doing: Option<dictate::Stop>,
    /// Where words were pasted last and what they end with, until a key or a
    /// click: the caret stands after them still (`before_caret`).
    pasted: Option<(i32, String)>,
    /// How many times the pill has said something: the last one said is the
    /// one whose time counts.
    pill_said: u32,
    pub mic_levels: VecDeque<f32>,
    pub pill: Option<WindowHandle<crate::pill::Pill>>,
    pub tap_watch: dictate::TapWatch,
    /// Control's key, tapped alone, watched on its own.
    pub control_tap_watch: dictate::TapWatch,
    /// This listening is for control, not for dictation.
    pub controlling: bool,
    /// Which key's field is taking keys (`dictate_key_rec`).
    pub key_for: Trigger,
    pub control_key_focus: FocusHandle,
    /// What the notes under control's key row last said.
    pub control_kept: RefCell<(String, &'static str, String)>,
    /// Keys pressed in other apps are seen: Accessibility is given and
    /// the tap is on.
    pub outside_on: bool,
    /// Allow was pressed for Accessibility in this launch.
    ax_asked: bool,
    /// The microphone, as the system last said.
    pub mic: crate::sys::Mic,
    /// Whether Kotoba opens at login, as the system last said.
    pub login: crate::sys::Login,
    /// When the language last changed while running: the window fades into
    /// the new one (`settings.rs`).
    pub lang_at: Option<Instant>,
    /// What was dictated last, for the menu's Copy Last Dictation: kept
    /// here though the history keeps nothing, and gone at quit then.
    pub last: Option<String>,
    /// The models let go once unused for a while, and the day's look for a
    /// newer Kotoba: each waits for its own time.
    models_rest: Option<Task<()>>,
    check_due: Option<Task<()>>,

    // The settings window.
    pub window: Option<WindowHandle<Root>>,
    pub window_active: bool,
    pub focus_handle: FocusHandle,
    pub section: &'static str,
    pub settings_scroll: ScrollHandle,
    /// A shorter time for the history chosen, and how many dictations it
    /// would delete: asked in the History row's place.
    pub keep_asked: Option<(String, usize)>,
    keep_reads: u32,
    /// What was asked last, drawn as it closes.
    pub keep_kept: RefCell<String>,
    pub notice: Option<Notice>,
    /// What the notice last said, drawn as it closes.
    pub notice_kept: RefCell<(SharedString, bool)>,
    /// A press on the window's top that may become a move of it.
    pub win_move: bool,

    // Models.
    pub dictate_dl: Vec<(&'static str, Arc<AtomicU64>, Arc<AtomicBool>)>,
    /// How much of them had come when they were last drawn.
    dictate_dl_drawn: u64,
    /// The model whose download stopped short, and why.
    pub dictate_dl_error: Option<(&'static str, String)>,

    // The key.
    pub dictate_key_rec: bool,
    pub dictate_key_note: Option<String>,
    /// When `dictate_key_note` was said, so only its own time ends it.
    dictate_key_noted: Instant,
    pub dictate_key_focus: FocusHandle,
    /// What the notes under the key's row last said, drawn as they close.
    pub dictate_kept: RefCell<(String, &'static str, String)>,
    /// The microphones the Mac has and the name of the one it has for
    /// input, as last read (`read_mics`).
    pub mics: Vec<dictate::Microphone>,
    pub system_mic: Option<String>,
    mic_reads: u32,
    /// What the Mac does with dictation's key besides, once asked (Fn's
    /// job, or `printed` for F1 to F12 doing what is printed on them):
    /// None for nothing.
    pub key_use: Option<Option<&'static str>>,
    key_reads: u32,

    // Lists that drop down.
    pub pick: Option<PickMenu>,
    pub pick_serial: u32,
    pub pill_at: Rc<RefCell<HashMap<PickFor, Bounds<Pixels>>>>,
    pub pick_scroll: ScrollHandle,
    /// The row the keys are on, and what gives them to the list while it
    /// is open.
    pub pick_on: Option<usize>,
    pub pick_keys: Option<Subscription>,
    /// More's list of kinds: the one whose keys show beside it, the key
    /// the keyboard is on there, the card they are on, and where each
    /// kind's row was drawn last.
    pub key_group: Option<KeyGroup>,
    pub group_on: Option<usize>,
    pub flyout: Flyout,
    pub flyout_wide: Glide,
    pub key_group_at: Rc<RefCell<HashMap<KeyGroup, Bounds<Pixels>>>>,

    // The sheets over the settings.
    pub history: Option<History>,
    pub history_search: Option<Entity<InputState>>,
    /// The number of the last sheet asked for.
    pub sheet_serial: u32,
    /// Terms or the words to avoid, open on a sheet.
    pub words_sheet: Option<(WordList, u32)>,
    pub words_scroll: ScrollHandle,
    /// How wide each word's chip is (`chip_width`).
    pub chip_widths: RefCell<HashMap<String, f32>>,
    /// Delete All pressed on a list's sheet, waiting to be confirmed.
    pub words_confirm: Option<WordList>,
    /// The window's height at the last draw, for what fills it, and where
    /// the preferences' field stood in it.
    pub viewport_h: Pixels,
    pub prefs_at: Rc<Cell<Bounds<Pixels>>>,
    pub clean_prompt: Option<Entity<TextareaState>>,
    pub term_input: Option<Entity<InputState>>,
    pub avoid_input: Option<Entity<InputState>>,
    /// Words just added to a list, which open their room as they come,
    /// and words taken out, drawn closing where they stood.
    pub words_new: Vec<(WordList, String, Instant)>,
    pub words_leaving: Vec<(WordList, usize, String, Instant)>,
    pub copied: Option<SharedString>,

    /// What comes and goes, the switches and the choices, and the wheel's
    /// router.
    pub motion: Motion,
    pub scrollers: Rc<Scrollers>,

    pub update: UpdateView,
}

impl Kotoba {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut cfg = Config::load();
        cfg.app = crate::with_keys(cfg.app);
        cfg.app.language = crate::i18n::chosen();
        let me = cx.entity().downgrade();
        // The key's field takes the next keys pressed in it. gpui runs
        // the bindings before an element's own key listener, so they are
        // taken first, here.
        cx.intercept_keystrokes(move |e, _, cx| {
            let Some(me) = me.upgrade() else { return };
            if me.read(cx).dictate_key_rec {
                me.update(cx, |k, cx| k.dictate_key_pressed(&e.keystroke, cx));
                cx.stop_propagation();
            }
        })
        .detach();
        // The settings closed, by the red button or ⌘W alike: what they
        // held goes with them. A close asked for in code (⌘W) never asks
        // `on_window_should_close`, so that alone left Kotoba in the Dock.
        let me = cx.entity().downgrade();
        cx.on_window_closed(move |cx, id| {
            let me = me.clone();
            cx.defer(move |cx| {
                let _ = me.update(cx, |k, cx| {
                    if k.window.is_some_and(|w| w.window_id() == id) {
                        k.detach(cx);
                    }
                });
            });
        })
        .detach();
        // Dictation's key tapped alone (Right ⌘, ⌥⌘): AppKit says which
        // side a modifier is on, and gpui does not. Elsewhere dictation
        // does not run and nothing watches.
        {
            let mut keys = crate::sys::key_events();
            cx.spawn(async move |this, cx| {
                use futures::StreamExt as _;
                while let Some(said) = keys.next().await {
                    if this.update(cx, |this, cx| this.key_event(said, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
            // And in other apps, once Accessibility allows it.
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |this, cx| this.watch_trust(cx));
            })
            .detach();
        }
        // What waits for its own time does not count the time the Mac
        // slept: it looks at the clock again as the Mac wakes.
        {
            let mut wakes = crate::sys::wakes();
            cx.spawn(async move |this, cx| {
                use futures::StreamExt as _;
                while wakes.next().await.is_some() {
                    if this.update(cx, |this, cx| this.check_updates_when_due(cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        // The newer version a check found stands until it is installed, a
        // new launch or not.
        let known = update::UpdateState::load();
        let update = UpdateView { last_check: known.last_check, available: update::is_newer(&known.latest, update::current_version()).then_some(known.latest), ..Default::default() };
        let told_at_launch = told::load(&cfg.app);
        let mut k = Kotoba {
            told: told_at_launch.clone(),
            told_saved: told_at_launch,
            prefs_dirty: false,
            prefs_save_due: None,
            prefs_writing: None,
            words_writing: [None, None],
            told_watch: None,
            told_jobs: jobs_thread("told"),
            cfg,
            dictation: Dictation::Off,
            listening: Instant::now(),
            writes: Writes::default(),
            write_jobs: writer(),
            doing: None,
            pasted: None,
            pill_said: 0,
            mic_levels: VecDeque::new(),
            pill: None,
            tap_watch: dictate::TapWatch::default(),
            control_tap_watch: dictate::TapWatch::default(),
            controlling: false,
            key_for: Trigger::Dictate,
            control_key_focus: cx.focus_handle(),
            control_kept: RefCell::new((String::new(), "", String::new())),
            outside_on: false,
            ax_asked: false,
            mic: crate::sys::mic(),
            login: crate::sys::login(),
            lang_at: None,
            last: None,
            models_rest: None,
            check_due: None,
            window: None,
            window_active: false,
            focus_handle: cx.focus_handle(),
            section: "general",
            settings_scroll: ScrollHandle::new(),
            keep_asked: None,
            keep_reads: 0,
            keep_kept: RefCell::default(),
            notice: None,
            notice_kept: RefCell::new((SharedString::default(), false)),
            win_move: false,
            dictate_dl: Vec::new(),
            dictate_dl_drawn: 0,
            dictate_dl_error: None,
            dictate_key_rec: false,
            dictate_key_note: None,
            dictate_key_noted: Instant::now(),
            dictate_key_focus: cx.focus_handle(),
            dictate_kept: RefCell::new((String::new(), "", String::new())),
            key_use: None,
            key_reads: 0,
            mics: Vec::new(),
            system_mic: None,
            mic_reads: 0,
            pick: None,
            pick_serial: 0,
            pill_at: Rc::new(RefCell::new(HashMap::new())),
            pick_scroll: ScrollHandle::new(),
            pick_on: None,
            pick_keys: None,
            key_group: None,
            group_on: None,
            flyout: Flyout::away(),
            flyout_wide: Glide::rest(0., FOLD_ANIM),
            key_group_at: Rc::new(RefCell::new(HashMap::new())),
            history: None,
            history_search: None,
            sheet_serial: 0,
            words_sheet: None,
            words_scroll: ScrollHandle::new(),
            chip_widths: RefCell::new(HashMap::new()),
            told_reload: false,
            words_confirm: None,
            viewport_h: SIZE.height,
            prefs_at: Rc::default(),
            clean_prompt: None,
            term_input: None,
            avoid_input: None,
            words_new: Vec::new(),
            words_leaving: Vec::new(),
            copied: None,
            motion: Motion::default(),
            scrollers: Rc::default(),
            update,
        };
        k.send_outside_key();
        k.read_key_use(cx);
        k.check_updates_when_due(cx);
        // What no app opens, found away from the main thread.
        let (unopened_tx, mut unopened) = futures::channel::mpsc::unbounded::<String>();
        crate::sys::on_unopened(move |what| {
            let _ = unopened_tx.unbounded_send(what);
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(what) = unopened.next().await {
                if this.update(cx, |this, cx| this.say_error(no_opener(&what), cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // The last dictation of the runs before, for the menu; and what was
        // left of recordings whose words are gone, let go of.
        let keep = k.cfg.app.dictate_keep.clone();
        let begun = std::time::SystemTime::now();
        let read = cx.background_spawn(async move {
            let last = dictate::last(&keep);
            dictate::sweep_recordings(begun);
            last
        });
        cx.spawn(async move |this, cx| {
            let last = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.last.is_none() {
                    this.set_last(last.map(|s| s.words), cx);
                }
            });
        })
        .detach();
        k
    }

    /// The settings changed: `change` made to what the app runs with and to
    /// the file, and said where the file could not be written.
    pub fn set(&mut self, change: impl Fn(&mut kotoba_core::config::AppConfig), cx: &mut Context<Self>) {
        change(&mut self.cfg.app);
        if let Err(e) = Config::edit(|c| change(&mut c.app)) {
            self.say_error(tf("Could not save settings: {e}.", &[("e", &e)]), cx);
        }
        cx.notify();
    }

    /// The last dictation, which the menu bar's menu copies.
    pub fn set_last(&mut self, words: Option<String>, _: &mut Context<Self>) {
        self.last = words;
        self.name_menu();
    }

    /// The menu bar item's menu as it is now: in the language in use, with
    /// a dictation to copy or none, and the version that waits by its name.
    pub fn name_menu(&self) {
        crate::sys::set_menu_lines(&crate::menu_lines(self.last.is_some(), self.update.available.as_deref()));
    }

    /// Copy Last Dictation, from a menu.
    pub fn copy_last(&mut self, cx: &mut Context<Self>) {
        if let Some(words) = self.last.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(words));
        }
    }

    // -- the settings window ------------------------------------------------

    /// The settings window brought forward, opened if it is not, on
    /// `section` when one is named.
    pub fn show_settings(&mut self, section: Option<&'static str>, cx: &mut Context<Self>) {
        if let Some(s) = section.and_then(section_named) {
            if self.section != s {
                self.section = s;
                self.settings_scroll.set_offset(point(px(0.), px(0.)));
                self.keep_asked = None;
            }
            self.pick = None;
        }
        self.mic = crate::sys::mic();
        self.login = crate::sys::login();
        self.read_mics(cx);
        cx.notify();
        let this = cx.entity();
        let open = self.window;
        cx.defer(move |cx| {
            // One a script drives stands over the others for its picture and
            // takes neither the keyboard nor the front from the person.
            let front = !crate::sys::apart() || std::env::var_os("KOTOBA_FRONT").is_some() && !crate::sys::behind();
            if front {
                cx.activate(true);
            }
            if let Some(h) = open {
                if h.update(cx, |_, window, _| window.activate_window()).is_ok() {
                    return;
                }
            }
            open_window(this, cx);
        });
    }

    /// The window just opened: its fields, which belong to a window, and
    /// what is watched while it is there.
    fn attach(&mut self, handle: WindowHandle<Root>, window: &mut Window, cx: &mut Context<Self>) {
        self.window = Some(handle);
        self.window_active = !crate::sys::apart();
        if !crate::sys::apart() {
            crate::sys::in_dock(true);
        }
        let clean_prompt = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx).placeholder(t("Type in your preferences here in plain language."));
            s.set_value(self.told.preferences.clone(), window, cx);
            s
        });
        cx.subscribe_in(&clean_prompt, window, |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let mine = input.read(cx).value().to_string();
                if mine != this.told.preferences {
                    this.told.preferences = mine;
                    this.preferences_changed(cx);
                }
            }
        })
        .detach();
        let words_input = |list: WordList, placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            cx.subscribe_in(&input, window, move |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => this.add_words(list, window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
            input
        };
        self.clean_prompt = Some(clean_prompt);
        // What another app writes shows while the window is open.
        self.read_told(cx);
        self.watch_told(cx);
        self.term_input = Some(words_input(WordList::Terms, t("Accept multiple terms at once"), window, cx));
        self.avoid_input = Some(words_input(WordList::Avoid, t("Accept multiple words at once"), window, cx));
        self.history_field(window, cx);
        // A click anywhere else leaves the key's field as it was.
        for (field, which) in [(self.dictate_key_focus.clone(), Trigger::Dictate), (self.control_key_focus.clone(), Trigger::Control)] {
            cx.on_blur(&field, window, move |this, _, cx| {
                if this.key_for == which && std::mem::take(&mut this.dictate_key_rec) {
                    this.dictate_key_note = None;
                    cx.notify();
                }
            })
            .detach();
        }
        cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            // A key let go in another app is never seen here.
            if !this.window_active {
                this.tap_watch.reset();
                this.control_tap_watch.reset();
                // Left for another app: what was typed is written, as
                // Onyx writes a note it leaves.
                this.save_preferences(cx);
            }
            // Back from Keyboard settings, Fn's use may have changed; back
            // from Privacy & Security, a permission may have.
            if this.window_active {
                this.read_key_use(cx);
                this.mic = crate::sys::mic();
                this.login = crate::sys::login();
                this.read_mics(cx);
                this.refresh_trust(cx);
                this.read_told(cx);
            }
            cx.notify();
        })
        .detach();
        // The palette follows the system only when the settings say so.
        cx.observe_window_appearance(window, |this, window, cx| {
            crate::look::apply(&this.cfg.app.appearance, Some(window), cx);
        })
        .detach();
        crate::look::apply(&self.cfg.app.appearance, Some(window), cx);
        window.focus(&self.focus_handle, cx);
        // A probe's window over the others, where it draws: under another
        // app's it draws nothing and runs no step.
        if crate::sys::apart() || std::env::var_os("KOTOBA_GO").is_some() || std::env::var_os("KOTOBA_SHOT").is_some() {
            crate::sys::keep_on_top(window);
        }
    }

    /// The window closed: what it held goes with it.
    fn detach(&mut self, cx: &mut Context<Self>) {
        self.save_preferences(cx);
        self.told_watch = None;
        if !crate::sys::apart() {
            crate::sys::in_dock(false);
        }
        self.window = None;
        self.window_active = false;
        self.dictate_key_rec = false;
        self.close_pick(cx);
        self.keep_asked = None;
        self.keep_reads += 1;
        // The next visit is for something else.
        self.section = SECTIONS[0].0;
        self.settings_scroll = ScrollHandle::new();
        self.end_history(cx);
        self.history_search = None;
        self.words_sheet = None;
        self.words_confirm = None;
        self.clean_prompt = None;
        self.term_input = None;
        self.avoid_input = None;
        cx.notify();
    }

    /// A line at the head of the settings, gone after a while.
    pub fn say(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice_set(words.into(), false, cx);
    }

    pub fn say_error(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice_set(words.into(), true, cx);
    }

    /// A file of what is told that could not be written, said by its name.
    pub fn say_file_error(&mut self, part: told::Part, e: &std::io::Error, cx: &mut Context<Self>) {
        let file = told::file(part, &self.cfg.app);
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.say_error(tf("Could not save {file}: {e}.", &[("file", &name), ("e", &e.to_string())]), cx);
    }

    /// A row of a part's File list pressed. Importing asks for a file, and
    /// exporting for where to, in the studio's panel; what changes shows
    /// where it is (the field, the chips).
    pub fn file_action(&mut self, part: told::Part, what: &str, cx: &mut Context<Self>) {
        match what {
            "import" => {
                // What was typed is written first: what comes in replaces
                // the file, and is then taken in as another app's write.
                self.save_preferences(cx);
                let chosen = crate::browser::import(part, cx);
                cx.spawn(async move |this, cx| {
                    let Some(path) = chosen.await else { return };
                    let _ = this.update(cx, |this, cx| {
                        let app = this.cfg.app.clone();
                        this.on_told_thread(
                            move || (told::import(part, &app, &path), path),
                            cx,
                            |this, (done, path), cx| match done {
                                Ok(()) => this.told_changed(cx),
                                Err(e) => {
                                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    this.say_error(tf("Could not read {file}: {e}.", &[("file", &name), ("e", &e.to_string())]), cx);
                                }
                            },
                        );
                    });
                })
                .detach();
            }
            "export" => {
                let chosen = crate::browser::export(part, cx);
                cx.spawn(async move |this, cx| {
                    let Some(path) = chosen.await else { return };
                    let _ = this.update(cx, |this, cx| {
                        let app = this.cfg.app.clone();
                        this.on_told_thread(
                            move || (told::export(part, &app, &path), path),
                            cx,
                            |this, (done, path), cx| {
                                if let Err(e) = done {
                                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    this.say_error(tf("Could not save {file}: {e}.", &[("file", &name), ("e", &e.to_string())]), cx);
                                }
                            },
                        );
                    });
                })
                .detach();
            }
            "reveal" => crate::sys::reveal(&told::file(part, &self.cfg.app)),
            _ => {}
        }
    }

    /// The folder of the preferences and the lists chosen on its list:
    /// Kotoba's own, the one chosen last, or another asked for in the
    /// file browser. The page shows what the folder holds.
    pub fn set_folder(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "choose" => {
                let chosen = crate::browser::folder(told::chosen_dir(&self.cfg.app), cx);
                cx.spawn(async move |this, cx| {
                    let Some(path) = chosen.await else { return };
                    let _ = this.update(cx, |this, cx| this.use_folder(Some(path), cx));
                })
                .detach();
            }
            "default" => self.use_folder(None, cx),
            path => self.use_folder(Some(kotoba_core::paths::expand_tilde(path)), cx),
        }
    }

    fn use_folder(&mut self, to: Option<std::path::PathBuf>, cx: &mut Context<Self>) {
        // What was typed goes to the folder it was typed for.
        self.save_preferences(cx);
        if let Err(e) = told::choose_dir(to.as_deref()) {
            return self.say_error(tf("Could not save settings: {e}.", &[("e", &e)]), cx);
        }
        if let Some(path) = &to {
            self.cfg.app.writing_folder_last = path.display().to_string();
        }
        self.cfg.app.writing_folder = to.map(|p| p.display().to_string()).unwrap_or_default();
        self.told_changed(cx);
        if self.window.is_some() {
            self.watch_told(cx);
        }
    }

    /// What is told read again after the folder changed or a file was
    /// imported:
    /// a list's words that came play in, those that went play out, as a
    /// word added or taken out by hand does; the field takes the
    /// preferences at the next draw.
    pub fn told_changed(&mut self, cx: &mut Context<Self>) {
        let app = self.cfg.app.clone();
        self.on_told_thread(
            move || told::load(&app),
            cx,
            |this, disk, cx| {
                let before = this.told.clone();
                this.take_told(disk, cx);
                let now = Instant::now();
                for list in [WordList::Terms, WordList::Avoid] {
                    let (was, is) = (before.words(list.part()), this.told.words(list.part()).to_vec());
                    this.words_new.retain(|(l, _, _)| *l != list);
                    for word in is.iter().filter(|w| !was.contains(w)) {
                        this.words_new.push((list, word.clone(), now));
                    }
                    for (ix, word) in was.iter().enumerate().filter(|(_, w)| !is.contains(w)) {
                        this.words_leaving.push((list, ix, word.clone(), now));
                    }
                }
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.words_leaving.retain(|(_, _, _, at)| at.elapsed() < FOLD_ANIM);
                        cx.notify();
                    });
                })
                .detach();
                cx.notify();
            },
        );
    }

    /// What is told read again from its files, as Onyx reads a note the
    /// disk changed (`disk_text`): what is as it was last written or read
    /// is no change, Kotoba's own write among them. A list is written at
    /// each word, so it takes the disk's whole. The preferences take it
    /// whole when nothing typed waits to be written, and else are joined
    /// with it (`merge::merge`), every change of both kept, the window's
    /// first where both changed the same lines, and said in a notice. The
    /// field takes the result at the next draw.
    pub fn read_told(&mut self, cx: &mut Context<Self>) {
        let app = self.cfg.app.clone();
        self.on_told_thread(
            move || told::load(&app),
            cx,
            |this, disk, cx| {
                this.take_told(disk, cx);
                cx.notify();
            },
        );
    }

    /// What the files hold, as `read_told` read them, taken in. A list
    /// whose write is still on its way keeps what the window holds.
    fn take_told(&mut self, disk: told::Told, cx: &mut Context<Self>) {
        if disk == self.told_saved {
            return;
        }
        if self.told.terms == self.told_saved.terms {
            self.told.terms = disk.terms.clone();
        }
        if self.told.avoid == self.told_saved.avoid {
            self.told.avoid = disk.avoid.clone();
        }
        if disk.preferences != self.told_saved.preferences {
            let base = std::mem::replace(&mut self.told_saved.preferences, disk.preferences.clone());
            let joined = if self.prefs_dirty {
                let (joined, _) = kotoba_core::merge::merge(&base, &self.told.preferences, &disk.preferences);
                self.say_joined(told::Part::Preferences, cx);
                joined
            } else {
                disk.preferences.clone()
            };
            self.told_reload |= joined != self.told.preferences;
            self.told.preferences = joined;
        }
        self.told_saved = disk;
    }

    /// The preferences were typed in: written `SAVE_AFTER` from the first
    /// change not yet written, a timer later keys do not put off, so
    /// typing without a pause is one write every two seconds and never one
    /// a keystroke (Onyx's `mark_changed`, Obsidian's two seconds).
    fn preferences_changed(&mut self, cx: &mut Context<Self>) {
        self.prefs_dirty = true;
        if self.prefs_save_due.is_none() {
            self.prefs_save_due = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                let _ = this.update(cx, |this, cx| this.save_preferences(cx));
            }));
        }
    }

    /// The preferences written now, when typing waits to be: at the timer,
    /// when the window is left for another app or closed, before another
    /// folder or an import, and at quit. A text the disk has already is
    /// not written (Onyx's `save_tab`).
    pub fn save_preferences(&mut self, cx: &mut Context<Self>) {
        self.prefs_save_due = None;
        if !self.prefs_dirty {
            return;
        }
        if self.told.preferences == self.told_saved.preferences {
            self.prefs_dirty = false;
            return;
        }
        if self.prefs_writing.as_ref() == Some(&self.told.preferences) {
            return;
        }
        // Over what the file will hold when this write's turn comes: the
        // write before it, when one is on its way.
        let base = self.prefs_writing.clone().unwrap_or_else(|| self.told_saved.preferences.clone());
        let (app, text) = (self.cfg.app.clone(), self.told.preferences.clone());
        self.prefs_writing = Some(text.clone());
        self.on_told_thread(
            move || {
                let done = told::save_preferences_over(&app, &base, &text);
                (text, done)
            },
            cx,
            |this, (text, done), cx| {
                if this.prefs_writing.as_ref() == Some(&text) {
                    this.prefs_writing = None;
                }
                match done {
                    Ok((written, joined)) => {
                        this.told_saved.preferences = written.clone();
                        // Another app's edit joined in: the field takes it,
                        // with what was typed since.
                        if joined {
                            let now = if this.told.preferences == text { written } else { kotoba_core::merge::merge(&text, &this.told.preferences, &written).0 };
                            this.told_reload |= now != this.told.preferences;
                            this.told.preferences = now;
                            this.say_joined(told::Part::Preferences, cx);
                        }
                        // Typing since stays to be written.
                        this.prefs_dirty = false;
                        if this.told.preferences != this.told_saved.preferences {
                            this.preferences_changed(cx);
                        }
                    }
                    Err(e) => this.say_file_error(told::Part::Preferences, &e, cx),
                }
            },
        );
    }

    /// A file another app changed, joined with what was changed here.
    fn say_joined(&mut self, part: told::Part, cx: &mut Context<Self>) {
        let file = part.file_name();
        self.say(tf("{file} changed outside Kotoba; the changes are joined with yours.", &[("file", &file)]), cx);
    }

    /// `job` run on the files' thread, and `done` with what it gave back,
    /// on this one. A write takes some 5 ms, as the file is flushed to
    /// the disk, and a folder the person chose may be on a slow or synced
    /// disk; the tap is on this thread, so every key on the Mac would
    /// wait with it. One thread keeps the order asked: a read asked after
    /// a write finds it on the disk, and its answer comes after the
    /// write's.
    fn on_told_thread<R: Send + 'static>(&self, job: impl FnOnce() -> R + Send + 'static, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static) {
        let (tx, rx) = futures::channel::oneshot::channel();
        if self
            .told_jobs
            .send(Box::new(move || {
                let _ = tx.send(job());
            }))
            .is_err()
        {
            return;
        }
        cx.spawn(async move |this, cx| {
            if let Ok(r) = rx.await {
                let _ = this.update(cx, |this, cx| done(this, r, cx));
            }
        })
        .detach();
    }

    /// At quit: what the files' thread was asked is done before the
    /// process ends, for at most five seconds, a disk gone away never
    /// holding the quit.
    pub fn finish_told_jobs(&self) {
        let (tx, rx) = std::sync::mpsc::channel();
        if self
            .told_jobs
            .send(Box::new(move || {
                let _ = tx.send(());
            }))
            .is_ok()
        {
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
    }

    /// The folder in use watched while the settings are open; a change
    /// there is read a moment after the last of a burst (300 ms, as Onyx
    /// reads its vault's), off nothing but the window's clock. The watch
    /// ends with the window, or when another folder is chosen.
    fn watch_told(&mut self, cx: &mut Context<Self>) {
        self.told_watch = None;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let Ok(watcher) = told::watch(&told::dir(&self.cfg.app), move || {
            let _ = tx.unbounded_send(());
        }) else {
            // A folder not there: its row says so.
            return;
        };
        self.told_watch = Some(watcher);
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while rx.next().await.is_some() {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                while rx.try_recv().is_ok() {}
                if this.update(cx, |this, cx| this.told_changed(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn notice_set(&mut self, words: SharedString, error: bool, cx: &mut Context<Self>) {
        let at = Instant::now();
        self.notice = Some(Notice { words, error, at });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.notice.as_ref().is_some_and(|n| n.at == at) {
                    this.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    // -- dictation ----------------------------------------------------------

    /// The dictation key: start listening, or stop and write what was
    /// said where the person is. While the last words are being written it
    /// listens at once, and what is said is written after them. Nothing is
    /// done while the microphone is starting, or control is at work.
    pub fn toggle_dictation(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.dictation, Dictation::Off) {
            Dictation::Writing if self.controlling => self.dictation = Dictation::Writing,
            Dictation::Off | Dictation::Writing => {
                self.controlling = false;
                self.start_dictation(cx);
            }
            // The other key's listening is that key's to end.
            Dictation::Listening(rec) if !self.controlling => self.finish_dictation(rec, cx),
            other => self.dictation = other,
        }
        self.settle();
    }

    /// Control's key: start listening, with the frame round the screen,
    /// or stop and do what was said. It asks for both models, and for
    /// Accessibility, without which nothing can be done. Words still being
    /// written are written first (`on_write_thread`).
    pub fn toggle_control(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.dictation, Dictation::Off) {
            Dictation::Writing if self.controlling => self.dictation = Dictation::Writing,
            Dictation::Off | Dictation::Writing => self.start_control(cx),
            Dictation::Listening(rec) if self.controlling => {
                let _ = crate::sys::play_sound(CONTROL_STOP);
                self.carry_out(move || rec.finish(), cx);
            }
            other => self.dictation = other,
        }
        self.settle();
    }

    fn start_control(&mut self, cx: &mut Context<Self>) {
        if kotoba_core::clean::chosen(&self.cfg.app.clean_model).is_none() {
            self.say(t("Download a post-processing model first."), cx);
            return self.show_settings(Some("models"), cx);
        }
        if !self.outside_on {
            self.say_error(tf("Allow {name}, and Kotoba can do what you say.", &[("name", &access_name())]), cx);
            return self.show_settings(Some("general"), cx);
        }
        self.controlling = true;
        self.start_dictation(cx);
        if matches!(self.dictation, Dictation::Off) {
            self.controlling = false;
        } else {
            crate::glow::show();
        }
    }

    /// With nothing listened to, whether words are still awaited; and Escape
    /// kept from the app in front for as long as there is something to stop.
    fn settle(&mut self) {
        if !self.controlling && matches!(self.dictation, Dictation::Off | Dictation::Writing) {
            self.dictation = if self.writes.awaited() { Dictation::Writing } else { Dictation::Off };
        }
        crate::sys::take_escape(self.dictating());
    }

    /// Escape while the microphone starts, while it listens, or while words
    /// are being written: what was begun last stops, with no chime: the
    /// falling one says the words are being written. What was said is let
    /// go, unwritten and out of the history, unless someone spoke for
    /// longer than `LONG`: then it is written into the history, pasted
    /// nowhere, and the pill says so. False when there is nothing to stop,
    /// so the key does what it does otherwise.
    pub fn cancel_dictation(&mut self, cx: &mut Context<Self>) -> bool {
        match std::mem::replace(&mut self.dictation, Dictation::Off) {
            Dictation::Off => return false,
            Dictation::Listening(rec) if !self.controlling && self.listening.elapsed().as_secs_f32() >= LONG => {
                self.settle();
                self.write(move || rec.finish(), true, cx);
            }
            Dictation::Writing if !self.controlling => {
                let escaped = self.writes.escape();
                self.settle();
                match escaped {
                    Escaped::Kept => self.say_kept(cx),
                    _ => self.pill_done(cx),
                }
            }
            // The recorder dropped closes the microphone; one still starting
            // is dropped when it comes (`start_dictation`). Control's models
            // stop where they can, and what comes back is passed over.
            _ => {
                if let Some(stop) = self.doing.take() {
                    stop.stop();
                }
                let control = self.control_over();
                self.settle();
                if !control {
                    self.pill_done(cx);
                }
            }
        }
        cx.notify();
        true
    }

    /// Whether a dictation, or control, is under way.
    pub fn dictating(&self) -> bool {
        !matches!(self.dictation, Dictation::Off)
    }

    /// All that is being written or carried out given up on, at quit.
    pub fn stop_writing(&mut self) {
        self.writes.stop_all();
        if let Some(stop) = self.doing.take() {
            stop.stop();
        }
    }

    /// `job` run on the writer's thread, and what it gives back. One thread,
    /// so recordings are written in the order they were spoken, and what
    /// control was told comes after the words said before it.
    fn on_write_thread<R: Send + 'static>(&self, job: impl FnOnce() -> R + Send + 'static) -> futures::channel::oneshot::Receiver<R> {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = self.write_jobs.send(Box::new(move || {
            let _ = tx.send(job());
        }));
        rx
    }

    /// The microphone on, off the main thread: the first time, the system
    /// asks the person first. With no model here, the settings open where
    /// one is downloaded; with the microphone refused, where it is allowed.
    fn start_dictation(&mut self, cx: &mut Context<Self>) {
        // No model on this Mac (none is shipped with the app): straight to
        // where one is downloaded.
        if dictate::chosen(&self.cfg.app.dictate_model).is_none() {
            self.say(t("Download a speech model first."), cx);
            self.show_settings(Some("models"), cx);
            return;
        }
        {
            self.mic = crate::sys::mic();
            if self.mic == crate::sys::Mic::Refused && !crate::sys::apart() {
                self.say_error(t("Kotoba may not use the microphone. Allow it here."), cx);
                self.show_settings(Some("general"), cx);
                return;
            }
            self.dictation = Dictation::Starting;
            self.mic_levels.clear();
            // What is played would be heard again.
            self.hush(cx);
            // An edit made to the files elsewhere holds from here.
            self.read_told(cx);
            self.prepare_models(cx);
            // Control shows the frame round the screen alone (`glow`).
            if !self.controlling {
                if self.pill.is_none() {
                    self.pill = crate::pill::open(cx);
                }
                self.pill_shows(cx);
            }
            // The chime first and the microphone once it has mostly rung,
            // so the chime is not in what it hears: counted from when it
            // began, a moment on when the Mac's sound has been quiet.
            let chimed = crate::sys::play_sound(if self.controlling { CONTROL_START } else { DICTATE_START });
            cx.notify();
            cx.spawn(async move |this, cx| {
                let _ = chimed.await;
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let mic = this.update(cx, |this, _| this.cfg.app.dictate_mic.clone()).unwrap_or_default();
                let rec = cx.background_executor().spawn(async move { if crate::sys::apart() { Ok(dictate::Recorder::pretend(Vec::new())) } else { dictate::Recorder::start(&mic) } }).await;
                let _ = this.update(cx, |this, cx| {
                    match rec {
                        Ok(rec) if matches!(this.dictation, Dictation::Starting) => {
                            this.dictation = Dictation::Listening(rec);
                            this.listening = Instant::now();
                            this.tick_dictation(cx);
                        }
                        Ok(_) => {}
                        Err(e) => {
                            this.dictation = Dictation::Off;
                            this.control_over();
                            this.settle();
                            this.pill_say(if e == "no microphone" { t("No microphone") } else { t("The microphone did not start") }, cx);
                            this.say_error(tf("The microphone did not start: {e}.", &[("e", &e)]), cx);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// The models a dictation or control will use loaded, and the fixed
    /// start of the language model's prompt read, while the person speaks,
    /// off the main thread: done after the key's second press, the first
    /// dictation after launch or a while unused waited for them. Each
    /// call returns at once when it is already done.
    fn prepare_models(&mut self, cx: &mut Context<Self>) {
        let app = &self.cfg.app;
        let speech = dictate::chosen(&app.dictate_model);
        let language = kotoba_core::clean::chosen(&app.clean_model).filter(|_| self.controlling || app.clean_on);
        let (controlling, rules, terms) = (self.controlling, self.told.preferences.clone(), self.told.terms.clone());
        self.rest_models(cx);
        cx.background_spawn(async move {
            if let Some(m) = speech {
                if let Err(e) = dictate::prepare(m) {
                    eprintln!("kotoba: the speech model, ahead: {e}");
                }
            }
            if let Some(m) = language {
                let done = if controlling { kotoba_core::control::prepare(m) } else { kotoba_core::clean::prepare(m, &rules, &terms) };
                if let Err(e) = done {
                    eprintln!("kotoba: the language model, ahead: {e}");
                }
            }
        })
        .detach();
    }

    /// The models let go once unused for `IDLE_MODEL`: asked for as each use
    /// begins and as it ends, and the last one's time is the one that counts.
    fn rest_models(&mut self, cx: &mut Context<Self>) {
        self.models_rest = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE_MODEL + Duration::from_secs(1)).await;
            // Off the main thread: a model at work holds its lock for as
            // long as it writes, and every key and click on the Mac would
            // wait here with the tap.
            cx.background_spawn(async {
                dictate::release_idle(IDLE_MODEL);
                kotoba_core::clean::release_idle(IDLE_MODEL);
            })
            .await;
            // One still writing is asked about again after as long.
            let _ = this.update(cx, |this, cx| {
                if this.dictating() || !this.writes.none() {
                    this.rest_models(cx);
                }
            });
        }));
    }

    /// The pill told while it listens how loud the voice is.
    fn tick_dictation(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            let on = this
                .update(cx, |this, cx| {
                    let Dictation::Listening(rec) = &this.dictation else { return false };
                    // Eased toward what the microphone last heard, so the
                    // bars swell and fall and do not jump.
                    let heard = (rec.level() / 0.08).clamp(0.0, 1.0);
                    let level = this.mic_levels.back().copied().unwrap_or(0.0) * 0.5 + heard * 0.5;
                    this.mic_levels.push_back(level);
                    while this.mic_levels.len() > MIC_BARS {
                        this.mic_levels.pop_front();
                    }
                    if this.controlling {
                        crate::glow::level(level);
                    }
                    if let Some(pill) = this.pill.filter(|_| !this.controlling) {
                        let levels = this.mic_levels.clone();
                        let _ = pill.update(cx, |pill, window, cx| pill.set_levels(&levels, window, cx));
                    }
                    true
                })
                .unwrap_or(false);
            if !on {
                break;
            }
        })
        .detach();
    }

    /// Control's listening over, and the frame with it. True when control
    /// was on.
    fn control_over(&mut self) -> bool {
        let was = std::mem::take(&mut self.controlling);
        if was {
            crate::glow::hide();
        }
        was
    }

    /// What was heard (`heard`, off the main thread) written down, turned
    /// into steps by the language model, and carried out. What needs the
    /// screen read goes to the person's agent, when they turned one on. No
    /// step here is kept in the history: it was not dictated.
    pub fn carry_out(&mut self, heard: impl FnOnce() -> Vec<f32> + std::marker::Send + 'static, cx: &mut Context<Self>) {
        let (Some(model), Some(planner)) = (dictate::chosen(&self.cfg.app.dictate_model), kotoba_core::clean::chosen(&self.cfg.app.clean_model)) else {
            self.control_over();
            return self.settle();
        };
        let terms = self.told.terms.clone();
        let avoided = self.told.avoid.clone();
        let agent = self.cfg.app.control_agent.clone();
        self.control_job(move |stop| do_what_was_said(heard(), model, planner, &terms, &avoided, &agent, stop), cx);
    }

    /// Words taken as if heard (`say:` in a probe): the steps are real.
    fn carry_words(&mut self, words: String, cx: &mut Context<Self>) {
        let Some(planner) = kotoba_core::clean::chosen(&self.cfg.app.clean_model) else { return };
        let agent = self.cfg.app.control_agent.clone();
        self.control_job(move |stop| follow(&words, planner, &agent, stop), cx);
    }

    /// The work of one thing said, off the main thread, Escape stopping it.
    /// The frame round the screen is all that shows while it works; the pill
    /// comes down only to say how it ended, when there is something to say.
    fn control_job(&mut self, job: impl FnOnce(&dictate::Stop) -> Done + std::marker::Send + 'static, cx: &mut Context<Self>) {
        self.dictation = Dictation::Writing;
        self.settle();
        crate::glow::thinking();
        let stop = dictate::Stop::default();
        self.doing = Some(stop.clone());
        cx.notify();
        let running = stop.clone();
        let done = self.on_write_thread(move || job(&running));
        cx.spawn(async move |this, cx| {
            let done = done.await.unwrap_or(Done::Done);
            let _ = this.update(cx, |this, cx| {
                if stop.stopped() {
                    return;
                }
                this.doing = None;
                this.dictation = Dictation::Off;
                this.rest_models(cx);
                this.control_over();
                this.settle();
                match done {
                    Done::Silence => this.say_silence(cx),
                    Done::Done => this.pill_done(cx),
                    Done::Said(words) => this.pill_tell(words, cx),
                    Done::Word(words) => this.pill_say(words, cx),
                    Done::NeedsAgent => {
                        this.pill_say(t("Needs an agent"), cx);
                        this.say(t("Choose an agent for what needs the screen read."), cx);
                        this.show_settings(Some("control"), cx);
                    }
                    Done::Failed(e) => {
                        this.pill_tell(tf("Not done: {e}", &[("e", &e)]), cx);
                        this.say_error(format!("{e}."), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The microphone off, and what it heard written down by the model.
    fn finish_dictation(&mut self, rec: dictate::Recorder, cx: &mut Context<Self>) {
        let _ = crate::sys::play_sound(DICTATE_STOP);
        self.write_down(move || rec.finish(), cx);
    }

    /// What was heard (`heard`, called off the main thread) written down
    /// by the model, cleaned up when that is on, kept in the history with
    /// its recording, and put where the person is.
    pub fn write_down(&mut self, heard: impl FnOnce() -> Vec<f32> + std::marker::Send + 'static, cx: &mut Context<Self>) {
        self.write(heard, false, cx);
    }

    /// `write_down`; `unpasted` is one Escape stopped after a while of
    /// speech, for the history alone.
    fn write(&mut self, heard: impl FnOnce() -> Vec<f32> + std::marker::Send + 'static, unpasted: bool, cx: &mut Context<Self>) {
        let Some(model) = dictate::chosen(&self.cfg.app.dictate_model) else {
            self.pill_done(cx);
            return self.settle();
        };
        // The clean-up's model, when it is on and one is here.
        let cleaner = kotoba_core::clean::chosen(&self.cfg.app.clean_model).filter(|_| self.cfg.app.clean_on);
        let (id, stop) = self.writes.begin(unpasted);
        self.settle();
        self.rest_models(cx);
        self.pill_shows(cx);
        // Whether they can go where the person is, asked of the app in
        // front once they are written.
        let pasted = self.outside_on && !self.window_active && !unpasted;
        let job = Writing { model, cleaner, rules: self.told.preferences.clone(), terms: self.told.terms.clone(), avoided: self.told.avoid.clone(), pasted, stop };
        cx.notify();
        cx.spawn(async move |this, cx| {
            // The microphone is closed now, whatever is written before it.
            let (audio, spoken) = cx
                .background_executor()
                .spawn(async move {
                    let audio = heard();
                    let spoken = dictate::speech_span(&audio).map_or(0., |s| s.len() as f32 / dictate::RATE as f32);
                    (audio, spoken)
                })
                .await;
            let asked = this.update(cx, |this, cx| {
                if !this.writes.heard(id, spoken) {
                    return None;
                }
                if unpasted && spoken < LONG {
                    // The rest was silence: let go, as a short one is.
                    this.writes.over(id);
                    this.pill_done(cx);
                    return None;
                }
                if unpasted {
                    this.say_kept(cx);
                }
                Some(this.on_write_thread(move || job.run(audio, spoken >= LONG)))
            });
            let Ok(Some(asked)) = asked else { return };
            let got = asked.await.unwrap_or_else(|_| Ok(Written::default()));
            // Stopped, nothing of it is shown.
            let _ = this.update(cx, |this, cx| {
                let Some(unpasted) = this.writes.over(id) else { return };
                this.settle();
                this.rest_models(cx);
                this.refresh_history(cx);
                match got {
                    Ok(w) if w.words.is_empty() => this.pill_say(t("Nothing heard"), cx),
                    Ok(w) => {
                        this.set_last(Some(w.words.clone()), cx);
                        if !unpasted {
                            this.deliver_dictated(&w.words, w.place, cx);
                        }
                        if let Some(e) = w.unkept {
                            this.say_error(tf("Could not save {file}: {e}.", &[("file", &"history.jsonl"), ("e", &e)]), cx);
                        }
                    }
                    Err(NotWritten::Silence) => this.say_silence(cx),
                    Err(NotWritten::Failed(e)) => {
                        // Why, where the person is: the settings, which have
                        // the whole of it, may be shut.
                        this.pill_say(if e.starts_with(dictate::NOT_LOADED) { t("The speech model did not load") } else { t("The speech model stopped") }, cx);
                        this.say_error(format!("{e}."), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Nothing but zeros came from the microphone. The system hands that to
    /// an app it does not let hear, and then the settings open where that is
    /// changed; a microphone muted, by a switch of its own or in another
    /// app, gives the same, and there the pill has said all there is.
    fn say_silence(&mut self, cx: &mut Context<Self>) {
        self.pill_say(t("No sound"), cx);
        self.mic = crate::sys::mic();
        if self.mic != crate::sys::Mic::Allowed {
            self.say_error(t("No sound came in. Let Kotoba use the microphone."), cx);
            self.show_settings(Some("general"), cx);
        }
    }

    /// Said of a long one Escape stopped: where its words are to be found.
    fn say_kept(&mut self, cx: &mut Context<Self>) {
        let none = dictate::keep(&self.cfg.app.dictate_keep).2 == Some(0);
        self.pill_say(if none { t("Kept for Copy Last Dictation") } else { t("Kept in the history") }, cx);
    }

    /// The words where the person is now. In another app they are pasted,
    /// and what the clipboard held is put back once that app has read it.
    /// In Kotoba's own window the field with the keyboard takes them as
    /// if typed. Where neither can be (`nowhere`: the app in front has no
    /// place for words), they are kept on the clipboard, and the pill says
    /// so.
    ///
    /// Put after other words, they have a space before them where the writing
    /// uses one (`dictate::spaced`).
    fn deliver_dictated(&mut self, words: &str, place: crate::act::Place, cx: &mut Context<Self>) {
        if self.window_active {
            let (this, handle, words) = (cx.weak_entity(), self.window, words.to_string());
            // Typed once this update is over: the keys pass through the
            // window's listeners, this one's among them.
            cx.defer(move |cx| {
                let typed = handle.and_then(|h| {
                    // Through the window, not its root view: the keys go
                    // down through that view, which must not be leased.
                    cx.update_window(h.into(), |_, window, cx| {
                        let before = this.upgrade().map(|k| k.read(cx).before_own_caret(window, cx)).unwrap_or_default();
                        let typed = if dictate::spaced(&before, &words) { format!(" {words}") } else { words.clone() };
                        let key = gpui::Keystroke { modifiers: gpui::Modifiers::default(), key: String::new(), key_char: Some(typed) };
                        window.focused(cx).is_some() && window.dispatch_keystroke(key, cx)
                    })
                    .ok()
                });
                let _ = this.update(cx, |this, cx| if typed == Some(true) { this.pill_done(cx) } else { this.keep_copied(words, cx) });
            });
            return;
        }
        // The tap's state, not `AXIsProcessTrusted`, which a running
        // process reads once (`refresh_trust`).
        if !self.outside_on {
            cx.write_to_clipboard(ClipboardItem::new_string(words.to_string()));
            self.pill_say(t("Copied"), cx);
            self.say_error(tf("Allow {name}, and the words go where you type.", &[("name", &access_name())]), cx);
            return;
        }
        if place.nowhere {
            return self.keep_copied(words.to_string(), cx);
        }
        self.pill_done(cx);
        let mine = self.pasted.as_ref().filter(|(app, _)| *app == place.app).map(|(_, end)| end.as_str());
        let was = if dictate::spaced(place.before.beside(mine), words) { crate::sys::paste_words(&format!(" {words}")) } else { crate::sys::paste_words(words) };
        self.pasted = Some((place.app, crate::act::ending(words).to_string()));
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            cx.update(|_| crate::sys::restore_clipboard(was));
        })
        .detach();
    }

    /// What stands before the caret in the field of Kotoba's own that has the
    /// keyboard.
    fn before_own_caret(&self, window: &Window, cx: &App) -> String {
        let end = |text: SharedString, at: usize| crate::act::ending(text.get(..at).unwrap_or_default()).to_string();
        if let Some(field) = self.clean_prompt.as_ref().map(|f| f.read(cx)).filter(|f| f.focus_handle(cx).is_focused(window)) {
            return end(field.value(), field.selected_range().start);
        }
        let lines = [&self.term_input, &self.avoid_input, &self.history_search];
        lines.into_iter().flatten().map(|f| f.read(cx)).find(|f| f.focus_handle(cx).is_focused(window)).map(|f| end(f.value(), f.selected_range().start)).unwrap_or_default()
    }

    /// Words with nowhere to go, left on the clipboard, and said so.
    fn keep_copied(&mut self, words: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(words));
        self.pill_say(t("Nowhere to type. Copied."), cx);
    }

    /// The pill as things stand: the voice's bars while Kotoba listens, the
    /// wave while it writes.
    fn pill_shows(&mut self, cx: &mut Context<Self>) {
        let phase = match self.dictation {
            _ if self.controlling => return,
            Dictation::Off => return,
            Dictation::Writing => crate::pill::Phase::Writing,
            Dictation::Starting | Dictation::Listening(..) => crate::pill::Phase::Listening,
        };
        self.pill_said += 1;
        if let Some(pill) = self.pill {
            let levels = self.mic_levels.clone();
            let _ = pill.update(cx, |pill, window, cx| {
                pill.set_levels(&levels, window, cx);
                pill.set_phase(phase, window, cx);
            });
        }
    }

    /// The pill has nothing more to show of one dictation: it goes, unless
    /// another is under way.
    fn pill_done(&mut self, cx: &mut Context<Self>) {
        if self.dictating() && !self.controlling { self.pill_shows(cx) } else { self.pill_leave(cx) }
    }

    /// The pill goes back up, its window closing behind it.
    pub fn pill_leave(&mut self, cx: &mut Context<Self>) {
        if let Some(pill) = self.pill.take() {
            let _ = pill.update(cx, |pill, window, cx| pill.leave(window, cx));
        }
    }

    /// A few words in the pill, then it goes: a word or two in a moment, a
    /// reason in the time it takes to read.
    fn pill_say(&mut self, words: &'static str, cx: &mut Context<Self>) {
        self.pill_tell(words.to_string(), cx);
    }

    /// Words from elsewhere in the pill, cut at its end where they are
    /// longer than it grows. With another dictation under way it goes back
    /// to showing that one.
    fn pill_tell(&mut self, words: String, cx: &mut Context<Self>) {
        if self.pill.is_none() {
            self.pill = crate::pill::open(cx);
        }
        let Some(pill) = self.pill else { return };
        let line = words.lines().next().unwrap_or("").to_string();
        let stands = Duration::from_millis(1200 + 60 * line.chars().map(|c| if c > '\u{2e80}' { 2 } else { 1 }).sum::<u64>().min(60));
        let _ = pill.update(cx, |pill, window, cx| pill.set_phase(crate::pill::Phase::Said(line.into()), window, cx));
        self.pill_said += 1;
        let said = self.pill_said;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stands).await;
            let _ = this.update(cx, |this, cx| {
                if this.pill_said == said {
                    this.pill_done(cx);
                }
            });
        })
        .detach();
    }

    /// Whether Accessibility is given, read again, and the tap over other
    /// apps made to match: on when it is given (switched back on, or made
    /// anew), and the settings saying it is not when it was taken away.
    /// Asked at launch, whenever the window comes back, and over a few
    /// seconds after each change the system posts (`watch_trust`).
    pub fn refresh_trust(&mut self, cx: &mut Context<Self>) {
        // The tap is the answer. `AXIsProcessTrusted` is read once in a
        // process and kept: switched on in System Settings, it still said
        // no to the running Kotoba, which then never tried the tap, until
        // it was opened again. But a tap made while Kotoba is not yet in
        // Accessibility's list has the system ask, so a new one is tried
        // only once the person pressed Allow, or the system says it is
        // given.
        if crate::sys::revive_outside_keys() {
            if !self.outside_on {
                self.outside_given(cx);
            }
            return;
        }
        let keys = if self.ax_asked || crate::sys::trusted() { crate::sys::outside_keys() } else { None };
        let Some(mut keys) = keys else {
            if self.outside_on {
                self.outside_on = false;
                cx.notify();
            }
            return;
        };
        self.outside_given(cx);
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(said) = keys.next().await {
                if this.update(cx, |this, cx| this.outside_event(said, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Accessibility's list watched for the app's life. The system posts
    /// `com.apple.accessibility.api` when anything in it changes, before
    /// the change is written, and a tap may be refused a moment longer:
    /// it is read again over a few seconds after each notice, so the keys
    /// work in other apps as soon as Kotoba is switched on, with no need
    /// to come back to it.
    fn watch_trust(&mut self, cx: &mut Context<Self>) {
        let mut changes = crate::sys::trust_changes();
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while changes.next().await.is_some() {
                for wait in [0, 250, 750, 1000, 2000] {
                    cx.background_executor().timer(Duration::from_millis(wait)).await;
                    if this.update(cx, |this, cx| this.refresh_trust(cx)).is_err() {
                        return;
                    }
                }
            }
        })
        .detach();
        self.refresh_trust(cx);
    }

    /// The tap is on. Given after the person pressed Allow, from System
    /// Settings, Kotoba comes back in front of it, where the next
    /// permission is.
    fn outside_given(&mut self, cx: &mut Context<Self>) {
        self.outside_on = true;
        self.send_outside_key();
        if self.ax_asked {
            self.come_back(cx);
        }
        cx.notify();
    }

    /// The settings brought in front again, when they are open: after the
    /// system's question or System Settings took the screen, macOS hands
    /// it to the app used before, not back to Kotoba.
    fn come_back(&mut self, cx: &mut Context<Self>) {
        if self.window.is_some() {
            self.show_settings(None, cx);
        }
    }

    fn outside_event(&mut self, said: crate::sys::Outside, cx: &mut Context<Self>) {
        use crate::sys::Outside;
        match said {
            Outside::Flags(flags, presses) => self.key_event(Some((flags, presses)), cx),
            Outside::Other => {
                self.pasted = None;
                self.key_event(None, cx);
            }
            Outside::Key | Outside::ControlKey => {
                // It is a key too: the modifiers held with it are no tap as
                // they are let go, for the other key when that is a tap.
                self.key_event(None, cx);
                match said {
                    _ if self.dictate_key_rec => {}
                    Outside::Key => self.toggle_dictation(cx),
                    _ => self.toggle_control(cx),
                }
            }
            Outside::Escape => {
                self.cancel_dictation(cx);
            }
        }
    }

    /// Dictation's key, when it is a key, for the tap over other apps to
    /// match.
    fn send_outside_key(&self) {
        for (key, control) in [(&self.cfg.app.dictate_key, false), (&self.cfg.app.control_key, true)] {
            crate::sys::set_outside_key(crate::stroke(key).as_ref(), control);
        }
    }

    /// A key, a click or the modifiers held changing, as AppKit saw it
    /// (`sys::key_events`): with dictation's key a tap of modifiers
    /// alone, the tap starts or stops it. Not while the key's field is
    /// taking a new key.
    fn key_event(&mut self, said: Option<(u64, u32)>, cx: &mut Context<Self>) {
        if std::env::var_os("KOTOBA_TAP_DEBUG").is_some() {
            eprintln!("kotoba: key event {:?} held {:?} watch {:?}", said.map(|(f, n)| format!("{f:#x} {n}")), said.map(|(f, _)| dictate::held_from_mac(f)), self.tap_watch);
        }
        // Pressed in Kotoba's own window, among others: the caret elsewhere
        // may be anywhere when the person is back.
        if said.is_none() && self.window_active {
            self.pasted = None;
        }
        if self.dictate_key_rec {
            self.control_tap_watch.reset();
            return self.tap_watch.reset();
        }
        if let Some(tap) = dictate::tap(&self.cfg.app.dictate_key) {
            match said {
                Some((flags, presses)) => {
                    self.tap_watch.counted(presses);
                    if self.tap_watch.flags(dictate::held_from_mac(flags), tap) {
                        self.toggle_dictation(cx);
                    }
                }
                None => self.tap_watch.other(),
            }
        }
        if let Some(tap) = dictate::tap(&self.cfg.app.control_key) {
            match said {
                Some((flags, presses)) => {
                    self.control_tap_watch.counted(presses);
                    if self.control_tap_watch.flags(dictate::held_from_mac(flags), tap) {
                        self.toggle_control(cx);
                    }
                }
                None => self.control_tap_watch.other(),
            }
        }
    }

    // -- permissions --------------------------------------------------------

    /// The system's question for Accessibility, which puts Kotoba in its
    /// list and offers to open it, at the first press of a launch. The
    /// system asks only once in an app's life, so a later press opens the
    /// list itself; opened on the first press too, the list stood under
    /// the system's question, two windows for one thing.
    pub fn allow_accessibility(&mut self, cx: &mut Context<Self>) {
        {
            if std::mem::replace(&mut self.ax_asked, true) {
                crate::sys::open(crate::sys::ACCESSIBILITY_SETTINGS_URL);
            } else {
                crate::sys::ask_trust();
            }
            self.refresh_trust(cx);
        }
        cx.notify();
    }

    /// The system's question for the microphone when it was never asked;
    /// after a refusal only System Settings can change it.
    pub fn allow_microphone(&mut self, cx: &mut Context<Self>) {
        match crate::sys::mic() {
            crate::sys::Mic::Unasked => {
                let answer = crate::sys::ask_mic();
                cx.spawn(async move |this, cx| {
                    let _ = answer.await;
                    let _ = this.update(cx, |this, cx| {
                        this.mic = crate::sys::mic();
                        this.come_back(cx);
                        cx.notify();
                    });
                })
                .detach();
            }
            crate::sys::Mic::Refused => crate::sys::open(crate::sys::MICROPHONE_SETTINGS_URL),
            crate::sys::Mic::Allowed => {}
        }
        cx.notify();
    }

    /// Whether everything dictation needs is given.
    pub fn all_allowed(&self) -> bool {
        self.mic == crate::sys::Mic::Allowed && self.outside_on
    }

    // -- models -------------------------------------------------------------

    /// A model downloaded on its own thread, the settings drawn again as
    /// the bytes come. Any number come at once; one already coming is not
    /// asked for twice.
    pub fn download_model(&mut self, m: &'static dictate::Model, cx: &mut Context<Self>) {
        if self.dictate_dl.iter().any(|(k, _, _)| *k == m.key) {
            return;
        }
        let got = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let ticking = !self.dictate_dl.is_empty();
        self.dictate_dl.push((m.key, Arc::clone(&got), Arc::clone(&stop)));
        self.dictate_dl_error = None;
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(dictate::download(m, &got, &stop));
        });
        // One clock draws them all again while any is coming.
        if !ticking {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let on = this.update(cx, |this, cx| {
                    let now = this.dictate_dl.iter().map(|(_, got, _)| got.load(Ordering::Relaxed)).sum::<u64>();
                    if this.dictate_dl_drawn != now && this.window.is_some() {
                        this.dictate_dl_drawn = now;
                        cx.notify();
                    }
                    !this.dictate_dl.is_empty()
                });
                if !on.unwrap_or(false) {
                    break;
                }
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let done = rx.await.unwrap_or_else(|_| Err("the download stopped".into()));
            let _ = this.update(cx, |this, cx| {
                this.dictate_dl.retain(|(k, _, _)| *k != m.key);
                match done {
                    Ok(()) => {}
                    Err(e) if e == "stopped" => {}
                    Err(e) => {
                        let why = tf("{model} did not finish downloading: {e}.", &[("model", &m.name), ("e", &e)]);
                        this.dictate_dl_error = Some((m.key, why.clone()));
                        this.say_error(why, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A lane's model in use: the one chosen when it is here.
    pub fn lane_chosen(&self, lane: Lane) -> Option<&'static dictate::Model> {
        match lane {
            Lane::Speech => dictate::chosen(&self.cfg.app.dictate_model),
            Lane::Clean => kotoba_core::clean::chosen(&self.cfg.app.clean_model),
        }
    }

    /// A model of the lane taken up.
    pub fn lane_use(&mut self, lane: Lane, m: &'static dictate::Model, cx: &mut Context<Self>) {
        self.set(
            |app| match lane {
                Lane::Speech => app.dictate_model = m.key.to_string(),
                Lane::Clean => app.clean_model = m.key.to_string(),
            },
            cx,
        );
    }

    /// Post-processing turned on or off. On asks for a model on this Mac:
    /// with none, the list opens where one is downloaded.
    pub fn set_clean_on(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && self.lane_chosen(Lane::Clean).is_none() {
            self.say(t("Download a post-processing model first."), cx);
            return;
        }
        self.set(|app| app.clean_on = on, cx);
    }

    // -- the key ------------------------------------------------------------

    /// The keys pressed in the dictation key's field: ⌘ or ⌥ with a key,
    /// and ⇧ if wanted, one nothing else in the app has. Esc leaves it as
    /// it was.
    fn dictate_key_pressed(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        if !self.dictate_key_rec {
            return;
        }
        let m = &keystroke.modifiers;
        let key = keystroke.key.as_str();
        if key == "escape" {
            self.dictate_key_rec = false;
            self.dictate_key_note = None;
            cx.notify();
            return;
        }
        if matches!(key, "shift" | "control" | "alt" | "platform" | "function" | "cmd" | "") {
            return;
        }
        // An F key may be pressed alone; any other key wants ⌘ or ⌥.
        let f = dictate::f_key(key).is_some();
        if (!f && !(m.platform || m.alt)) || m.control || m.function {
            self.note_key(t("With ⌘ or ⌥.").into(), cx);
            return;
        }
        let mut binding = String::new();
        if m.platform {
            binding.push_str("secondary-");
        }
        if m.alt {
            binding.push_str("alt-");
        }
        if m.shift {
            binding.push_str("shift-");
        }
        binding.push_str(key);
        if crate::key_taken(&binding).is_some() {
            self.note_key(tf("{key} is taken.", &[("key", &binding_signs(&binding))]), cx);
            return;
        }
        self.set_key(self.key_for, binding, cx);
    }

    /// Why a key was not taken, in the line under its row's name, for as
    /// long as the note beside Updates stands (`settings_panel::NOTE_FOR`);
    /// then what the key does comes back. It stayed until the next press,
    /// after a pick from More for good.
    fn note_key(&mut self, words: String, cx: &mut Context<Self>) {
        let at = Instant::now();
        self.dictate_key_note = Some(words);
        self.dictate_key_noted = at;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(settings_panel::NOTE_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.dictate_key_noted == at && this.dictate_key_note.take().is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// A key back to its first one.
    pub fn reset_key(&mut self, which: Trigger, cx: &mut Context<Self>) {
        let first = kotoba_core::config::AppConfig::default();
        self.set_key(which, if which == Trigger::Control { first.control_key } else { first.dictate_key }, cx);
    }

    /// The key for dictation or for control: never the other's.
    pub fn set_key(&mut self, which: Trigger, key: String, cx: &mut Context<Self>) {
        let other = if which == Trigger::Control { &self.cfg.app.dictate_key } else { &self.cfg.app.control_key };
        if *other == key {
            self.key_for = which;
            self.note_key(tf("{key} is taken.", &[("key", &dictate_key_signs(&key))]), cx);
            return;
        }
        match which {
            Trigger::Dictate => self.set_dictate_key(key, cx),
            Trigger::Control => self.set_control_key(key, cx),
        }
    }

    /// Control on `key` from now, as `set_dictate_key`.
    fn set_control_key(&mut self, key: String, cx: &mut Context<Self>) {
        self.dictate_key_rec = false;
        self.dictate_key_note = None;
        self.control_tap_watch.reset();
        if self.cfg.app.control_key != key {
            self.key_use = None;
            let old = std::mem::replace(&mut self.cfg.app.control_key, key.clone());
            crate::move_control_key(&old, &key, cx);
            if let Err(e) = Config::edit(move |c| c.app.control_key = key) {
                self.say_error(tf("Could not save settings: {e}.", &[("e", &e)]), cx);
            }
            self.send_outside_key();
        }
        self.read_key_use(cx);
        cx.notify();
    }

    /// The agent for what needs the screen read, once the program is seen
    /// to be on this Mac. Looked for off the main thread: it may ask a shell.
    pub fn set_agent(&mut self, agent: &'static str, cx: &mut Context<Self>) {
        let keep = move |this: &mut Self, cx: &mut Context<Self>| this.set(|app| app.control_agent = agent.to_string(), cx);
        if agent.is_empty() {
            return keep(self, cx);
        }
        cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async move { crate::agent::find(agent).is_some() }).await;
            let _ = this.update(cx, |this, cx| {
                if found {
                    keep(this, cx);
                } else {
                    this.say_error(t("That agent is not on this Mac."), cx);
                }
            });
        })
        .detach();
    }

    /// Dictation on `key` from now: a binding, or modifiers tapped alone
    /// (`dictate::TAP_PREFIX`). Saved, and the old key let go at once.
    pub fn set_dictate_key(&mut self, key: String, cx: &mut Context<Self>) {
        self.dictate_key_rec = false;
        self.dictate_key_note = None;
        self.tap_watch.reset();
        if self.cfg.app.dictate_key != key {
            // What the Mac does with the old key says nothing of the new.
            self.key_use = None;
            let old = std::mem::replace(&mut self.cfg.app.dictate_key, key.clone());
            crate::move_dictate_key(&old, &key, cx);
            if let Err(e) = Config::edit(move |c| c.app.dictate_key = key) {
                self.say_error(tf("Could not save settings: {e}.", &[("e", &e)]), cx);
            }
            self.send_outside_key();
        }
        self.read_key_use(cx);
        cx.notify();
    }

    /// With Fn or one of F1 to F12 as dictation's key, ask what the Mac
    /// does with it too, for the guidance under the key's row. Asked
    /// again each time the window comes back, so it goes once the person
    /// has changed it in Keyboard settings.
    pub fn read_key_use(&mut self, cx: &mut Context<Self>) {
        let Some(key) = [&self.cfg.app.dictate_key, &self.cfg.app.control_key].into_iter().find(|k| key_has_use(k)).cloned() else { return };
        self.key_reads += 1;
        let n = self.key_reads;
        cx.spawn(async move |this, cx| {
            let job = cx
                .background_spawn(async move {
                    if dictate::f_key(&key).is_some() {
                        (!crate::sys::f_keys_standard()).then_some("printed")
                    } else {
                        crate::sys::fn_key_use()
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.key_reads != n || this.key_use == Some(job) {
                    return;
                }
                this.key_use = Some(job);
                cx.notify();
            });
        })
        .detach();
    }

    // -- the history and what the person tells dictation --------------------

    /// The microphones read again, off the main thread: a Bluetooth one
    /// can take a moment to answer. The list of them, open, takes in what
    /// came.
    pub fn read_mics(&mut self, cx: &mut Context<Self>) {
        self.mic_reads += 1;
        let n = self.mic_reads;
        cx.spawn(async move |this, cx| {
            let (mics, system) = cx.background_spawn(async { (dictate::microphones(), dictate::system_microphone()) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.mic_reads != n || (this.mics == mics && this.system_mic == system) {
                    return;
                }
                this.mics = mics;
                this.system_mic = system;
                this.refresh_pick(PickFor::Mic);
                cx.notify();
            });
        })
        .detach();
    }

    /// The microphone dictation listens to: `system` for the one the
    /// system has for input, else one by its id.
    pub fn set_mic(&mut self, id: &str, cx: &mut Context<Self>) {
        let (id, name) = match self.mics.iter().find(|m| m.id == id) {
            Some(m) => (m.id.clone(), m.name.clone()),
            None => (String::new(), String::new()),
        };
        self.set(|app| (app.dictate_mic, app.dictate_mic_name) = (id.clone(), name.clone()), cx);
    }

    /// What the microphone's field says: the system's, by the name of the
    /// one it has now, or the one chosen, said when it is not connected.
    pub fn mic_label(&self) -> String {
        let app = &self.cfg.app;
        if app.dictate_mic.is_empty() {
            return match &self.system_mic {
                Some(name) => tf("System ({name})", &[("name", name)]),
                None => t("System").to_string(),
            };
        }
        match self.mics.iter().find(|m| m.id == app.dictate_mic) {
            Some(m) => m.name.clone(),
            None => tf("{name} (not connected)", &[("name", &app.dictate_mic_name)]),
        }
    }

    /// How long the history keeps what was dictated, chosen on its list. A
    /// time that would delete something is asked about first, in the row's
    /// own place, with how many would go (`keep_asked`).
    pub fn choose_keep(&mut self, key: &str, cx: &mut Context<Self>) {
        let key = dictate::keep(key).0;
        self.keep_reads += 1;
        let n = self.keep_reads;
        cx.spawn(async move |this, cx| {
            let gone = cx.background_spawn(async move { dictate::would_go(key) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.keep_reads != n {
                    return;
                }
                if gone == 0 {
                    return this.set_dictate_keep(key, cx);
                }
                this.keep_asked = Some((key.to_string(), gone));
                cx.notify();
            });
        })
        .detach();
    }

    /// How long dictation's history keeps what it wrote: set, and what is
    /// older let go of now, off the main thread.
    pub fn set_dictate_keep(&mut self, key: &str, cx: &mut Context<Self>) {
        self.keep_asked = None;
        let key = dictate::keep(key).0.to_string();
        self.set(|app| app.dictate_keep = key.clone(), cx);
        cx.spawn(async move |this, cx| {
            let pruned = cx.background_executor().spawn(async move { dictate::prune(&key) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = pruned {
                    this.say_error(tf("The history was not trimmed: {e}.", &[("e", &e)]), cx);
                }
                this.refresh_history(cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// A list opened on a sheet over the settings, its field focused.
    pub fn open_words(&mut self, list: WordList, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.words_of(list).1 else { return };
        self.sheet_serial += 1;
        self.words_scroll = ScrollHandle::new();
        self.words_sheet = Some((list, self.sheet_serial));
        window.focus(&input.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    /// The sheet put away: it fades where it was, and the keys go back to
    /// the window, as its field is drawn no more.
    pub fn close_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.words_confirm = None;
        if self.words_sheet.take().is_some() {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// A list's words, and its field.
    pub fn words_of(&self, list: WordList) -> (&Vec<String>, Option<Entity<InputState>>) {
        match list {
            WordList::Terms => (&self.told.terms, self.term_input.clone()),
            WordList::Avoid => (&self.told.avoid, self.avoid_input.clone()),
        }
    }

    fn words_mut(&mut self, list: WordList) -> &mut Vec<String> {
        match list {
            WordList::Terms => &mut self.told.terms,
            WordList::Avoid => &mut self.told.avoid,
        }
    }

    /// The words in the list's field added to it and saved, and the field
    /// emptied for the next: several at once between commas or spaces
    /// (`dictate::terms_in`). One there already in other capitals takes
    /// the spelling given now.
    pub fn add_words(&mut self, list: WordList, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.words_of(list).1 else { return };
        let given = dictate::terms_in(input.read(cx).value().as_ref());
        if given.is_empty() {
            return;
        }
        let now = Instant::now();
        self.words_new.retain(|(l, _, _)| *l != list);
        for word in given {
            let words = self.words_mut(list);
            match words.iter().position(|t| t.to_lowercase() == word.to_lowercase()) {
                Some(ix) => words[ix] = word.clone(),
                None => words.push(word.clone()),
            }
            self.words_new.push((list, word, now));
        }
        self.save_words(list, cx);
        input.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// A word taken out of a list: it fades and closes up where it stood.
    pub fn remove_word(&mut self, list: WordList, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.words_of(list).0.len() {
            return;
        }
        let word = self.words_mut(list).remove(ix);
        self.words_leaving.push((list, ix, word, Instant::now()));
        self.save_words(list, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                this.words_leaving.retain(|(_, _, _, at)| at.elapsed() < FOLD_ANIM);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Every word of a list taken out, once Delete All was confirmed: they
    /// fade and close up where they stood.
    pub fn delete_words(&mut self, list: WordList, cx: &mut Context<Self>) {
        self.words_confirm = None;
        let gone = std::mem::take(self.words_mut(list));
        if gone.is_empty() {
            return cx.notify();
        }
        let now = Instant::now();
        for (ix, word) in gone.into_iter().enumerate() {
            self.words_leaving.push((list, ix, word, now));
        }
        self.save_words(list, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                this.words_leaving.retain(|(_, _, _, at)| at.elapsed() < FOLD_ANIM);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A list written, over what its file will hold when the write's turn
    /// comes, as the preferences are: a word another app added or took
    /// out meanwhile is joined in.
    fn save_words(&mut self, list: WordList, cx: &mut Context<Self>) {
        let ix = list as usize;
        let base = self.words_writing[ix].clone().unwrap_or_else(|| self.told_saved.words(list.part()).to_vec());
        let (app, words) = (self.cfg.app.clone(), self.words_of(list).0.clone());
        self.words_writing[ix] = Some(words.clone());
        self.on_told_thread(
            move || {
                let done = told::save_words_over(list.part(), &app, &base, &words);
                (words, done)
            },
            cx,
            move |this, (words, done), cx| {
                if this.words_writing[ix].as_ref() == Some(&words) {
                    this.words_writing[ix] = None;
                }
                match done {
                    // What the disk holds now, so the watcher's news of it is none.
                    Ok((written, joined)) => {
                        if joined && this.words_of(list).0 == &words {
                            *this.words_mut(list) = written.clone();
                            this.say_joined(list.part(), cx);
                        }
                        match list {
                            WordList::Terms => this.told_saved.terms = written,
                            WordList::Avoid => this.told_saved.avoid = written,
                        }
                        cx.notify();
                    }
                    Err(e) => this.say_file_error(list.part(), &e, cx),
                }
            },
        );
    }

    /// Put `text` on the clipboard, and have the button `key` show a tick
    /// for a moment.
    pub fn copy_text(&mut self, key: SharedString, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                if this.copied.as_ref() == Some(&key) {
                    this.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // -- the look -----------------------------------------------------------

    /// System, light or dark: drawn now and kept for the next launch.
    pub fn set_appearance(&mut self, choice: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set(|app| app.appearance = choice.to_string(), cx);
        crate::look::apply(choice, Some(window), cx);
    }

    /// The menu bar icon's two clicks swapped: the left shows its menu.
    pub fn set_bar_swap(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set(|app| app.bar_swap = on, cx);
        crate::sys::set_menu_bar(self.cfg.app.bar_swap, self.cfg.app.bar_icon);
    }

    /// Whether the icon is in the menu bar.
    pub fn set_bar_icon(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set(|app| app.bar_icon = on, cx);
        crate::sys::set_menu_bar(self.cfg.app.bar_swap, self.cfg.app.bar_icon);
    }

    /// The window's language set to `choice` (`system`, or a code of
    /// `i18n::CHOICES`), at once: the window, its menu bar menu and, on a
    /// Mac, the app's own language in the system's eyes, which its
    /// questions (the microphone's) are asked in from the next launch.
    pub fn set_language(&mut self, choice: &str, cx: &mut Context<Self>) {
        let choice = if choice == "system" || crate::i18n::CHOICES.iter().any(|(c, _, _)| *c == choice) { choice.to_string() } else { "system".to_string() };
        crate::sys::set_own_language((choice != "system").then_some(choice.as_str()));
        crate::i18n::set(&choice);
        self.name_menu();
        crate::set_menus(cx);
        self.lang_at = Some(Instant::now());
        self.set(|app| app.language = choice.clone(), cx);
    }

    /// Kotoba made to open at login, or not. The system may want the
    /// person's word in Login Items first, which the row then says.
    pub fn set_login(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = crate::sys::set_login(on) {
            self.say_error(tf("Could not change opening at login: {e}", &[("e", &e)]), cx);
        }
        self.login = crate::sys::login();
        cx.notify();
    }

    // -- updates ------------------------------------------------------------

    /// The day's look for a newer Kotoba, when the setting allows: made now
    /// if a day has passed since the last, else a wait for when it has. It
    /// is the same check the button makes, but quiet unless it finds
    /// something or cannot reach GitHub. Asked for at launch, as the switch
    /// is turned on, after each check and as the Mac wakes.
    fn check_updates_when_due(&mut self, cx: &mut Context<Self>) {
        self.check_due = None;
        if !self.cfg.app.check_updates || self.update.checking || self.update.installing {
            return;
        }
        // Not in the first moments of a launch, which has more to do.
        let left = (self.update.last_check + 86_400. - now_secs()).clamp(20., 86_400.);
        self.check_due = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs_f64(left)).await;
            let _ = this.update(cx, |this, cx| {
                if !this.cfg.app.check_updates || this.update.checking || this.update.installing || now_secs() - this.update.last_check < 86_399. {
                    return;
                }
                this.update.automatic = true;
                this.update.error.clear();
                this.run_check(cx);
            });
        }));
    }

    /// Check for Updates… in a menu, or the version that waits, by its name:
    /// About, where both are done, and the look begun.
    pub fn ask_updates(&mut self, cx: &mut Context<Self>) {
        self.show_settings(Some("about"), cx);
        if self.update.available.is_none() && !self.update.installing {
            self.check_updates_now(cx);
        }
    }

    pub fn check_updates_now(&mut self, cx: &mut Context<Self>) {
        if self.update.checking {
            return;
        }
        self.update.automatic = false;
        self.update.answered = false;
        self.update.error.clear();
        self.run_check(cx);
    }

    /// Ask GitHub for the newest release, on a thread. The time and the
    /// answer are kept in `state/update.json` so the daily check knows
    /// when it last ran.
    fn run_check(&mut self, cx: &mut Context<Self>) {
        self.update.checking = true;
        self.update.said.set(Said::New);
        self.update.last_check = now_secs();
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let got = update::latest();
            if let Ok(latest) = &got {
                let _ = update::UpdateState { last_check: now_secs(), latest: latest.clone() }.save();
            }
            let _ = tx.send(got);
        });
        cx.spawn(async move |this, cx| {
            let got = rx.await.unwrap_or_else(|_| Err("the check stopped".into()));
            let _ = this.update(cx, |this, cx| this.on_update(UpdateEvent::Checked(got), cx));
        })
        .detach();
        cx.notify();
    }

    /// Fetch the newer version's installer and put it in place, on a
    /// thread, reporting as it goes. Ends in a relaunch or a failure.
    pub fn install_update_now(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update.available.clone() else { return };
        if self.update.installing {
            return;
        }
        self.update.installing = true;
        self.update.install_error.clear();
        self.update.progress = Some((0, None));
        self.update.said.set(Said::New);
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let progress = |done: u64, total: Option<u64>| {
                let _ = tx.unbounded_send(UpdateEvent::Downloading { done, total });
            };
            let file = match update::download(&version, &progress) {
                Ok(f) => f,
                Err(e) => {
                    let _ = tx.unbounded_send(UpdateEvent::InstallFailed(e));
                    return;
                }
            };
            let _ = tx.unbounded_send(UpdateEvent::Installing);
            let _ = tx.unbounded_send(match update::install(&file) {
                Ok(()) => UpdateEvent::Relaunch,
                Err(e) => UpdateEvent::InstallFailed(e),
            });
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(ev) = rx.next().await {
                if this.update(cx, |this, cx| this.on_update(ev, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub fn set_check_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set(|app| app.check_updates = on, cx);
        self.check_updates_when_due(cx);
    }

    fn on_update(&mut self, ev: UpdateEvent, cx: &mut Context<Self>) {
        match ev {
            UpdateEvent::Checked(Ok(latest)) => {
                self.update.checking = false;
                self.update.answered = true;
                self.update.available = update::is_newer(&latest, update::current_version()).then_some(latest);
            }
            UpdateEvent::Checked(Err(e)) => {
                self.update.checking = false;
                self.update.answered = true;
                // Said for the daily check too: the person learns GitHub
                // could not be reached without having pressed anything.
                self.update.error = e;
            }
            UpdateEvent::Downloading { done, total } => self.update.progress = Some((done, total)),
            UpdateEvent::Installing => self.update.progress = None,
            // The new app is in place and starts once this one has left.
            UpdateEvent::Relaunch => cx.quit(),
            UpdateEvent::InstallFailed(e) => {
                self.update.installing = false;
                self.update.progress = None;
                self.update.install_error = e;
            }
        }
        // What the note beside "Updates" says changed: it stands its time
        // again from when it is drawn.
        self.update.said.set(Said::New);
        if !self.update.installing {
            self.name_menu();
            self.check_updates_when_due(cx);
        }
        cx.notify();
    }

    // -- probes -------------------------------------------------------------

    /// `KOTOBA_GO`, a step of it: a state of the settings or of dictation
    /// reached from a script, to be looked at (`docs/probing.md`).
    pub fn go_step(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        // A state of the Updates row stands its time from when it is
        // drawn, as an answer from GitHub does.
        if matches!(step, "checking" | "uptodate" | "checkfailed" | "found" | "downloading" | "installing" | "installfailed") {
            self.update.said.set(Said::New);
        }
        match step {
            "history" => self.open_history(cx),
            "close" => {
                self.close_history(window, cx);
                self.close_words(window, cx);
            }
            "terms" => self.open_words(WordList::Terms, window, cx),
            // Copy All on the open sheet.
            "copyall" => {
                if let Some((list, _)) = self.words_sheet {
                    let all = self.words_of(list).0.join(", ");
                    self.copy_text(format!("{}-copy-all", list.key()).into(), all, cx);
                }
            }
            // Delete All on the open sheet, and its confirmation.
            "deleteall" => self.words_confirm = self.words_sheet.map(|(l, _)| l),
            "deleteyes" => {
                if let Some(list) = self.words_confirm {
                    self.delete_words(list, cx);
                }
            }
            "avoid" => self.open_words(WordList::Avoid, window, cx),
            // The history's: words typed in its search, the first row
            // deleted, and put back.
            s if s.starts_with("search:") => {
                if let Some(field) = self.history_search.clone() {
                    let words = s["search:".len()..].replace('_', " ");
                    field.update(cx, |s, cx| s.set_value(words, window, cx));
                    // Set by code it says nothing of the change.
                    let sought = field.clone();
                    sought.update(cx, |_, cx| cx.emit(InputEvent::Change));
                }
            }
            "forget" => {
                if let Some(said) = self.first_said() {
                    self.forget_said(said, cx);
                }
            }
            // The voice at its foot: played or paused, gone along, the wave
            // pressed (`click:`), and what was heard or all of it shown.
            "play" => self.play_or_pause(cx),
            "forgetall" => self.ask_forget_all(cx),
            "forgetyes" => self.forget_all(cx),
            s if s.starts_with("keep:") => self.choose_keep(&s["keep:".len()..], cx),
            "keepyes" => {
                if let Some((key, _)) = self.keep_asked.take() {
                    self.set_dictate_keep(&key, cx);
                }
            }
            "saidmenu" => {
                if let Some(said) = self.first_said() {
                    self.pick_toggle(PickFor::Said(said.at), cx);
                }
            }
            "putback" => {
                self.undo_forget(cx);
            }
            "copylast" => self.copy_last(cx),
            // What the pill says, as a dictation that failed has it.
            s if s.starts_with("pill:") => {
                self.pill = crate::pill::open(cx);
                self.pill_tell(s["pill:".len()..].replace('_', " "), cx);
            }
            // The permissions drawn as if both were given.
            "trusted" => {
                self.outside_on = true;
                self.mic = crate::sys::Mic::Allowed;
            }
            // The settings window that tall, in points.
            s if s.starts_with("tall:") => {
                let tall = s["tall:".len()..].parse().map_or(LEAST.height, px);
                window.resize(size(SIZE.width, tall));
            }
            // That wide and that tall, as a hand on its edge makes it.
            s if s.starts_with("size:") => {
                let mut n = s["size:".len()..].split(',').filter_map(|n| n.parse().ok()).map(px);
                if let (Some(w), Some(h)) = (n.next(), n.next()) {
                    window.resize(size(w, h));
                }
            }
            "pick:dictate-key" => self.pick_toggle(PickFor::DictateKey, cx),
            "pick:control-key" => self.pick_toggle(PickFor::ControlKey, cx),
            "control" => self.toggle_control(cx),
            // Kotoba stepped back from the front, as it is when the person
            // works in another app.
            "hide" => cx.hide(),
            // What the app in front shows, as an agent reads it, into a file.
            s if s.starts_with("look:") => {
                let file = s["look:".len()..].to_string();
                cx.background_spawn(async move {
                    let _ = std::fs::write(file, crate::act::look().unwrap_or_else(|e| e));
                })
                .detach();
            }
            "glow:on" => crate::glow::show(),
            "glow:off" => crate::glow::hide(),
            "glow:think" => crate::glow::thinking(),
            s if s.starts_with("glow:level:") => crate::glow::level(s["glow:level:".len()..].parse().unwrap_or(0.)),
            s if s.starts_with("glowshot:") => {
                if let Some(n) = crate::glow::number() {
                    let _ = crate::sys::shoot_number(n, std::path::Path::new(&s["glowshot:".len()..]));
                }
            }
            s if s.starts_with("agent:") => {
                let agent = crate::agent::AGENTS.iter().find(|a| **a == &s["agent:".len()..]).copied().unwrap_or("");
                self.set_agent(agent, cx);
            }
            // What was said, as words, carried out as if heard: nothing is
            // recorded, and the steps are real. `say:<words_with_underscores>`.
            s if s.starts_with("say:") => {
                let words = s["say:".len()..].replace('_', " ");
                self.controlling = true;
                crate::glow::show();
                self.carry_words(words, cx);
            }
            s if s.starts_with("group:") => {
                if let Some(g) = KeyGroup::ALL.into_iter().find(|g| g.key() == &s["group:".len()..]) {
                    self.open_key_group(g, cx);
                }
            }
            "pick:dictate-keep" => self.pick_toggle(PickFor::DictateKeep, cx),
            "pick:mic" => self.pick_toggle(PickFor::Mic, cx),
            "pick:language" => self.pick_toggle(PickFor::Language, cx),
            "pick:file:preferences" => self.pick_toggle(PickFor::File(told::Part::Preferences), cx),
            "pick:file:terms" => self.pick_toggle(PickFor::File(told::Part::Terms), cx),
            "pick:file:avoid" => self.pick_toggle(PickFor::File(told::Part::Avoid), cx),
            "pick:folder" => self.pick_toggle(PickFor::Folder, cx),
            step if step.starts_with("folder:") => self.set_folder(&step["folder:".len()..], cx),
            "dark" => self.set_appearance("dark", window, cx),
            "light" => self.set_appearance("light", window, cx),
            "key" => self.toggle_dictation(cx),
            "reset" => self.reset_key(Trigger::Dictate, cx),
            // Each state the Updates row comes to, drawn; nothing is
            // fetched. `check` is the button's own press: a real check.
            "check" => self.check_updates_now(cx),
            "checking" => self.update.checking = true,
            "uptodate" => self.update.answered = true,
            "checkfailed" => {
                self.update.answered = true;
                self.update.error = "GitHub answered 404".into();
            }
            "found" => self.update.available = Some("9.9.9".into()),
            "downloading" => {
                self.update.available = Some("9.9.9".into());
                self.update.installing = true;
                self.update.progress = Some((100, Some(100)));
            }
            "installing" => {
                self.update.available = Some("9.9.9".into());
                self.update.installing = true;
                self.update.progress = None;
            }
            "installfailed" => {
                self.update.available = Some("9.9.9".into());
                self.update.install_error = "the disk image could not be opened".into();
            }
            // Opening at login waiting on the person in Login Items, the
            // microphone refused, a key not taken, a download stopped.
            "loginwait" => self.login = crate::sys::Login::Waiting,
            // A made-up address: a real one would start the app that takes it.
            "unopened" => crate::sys::try_open("kotoba-nothing-takes-this://here", "kotoba-nothing-takes-this://here".into()),
            "micrefused" => self.mic = crate::sys::Mic::Refused,
            "keytaken" => {
                self.key_for = Trigger::Dictate;
                self.note_key(tf("{key} is taken.", &[("key", &binding_signs("secondary-shift-space"))]), cx);
            }
            "dlerror" => {
                if let Some(m) = dictate::MODELS.iter().find(|m| !dictate::installed(m)) {
                    self.dictate_dl_error = Some((m.key, tf("{model} did not finish downloading: {e}.", &[("model", &m.name), ("e", &"the connection was lost")])));
                }
            }
            // The notes that ask for a permission drawn as if neither
            // were given.
            "untrusted" => {
                self.outside_on = false;
                self.mic = crate::sys::Mic::Unasked;
            }
            "get" => {
                if let Some(m) = dictate::MODELS.iter().rev().find(|m| !dictate::installed(m)) {
                    self.download_model(m, cx);
                }
            }
            // Escape, as a press of it does.
            "escape" => {
                self.cancel_dictation(cx);
            }
            "dictate:pretend" => {
                self.mic_levels.clear();
                self.pill = crate::pill::open(cx);
                self.dictation = Dictation::Listening(dictate::Recorder::pretend(Vec::new()));
                self.tick_dictation(cx);
            }
            // Listening to a recording in place of the microphone, the other
            // key's press or Escape ending it as they do.
            s if s.starts_with("listen:file:") => {
                let bytes = std::fs::read(&s["listen:file:".len()..]).unwrap_or_default();
                let audio = dictate::wav_samples(&bytes).map(|(s, ch, rate)| dictate::to_whisper(&s, ch, rate)).unwrap_or_default();
                self.mic_levels.clear();
                self.dictation = Dictation::Listening(dictate::Recorder::pretend(audio));
                self.listening = Instant::now();
                if self.pill.is_none() {
                    self.pill = crate::pill::open(cx);
                }
                self.pill_shows(cx);
                self.settle();
                self.tick_dictation(cx);
            }
            // The window taken for the one in use, for words that go into a
            // field of its own.
            "inwindow" => self.window_active = true,
            // The window closed and opened again, and the section it opens at
            // printed: the steps after it have no window.
            "reopen" => {
                window.remove_window();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.show_settings(None, cx);
                        eprintln!("kotoba: opened at {}", this.section);
                    });
                })
                .detach();
            }
            // What Accessibility says stands before the caret in an app, by
            // its process.
            s if s.starts_with("caret:") => {
                let app = s["caret:".len()..].parse().unwrap_or(0);
                cx.background_spawn(async move { eprintln!("kotoba: caret {:?}", crate::act::before_in(app)) }).detach();
            }
            "menus" => eprintln!("kotoba: menus {:?}", crate::sys::menu_names()),
            "bar" => eprintln!("kotoba: bar {:?}", crate::sys::menu_bar_frame()),
            s if s.starts_with("menushot:") => crate::sys::shoot_menu(std::path::PathBuf::from(&s["menushot:".len()..])),
            s if s.starts_with("language:") => self.set_language(&s["language:".len()..], cx),
            s if s.starts_with("clean:") => self.set_clean_on(&s["clean:".len()..] == "on", cx),
            s if s.starts_with("barswap:") => self.set_bar_swap(&s["barswap:".len()..] == "on", cx),
            s if s.starts_with("login:") => self.set_login(&s["login:".len()..] == "on", cx),
            s if s.starts_with("baricon:") => self.set_bar_icon(&s["baricon:".len()..] == "show", cx),
            "away" => eprintln!("kotoba: trusted {} outside {} mic {:?}", crate::sys::trusted(), self.outside_on, crate::sys::mic()),
            s if s.starts_with("section:") => self.show_settings(section_named(&s["section:".len()..]), cx),
            // Words typed into a list's field and added, as Enter does:
            // `words:avoid:like,so` (a comma for a space).
            s if s.starts_with("words:") => {
                let mut parts = s["words:".len()..].splitn(2, ':');
                let list = if parts.next() == Some("avoid") { WordList::Avoid } else { WordList::Terms };
                if let Some(input) = self.words_of(list).1 {
                    let typed = parts.next().unwrap_or("").replace(',', " ");
                    input.update(cx, |s, cx| s.set_value(typed, window, cx));
                    self.add_words(list, window, cx);
                }
            }
            // The first word of a list taken out: `unword:terms`.
            s if s.starts_with("unword:") => self.remove_word(if s.ends_with("avoid") { WordList::Avoid } else { WordList::Terms }, 0, cx),
            s if s.starts_with("notice:") => self.say(s["notice:".len()..].replace('_', " "), cx),
            s if s.starts_with("fstate:") => {
                crate::sys::F_STATE_PROBE.store(s["fstate:".len()..].parse().unwrap_or(-1), Ordering::Relaxed);
                self.read_key_use(cx);
            }
            s if s.starts_with("fnuse:") => {
                crate::sys::FN_USE_PROBE.store(s["fnuse:".len()..].parse().unwrap_or(-1), Ordering::Relaxed);
                self.read_key_use(cx);
            }
            s if s.starts_with("dictatekey:") => self.set_dictate_key(s["dictatekey:".len()..].to_string(), cx),
            // A 16-bit WAV file written down as the microphone's recording
            // is, and put where the person is.
            s if s.starts_with("dictate:file:") => {
                let path = std::path::PathBuf::from(&s["dictate:file:".len()..]);
                self.pill = crate::pill::open(cx);
                self.write_down(
                    move || {
                        let bytes = std::fs::read(&path).unwrap_or_default();
                        dictate::wav_samples(&bytes).map(|(s, ch, rate)| dictate::to_whisper(&s, ch, rate)).unwrap_or_default()
                    },
                    cx,
                );
            }
            // A recording followed, as control's key does when it stops.
            s if s.starts_with("control:file:") => {
                let path = std::path::PathBuf::from(&s["control:file:".len()..]);
                self.controlling = true;
                crate::glow::show();
                self.carry_out(
                    move || {
                        let bytes = std::fs::read(&path).unwrap_or_default();
                        dictate::wav_samples(&bytes).map(|(s, ch, rate)| dictate::to_whisper(&s, ch, rate)).unwrap_or_default()
                    },
                    cx,
                );
            }
            s if s.starts_with("pillshot:") => {
                let path = std::path::PathBuf::from(&s["pillshot:".len()..]);
                // One saying how it ended is no longer Kotoba's.
                if let Some(pill) = self.pill.or_else(|| cx.windows().into_iter().find_map(|w| w.downcast::<crate::pill::Pill>())) {
                    let _ = pill.update(cx, |_, window, _| eprintln!("kotoba: pill {:?} {:?}", window.bounds(), crate::sys::shoot_window(window, &path)));
                }
            }
            other => eprintln!("kotoba: KOTOBA_GO: no step {other:?}"),
        }
        cx.notify();
    }
}

/// How one thing said to control ended.
enum Done {
    Done,
    Silence,
    /// Words from the agent, in the language spoken.
    Said(String),
    Word(&'static str),
    NeedsAgent,
    Failed(String),
}

/// What was recorded written down, then followed (`follow`). The terms and
/// the words to avoid hold here as in dictation: what is typed is theirs.
fn do_what_was_said(audio: Vec<f32>, model: &'static dictate::Model, planner: &'static dictate::Model, terms: &[String], avoided: &[String], agent: &str, stop: &dictate::Stop) -> Done {
    if stop.stopped() {
        return Done::Done;
    }
    if audio.iter().all(|s| *s == 0.0) {
        return Done::Silence;
    }
    let words = match dictate::transcribe(model, &audio, terms, stop) {
        Ok(words) => dictate::avoid(&dictate::spell(&words, terms), avoided),
        Err(e) => return Done::Failed(e),
    };
    // An agent may be at it for minutes.
    drop(audio);
    if words.is_empty() {
        return Done::Word(t("Nothing heard"));
    }
    follow(&words, planner, agent, stop)
}

/// The steps for what was said worked out and carried out, or handed to
/// the agent when it needs the screen read.
fn follow(words: &str, planner: &'static dictate::Model, agent: &str, stop: &dictate::Stop) -> Done {
    use kotoba_core::control::{self, Step};
    let front = crate::act::front().map(|f| f.name).unwrap_or_default();
    let steps = match control::steps(planner, words, &front, stop) {
        Ok(Some(steps)) if !steps.is_empty() => steps,
        Ok(_) => return Done::Word(t("Not understood")),
        Err(e) => return Done::Failed(e),
    };
    if crate::sys::behind() {
        eprintln!("kotoba: would do {steps:?}");
        return Done::Done;
    }
    if steps.contains(&Step::Ask) {
        if agent.is_empty() {
            return Done::NeedsAgent;
        }
        return match crate::agent::run(agent, words, stop) {
            Ok(said) if said.is_empty() => Done::Done,
            Ok(said) => Done::Said(said),
            Err(e) if e.is_empty() => Done::Done,
            Err(e) => Done::Failed(e),
        };
    }
    use crate::act::Failed;
    match crate::act::run(&steps, words, false, stop) {
        Ok(()) | Err(Failed::Stopped) => Done::Done,
        Err(Failed::NoApp(name)) => Done::Said(tf("No app called {name}", &[("name", &name)])),
        Err(Failed::NoItem(name) | Failed::NotOnScreen(name)) => Done::Said(tf("No {name} here", &[("name", &name)])),
        Err(Failed::Terminal) => Done::Word(t("Press Return yourself")),
        Err(Failed::Unopened(url)) => Done::Said(no_opener(&url)),
        Err(Failed::Broke(e)) => Done::Failed(e),
    }
}

/// What is said of a link, a file or a folder that nothing opens.
fn no_opener(what: &str) -> String {
    tf("No app on this computer opens {what}", &[("what", &what)])
}

/// What was written down, where in the app in front it goes, and why the
/// history did not keep it.
#[derive(Default)]
struct Written {
    words: String,
    place: crate::act::Place,
    unkept: Option<String>,
}

/// One recording's way to words, on the writer's thread.
struct Writing {
    model: &'static dictate::Model,
    cleaner: Option<&'static dictate::Model>,
    rules: String,
    terms: Vec<String>,
    avoided: Vec<String>,
    /// They are to be pasted into the app in front.
    pasted: bool,
    stop: dictate::Stop,
}

impl Writing {
    /// `long` is one Escape keeps: where no words came of it, the model
    /// failing or hearing none, the history has its recording alone.
    fn run(self, audio: Vec<f32>, long: bool) -> Result<Written, NotWritten> {
        let stop = &self.stop;
        if stop.stopped() {
            return Ok(Written::default());
        }
        if audio.iter().all(|s| *s == 0.0) {
            return Err(NotWritten::Silence);
        }
        let saved = || dictate::keep(&Config::load().app.dictate_keep);
        // The recording is written while the model hears it, which takes far
        // longer: the words wait for no disk.
        let (heard, sound) = std::thread::scope(|s| {
            let sound = (saved().2 != Some(0)).then(|| {
                s.spawn(|| {
                    crate::sys::waited_for();
                    dictate::keep_sound(&audio)
                })
            });
            (dictate::transcribe(self.model, &audio, &self.terms, stop), sound.and_then(|s| s.join().ok()).flatten())
        });
        // Ten minutes are 38 MB, and the clean-up takes its time.
        let secs = audio.len() as f32 / dictate::RATE as f32;
        drop(audio);
        let done = heard.map(|heard| self.tidied(&heard));
        let (words, heard) = done.as_ref().map(|(w, h)| (w.clone(), h.clone())).unwrap_or_default();
        if stop.stopped() || words.is_empty() && !(long && sound.is_some()) {
            sound.iter().for_each(dictate::drop_sound);
            return done.map(|_| Written::default()).map_err(NotWritten::Failed);
        }
        let said = dictate::Said { at: chrono::Utc::now().timestamp(), words: words.clone(), secs, model: self.model.key.to_string(), raw: (words != heard).then_some(heard), sound };
        // As the settings say now: "Don't save" may have been chosen since.
        let unkept = dictate::remember(&said, saved().0).err().map(|e| e.to_string());
        done.map_err(NotWritten::Failed)?;
        let place = if self.pasted && !words.is_empty() { crate::act::place() } else { Default::default() };
        Ok(Written { words, place, unkept })
    }

    /// The words to write, and as they were heard.
    fn tidied(&self, heard: &str) -> (String, String) {
        let heard = dictate::spell(heard, &self.terms);
        // The words never to be written left out, before the clean-up sees
        // them and again after it.
        let mut words = dictate::avoid(&heard, &self.avoided);
        // Cleaned up when that is on; as it was heard when the model fails
        // or does not keep to what was said.
        if let Some(cleaner) = self.cleaner.filter(|_| !words.is_empty() && !self.stop.stopped()) {
            match kotoba_core::clean::tidy(cleaner, &words, &self.rules, &self.terms, &self.stop) {
                Ok(Some(tidied)) => words = dictate::avoid(&tidied, &self.avoided),
                Ok(None) => {}
                Err(e) => eprintln!("kotoba: post-processing: {e}"),
            }
        }
        (words, heard)
    }
}

/// Why nothing was written: the system handed silence, or the model failed.
enum NotWritten {
    Silence,
    Failed(String),
}

/// Seconds since 1970, as `state/update.json` keeps them.
fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The settings window: a window of the system's with its title bar
/// clear and its traffic lights over the rail, the size of Emaki's
/// settings panel. Its content is the app's one `Kotoba`.
fn open_window(this: Entity<Kotoba>, cx: &mut App) {
    let bounds = Bounds::centered(None, SIZE, cx);
    let titlebar = TitlebarOptions { title: Some("Kotoba".into()), appears_transparent: true, traffic_light_position: Some(point(px(17.), px(19.))) };
    let opened = cx.open_window_sync(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar),
            window_min_size: Some(LEAST),
            app_id: Some("kotoba".into()),
            // The top of the window is the app's to drag by (`drag_region`):
            // left to AppKit, a press on a control there moved the window.
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            let handle = window.window_handle().downcast::<Root>();
            this.update(cx, |k, cx| {
                if let Some(h) = handle {
                    k.attach(h, window, cx);
                }
            });
            cx.new(|cx| Root::new(this.clone(), window, cx))
        },
    );
    match opened {
        Ok(handle) => {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            probe(this, handle, cx);
        }
        Err(e) => eprintln!("kotoba: could not open the settings: {e}"),
    }
}

/// `KOTOBA_GO` steps, five seconds apart and the first a second in, or, where
/// one of them is `wait=<ms>`, one after another with the waits asked for; and
/// `KOTOBA_SHOT`, a picture of the window that many seconds in
/// (`KOTOBA_SHOT_AFTER`, five by default), after which the app quits.
/// Each is done for the first window a launch opens.
fn probe(this: Entity<Kotoba>, handle: WindowHandle<Root>, cx: &mut App) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Ok(steps) = std::env::var("KOTOBA_GO") {
        let steps: Vec<String> = steps.split(';').map(str::to_string).filter(|s| !s.is_empty()).collect();
        let timed = steps.iter().any(|s| s.starts_with("wait="));
        let k = this.clone();
        cx.spawn(async move |cx| {
            for (ix, step) in steps.into_iter().enumerate() {
                if let Some(ms) = step.strip_prefix("wait=") {
                    cx.background_executor().timer(Duration::from_millis(ms.parse().unwrap_or(0))).await;
                    continue;
                }
                if !timed {
                    cx.background_executor().timer(Duration::from_secs(if ix == 0 { 1 } else { 5 })).await;
                }
                // What follows is given to the window as the pointer and the
                // keyboard give it, from here and not from `Kotoba`, which
                // hears it.
                let (name, rest) = step.split_once(':').unwrap_or((step.as_str(), ""));
                let n: Vec<f32> = rest.split(':').filter_map(|v| v.parse().ok()).collect();
                let modifiers = Modifiers::default();
                let give = |event: PlatformInput, cx: &mut AsyncApp| {
                    let _ = cx.update_window(handle.into(), move |_, window, cx| {
                        window.dispatch_event(event, cx);
                    });
                };
                match (name, &n[..]) {
                    // The wheel turned there, in points from the window's
                    // top left.
                    ("wheel", &[x, y, dy]) => {
                        for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended] {
                            give(PlatformInput::Scroll(ScrollEvent { position: point(px(x), px(y)), delta: ScrollDelta::Pixels(point(px(0.), px(dy / 3.))), modifiers, touch_phase: phase, ..Default::default() }), cx);
                        }
                        continue;
                    }
                    // A flick begun at one place whose momentum goes on over
                    // another.
                    ("carry", &[x, y, to_x, to_y, dy]) => {
                        for (ix, phase) in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Moved, TouchPhase::Moved, TouchPhase::Ended].into_iter().enumerate() {
                            let position = if ix < 2 { point(px(x), px(y)) } else { point(px(to_x), px(to_y)) };
                            give(PlatformInput::Scroll(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy / 5.))), modifiers, touch_phase: phase, ..Default::default() }), cx);
                            cx.background_executor().timer(Duration::from_millis(16)).await;
                        }
                        continue;
                    }
                    ("move", &[x, y]) => {
                        give(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(x), px(y)), pressed_button: None, modifiers }), cx);
                        continue;
                    }
                    // A press there and its release, a frame between, as a
                    // hand gives them: what shuts at the one must not open
                    // again at the other.
                    // The right button's.
                    ("rightclick", &[x, y]) => {
                        let position = point(px(x), px(y));
                        give(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                        give(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false }), cx);
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                        give(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 }), cx);
                        continue;
                    }
                    // Pressed at the first place, carried to the second and
                    // let go there.
                    ("drag", &[x, y, to_x, to_y]) => {
                        let (from, to) = (point(px(x), px(y)), point(px(to_x), px(to_y)));
                        give(PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }), cx);
                        give(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, modifiers, click_count: 1, first_mouse: false }), cx);
                        for n in 1..=6 {
                            cx.background_executor().timer(Duration::from_millis(30)).await;
                            give(PlatformInput::MouseMove(MouseMoveEvent { position: from + (to - from) * (n as f32 / 6.), pressed_button: Some(MouseButton::Left), modifiers }), cx);
                        }
                        cx.background_executor().timer(Duration::from_millis(30)).await;
                        give(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, modifiers, click_count: 1 }), cx);
                        continue;
                    }
                    ("click", &[x, y]) => {
                        let position = point(px(x), px(y));
                        give(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                        give(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false }), cx);
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                        give(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 }), cx);
                        continue;
                    }
                    _ => {}
                }
                // A key pressed in the window, through its bindings
                // (`keys:cmd-w`).
                if let Some(key) = step.strip_prefix("keys:").and_then(|k| Keystroke::parse(k).ok()) {
                    let _ = cx.update_window(handle.into(), move |_, window, cx| window.dispatch_keystroke(key, cx));
                    continue;
                }
                // The file browser's own steps (`panelgo:<folder>`,
                // `panelpress:<key>`), and a picture of its window.
                if step.starts_with("panel") {
                    cx.update(|cx| {
                        if let Some(b) = file_browser::browser(cx) {
                            b.update(cx, |b, cx| b.probe(&step, cx));
                        }
                    });
                    continue;
                }
                let browser = cx.update(|cx| file_browser::browser(cx).and_then(|b| b.read(cx).window()));
                if let (Some(path), Some(w)) = (step.strip_prefix("browsershot=").map(std::path::PathBuf::from), browser) {
                    let _ = cx.update_window(w, move |_, window, _| {
                        if let Err(e) = crate::sys::shoot_window(window, &path) {
                            eprintln!("kotoba: KOTOBA_GO: browsershot: {e}");
                        }
                    });
                    continue;
                }
                // A picture there and then, the window left open; after
                // `fresh`, of the window drawn anew: the two are the same, or
                // something changed and asked for no draw.
                if let Some(path) = step.strip_prefix("shot=").map(std::path::PathBuf::from) {
                    let _ = cx.update_window(handle.into(), move |_, window, _| {
                        if let Err(e) = crate::sys::shoot_window(window, &path) {
                            eprintln!("kotoba: KOTOBA_GO: shot: {e}");
                        }
                    });
                    continue;
                }
                if step == "fresh" {
                    let _ = cx.update_window(handle.into(), |_, window, _| window.refresh());
                    continue;
                }
                if step == "quit" {
                    cx.update(|cx| cx.quit());
                    continue;
                }
                let k = k.clone();
                let _ = cx.update_window(handle.into(), move |_, window, cx| k.update(cx, |k, cx| k.go_step(&step, window, cx)));
            }
        })
        .detach();
    }
    if let Some(path) = std::env::var_os("KOTOBA_SHOT").filter(|p| !p.is_empty()) {
        let after = std::env::var("KOTOBA_SHOT_AFTER").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs_f64(after)).await;
            let _ = handle.update(cx, |_, window, cx| {
                if let Err(e) = crate::sys::shoot_window(window, std::path::Path::new(&path)) {
                    eprintln!("kotoba: KOTOBA_SHOT: {e}");
                }
                cx.quit();
            });
        })
        .detach();
    }
}
