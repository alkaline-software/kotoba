//! Dictation's history: a sheet over the settings, a page of what was said,
//! the newest first under the day it was said, and at its foot the voice of
//! the one chosen (`docs/design.md`, The history).
//!
//! A row is its time, its words and its length. Under the pointer the time
//! gives its place to Play and the length to what can be done with it, so
//! nothing comes that has no room. The recording is played at the foot, by
//! its own wave, one at a time (`player.rs`). A long text is folded, and
//! what was heard is asked for where it is not what was written.
//!
//! It grows for as long as Kotoba is used, so only the rows in sight are
//! made (gpui's `list`, which learns a row's height as it is drawn), the
//! file is read off the main thread, and a row deleted or put back opens
//! or closes its own room, those under it moving with it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};
use kotoba_core::dictate::{self, Said};
use kotoba_core::sound::LEVELS;

use crate::controls::hung_by;
use crate::i18n::{count, t, tf};
use crate::kotoba::{Kotoba, PickFor, PickRow};
use crate::player::{clock, Player};
use crate::settings::{empty_sheet, soft_field};
use crate::widgets::{hover_layer, lit, lively, mix, next_frame, page_in, run, said_day, same_room, small_pill, swallow_click, tip, Lights as _, Press, FOLD_ANIM};

/// About as tall as a row stands before it was ever drawn, for the bar.
const ROW_GUESS: Pixels = px(64.);
/// How far past the sheet's list its rows are made, each way.
const OVER: Pixels = px(300.);
/// How long the way back from a delete stands at the sheet's head. ⌘Z has
/// no end while the sheet is open.
const UNDO_FOR: Duration = Duration::from_secs(8);
/// What a search found, as in every find of the studio's.
const FOUND: u32 = 0xffc7_004e;

/// The sheet: this wide, and this much shorter than the window, so the
/// section's name stands whole over it.
pub const WIDE: f32 = 680.;
const SHORT_BY: f32 = 88.;
const TALLEST: f32 = 860.;
/// A row's margin in the list and its own, the time's column, the length's,
/// and what is left for the words.
const ROW_X: f32 = 12.;
const ROW_PAD: f32 = 10.;
/// Between two rows, so their grounds are two.
const ROW_GAP: f32 = 2.;
const TIME_W: f32 = 52.;
const ASIDE_W: f32 = 98.;
const WORDS_W: f32 = WIDE - 2. - 2. * (ROW_X + ROW_PAD) - TIME_W - ASIDE_W;
/// The words' size and line, and those of what was heard.
const WORDS: (f32, f32) = (13.5, 21.);
const RAW: (f32, f32) = (12.5, 19.);
/// A text longer than this and a line is folded to so many lines: one line
/// more is not worth a press.
const FOLD: usize = 5;
/// The day over its rows: the room above it, more between two days, its
/// line, and the room under it.
const DAY: (f32, f32, f32, f32) = (8., 16., 18., 4.);
/// The foot with a recording to play, and with facts alone.
const FOOT_H: f32 = 78.;
const FACTS_H: f32 = 40.;
/// Play, the room after it, and the wave, which begins where the words do:
/// its bars, a step from one to the next, and its height.
const PLAY: f32 = 36.;
const WAVE_X: f32 = ROW_X + ROW_PAD + TIME_W;
const BAR: (f32, f32) = (2.5, 4.5);
const WAVE_W: f32 = LEVELS as f32 * BAR.1 - (BAR.1 - BAR.0);
const WAVE_H: f32 = 30.;
/// What ← and → go by, in seconds.
const STEP: f64 = 5.;

/// A row on its way: put back, or deleted.
struct Turning {
    said: Rc<Said>,
    at: Instant,
    out: bool,
}

/// The history as it is open.
pub struct History {
    pub serial: u32,
    /// All of it, the newest first, and those the search leaves, a row a
    /// piece of the list.
    all: Vec<Rc<Said>>,
    shown: Vec<Rc<Said>>,
    list: ListState,
    /// The rows never drawn stand in the list at a guess: said again after
    /// its first layout, which forgets it.
    guessed: bool,
    sought: Vec<String>,
    turning: Vec<Turning>,
    /// How tall each row's own part was drawn last, by when it was said.
    tall: Rc<RefCell<HashMap<i64, f32>>>,
    /// There was something in it as it opened: the search's field is there
    /// until the sheet goes, whatever is deleted.
    searched: bool,
    /// What was deleted here, the last at the end, and until when the way
    /// back is offered.
    deleted: Vec<Rc<Said>>,
    offered: Option<Instant>,
    /// Nothing was typed since the last delete: ⌘Z is the delete's.
    undoes: bool,
    /// Where the list stands, for the wheel's router.
    at: Rc<Cell<Bounds<Pixels>>>,
    /// The one the foot is about, and its recording's player.
    chosen: Option<Rc<Said>>,
    player: Player,
    /// What has the wave painted as it is heard, while it plays.
    clock: Option<Task<()>>,
    /// Where on the wave a press holds it, from 0 to 1, and where the wave
    /// was drawn.
    held: Option<f32>,
    wave_at: Rc<Cell<Bounds<Pixels>>>,
    /// The recording could not be played, and when that was found.
    failed: Option<Instant>,
    /// The long ones shown whole, and those whose words as heard are shown.
    whole: HashSet<i64>,
    heard: HashSet<i64>,
    /// Where each line of a text begins, the words' or what was heard, and
    /// what of the latter post-processing changed: worked out once.
    lines: RefCell<HashMap<(i64, bool), Rc<Vec<usize>>>>,
    changed: RefCell<HashMap<i64, Rc<Vec<Range<usize>>>>>,
    /// Delete All pressed, waiting to be confirmed.
    asks: bool,
}

impl History {
    fn sift(&mut self) {
        self.shown = self.all.iter().filter(|s| dictate::has(s, &self.sought)).cloned().collect();
        self.list.reset_with_uniform_height(self.shown.len(), ROW_GUESS);
        self.settle_choice();
    }

    /// The one chosen, as it is among those shown now, else the first.
    fn settle_choice(&mut self) {
        let same = |s: &&Rc<Said>| self.chosen.as_ref().is_some_and(|c| s.at == c.at && s.words == c.words);
        let to = self.shown.iter().find(same).or(self.shown.first()).cloned();
        self.choose(to);
    }

    /// Another one chosen: what played stops.
    fn choose(&mut self, to: Option<Rc<Said>>) {
        let heard = |s: &Option<Rc<Said>>| s.as_ref().map(|s| (s.at, s.sound.clone()));
        if heard(&self.chosen) != heard(&to) {
            self.player.take(to.as_ref().map_or(0., |s| f64::from(s.secs)));
            (self.held, self.failed) = (None, None);
        }
        self.chosen = to;
    }

    fn is_chosen(&self, said: &Rc<Said>) -> bool {
        self.chosen.as_ref().is_some_and(|c| Rc::ptr_eq(c, said))
    }

    /// How far open a row stands, and whether it is on its way.
    fn open(&self, said: &Rc<Said>) -> (f32, bool) {
        match self.turning.iter().find(|r| Rc::ptr_eq(&r.said, said)) {
            Some(r) => {
                let (t, moving) = run(r.at, FOLD_ANIM);
                (if r.out { 1. - t } else { t }, moving)
            }
            None => (1., false),
        }
    }

    /// Where the lines of a text of the row begin.
    fn lines_of(&self, said: &Said, raw: bool, theme: &gpui_component::Theme, window: &Window) -> Rc<Vec<usize>> {
        self.lines
            .borrow_mut()
            .entry((said.at, raw))
            .or_insert_with(|| {
                let (text, (size, _)) = if raw { (said.raw.as_deref().unwrap_or_default(), RAW) } else { (said.words.as_str(), WORDS) };
                Rc::new(lines(text, size, theme, window))
            })
            .clone()
    }

    fn day_begins(&self, ix: usize) -> bool {
        ix == 0 || day_of(&self.shown[ix]) != day_of(&self.shown[ix - 1])
    }

    /// The day at the list's top while its own line is scrolled away, and how
    /// far up the next day has pushed it.
    fn day_over(&self) -> Option<(chrono::NaiveDate, f32)> {
        let top = self.list.logical_scroll_top();
        let said = self.shown.get(top.item_ix)?;
        let (first, between, line, below) = DAY;
        let above = |ix: usize| if ix == 0 { first } else { between };
        if self.day_begins(top.item_ix) && f32::from(top.offset_in_item) <= above(top.item_ix) - first {
            return None;
        }
        let (tall, head) = (first + line + below, self.list.viewport_bounds().top());
        let next = (top.item_ix + 1..self.shown.len()).map_while(|ix| Some((ix, f32::from(self.list.bounds_for_item(ix)?.top() - head)))).take_while(|(_, y)| *y < tall).find(|(ix, _)| self.day_begins(*ix));
        Some((day_of(said)?, next.map_or(0., |(ix, y)| (y + above(ix) - first - tall).min(0.))))
    }
}

/// The last words written: one whose words could not be has none.
fn newest(all: &[Rc<Said>]) -> Option<String> {
    all.iter().map(|s| &s.words).find(|w| !w.is_empty()).cloned()
}

/// Where each line of `text` begins, set at `size` in the words' room.
fn lines(text: &str, size: f32, theme: &gpui_component::Theme, window: &Window) -> Vec<usize> {
    let run = TextRun { len: text.len(), font: font(theme.font_family.clone()), color: black(), background_color: None, underline: None, strikethrough: None };
    let Ok(set) = window.text_system().shape_text(text.to_string().into(), px(size), &[run], Some(px(WORDS_W)), None) else { return vec![0] };
    let (mut all, mut from) = (Vec::new(), 0);
    for line in &set {
        all.push(from);
        all.extend(line.wrap_boundaries().iter().filter_map(|b| Some(from + line.runs().get(b.run_ix)?.glyphs.get(b.glyph_ix)?.index)));
        from += line.len() + 1;
    }
    all
}

/// What shows of a folded text whose lines begin at `lines`: from its
/// beginning, or, where a search found something further down, from the line
/// over that. The last line that shows begins at the second place.
fn folded(text: &str, lines: &[usize], found: Option<usize>) -> (Range<usize>, usize) {
    let on = found.map_or(0, |at| lines.partition_point(|l| *l <= at).saturating_sub(1));
    let from = if on < FOLD { 0 } else { (on - 1).min(lines.len().saturating_sub(FOLD)) };
    (lines[from]..lines.get(from + FOLD).copied().unwrap_or(text.len()), lines[(from + FOLD - 1).min(lines.len() - 1)])
}

/// What of a line stays for "…" to stand after it in the words' room, or
/// before it (`head`), taking the place of its first letters, so the line is
/// no longer than it was. gpui's own cut goes by the width of all the lines
/// together, which a line that broke early leaves short, and the mark was
/// lost past the last one.
fn with_mark(line: &str, head: bool, size: f32, theme: &gpui_component::Theme, window: &Window) -> Range<usize> {
    let run = |len| TextRun { len, font: font(theme.font_family.clone()), color: black(), background_color: None, underline: None, strikethrough: None };
    let set = |s: &str| window.text_system().shape_line(s.to_string().into(), px(size), &[run(s.len())], None);
    let mark = set("…").width;
    if head {
        let under = set(line).index_for_x(mark).unwrap_or(line.len());
        return under + line[under..].chars().next().map_or(0, char::len_utf8)..line.len();
    }
    let line = line.trim_end();
    let (all, room) = (set(line), px(WORDS_W) - mark - px(1.));
    0..if all.width <= room { line.len() } else { line[..all.index_for_x(room).unwrap_or(line.len())].trim_end().len() }
}

/// The parts of `ranges` in `of`, counted from its beginning and `after` it.
fn within(ranges: &[Range<usize>], of: &Range<usize>, after: usize) -> Vec<Range<usize>> {
    ranges.iter().filter(|r| r.end > of.start && r.start < of.end).map(|r| r.start.max(of.start) - of.start + after..r.end.min(of.end) - of.start + after).collect()
}

fn day_of(said: &Said) -> Option<chrono::NaiveDate> {
    chrono::DateTime::from_timestamp(said.at, 0).map(|t| t.with_timezone(&chrono::Local).date_naive())
}

fn time_of(said: &Said) -> String {
    chrono::DateTime::from_timestamp(said.at, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

/// Digits all one width, so a time that runs does not shake.
fn figures<E: Styled>(el: E) -> E {
    el.font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
}

/// A recording's wave as far as it has been heard: bars from the middle, the
/// heard in the accent, the one it is at part way.
fn paint_wave(bars: &[f32], heard: f32, (rest, done): (Hsla, Hsla), at: Bounds<Pixels>, window: &mut Window) {
    for (i, level) in bars.iter().enumerate() {
        let tall = (level * WAVE_H).max(BAR.0);
        let bar = Bounds { origin: point(at.left() + px(i as f32 * BAR.1), at.center().y - px(tall / 2.)), size: size(px(BAR.0), px(tall)) };
        let there = (heard * bars.len() as f32 - i as f32).clamp(0., 1.);
        window.paint_quad(fill(bar, mix(rest, done, there)).corner_radii(px(BAR.0 / 2.)));
    }
}

impl Kotoba {
    /// The search's field, made with the window, which it belongs to.
    pub fn history_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search")));
        cx.subscribe_in(&field, window, |this, field, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::Change => {
                    let sought = dictate::sought(field.read(cx).value().as_ref());
                    if let Some(h) = &mut this.history {
                        h.undoes = false;
                        if h.sought != sought {
                            h.sought = sought;
                            // Folded again, each at what was found in it.
                            h.whole.clear();
                            h.sift();
                        }
                    }
                }
                // What was found has the keys then.
                InputEvent::PressEnter { .. } if this.history.is_some() => window.focus(&this.focus_handle, cx),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        self.history_search = Some(field);
    }

    /// Dictation's history, opened over the settings once it is read. ⌘F
    /// goes to its search.
    pub fn open_history(&mut self, cx: &mut Context<Self>) {
        self.sheet_serial += 1;
        self.keep_asked = None;
        let serial = self.sheet_serial;
        self.read_history(cx, move |this, all, cx| {
            if this.sheet_serial != serial {
                return;
            }
            let searched = !all.is_empty();
            let mut h = History {
                serial,
                all,
                shown: Vec::new(),
                list: ListState::new(0, ListAlignment::Top, OVER),
                guessed: false,
                sought: Vec::new(),
                turning: Vec::new(),
                tall: Rc::default(),
                searched,
                deleted: Vec::new(),
                offered: None,
                undoes: false,
                at: Rc::default(),
                chosen: None,
                player: Player::default(),
                clock: None,
                held: None,
                wave_at: Rc::default(),
                failed: None,
                whole: HashSet::new(),
                heard: HashSet::new(),
                lines: RefCell::default(),
                changed: RefCell::default(),
                asks: false,
            };
            h.sift();
            this.history = Some(h);
            // The keyboard stays where it was: words dictated with the
            // history open are to show in it, and not to be searched for.
            if let (Some(field), Some(handle)) = (this.history_search.clone(), this.window) {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| field.update(cx, |s, cx| s.set_value("", window, cx)));
                });
            }
        });
    }

    fn read_history(&self, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Vec<Rc<Said>>, &mut Context<Self>) + 'static) {
        let keep = self.cfg.app.dictate_keep.clone();
        let read = cx.background_spawn(async move { dictate::history(&keep) });
        cx.spawn(async move |this, cx| {
            let all = read.await;
            let _ = this.update(cx, |this, cx| {
                then(this, all.into_iter().map(Rc::new).collect(), cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The history read again while it is open: one was dictated, or what
    /// it keeps changed. What is in sight stays where it is.
    pub fn refresh_history(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.history.as_ref().map(|h| h.serial) else { return };
        self.read_history(cx, move |this, all, _| {
            let Some(h) = this.history.as_mut().filter(|h| h.serial == serial) else { return };
            let fresh = all.len().checked_sub(h.all.len()).filter(|n| all[*n..].iter().zip(&h.all).all(|(a, b)| a == b));
            h.searched |= !all.is_empty();
            let Some(n) = fresh else {
                h.all = all;
                h.turning.clear();
                return h.sift();
            };
            let new: Vec<_> = all.into_iter().take(n).collect();
            let of: Vec<_> = new.iter().filter(|s| dictate::has(s, &h.sought)).cloned().collect();
            h.list.splice(0..0, of.len());
            h.all.splice(0..0, new);
            h.shown.splice(0..0, of);
            h.settle_choice();
        });
    }

    /// The history put away: it fades where it was.
    pub fn close_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One still being read does not open after this.
        self.sheet_serial += 1;
        if self.end_history(cx) {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// The history gone, with the sheet or the window: what played stops,
    /// and the recordings deleted here can be put back no more.
    pub fn end_history(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(h) = self.history.take() else { return false };
        if matches!(self.pick.as_ref().map(|p| p.what), Some(PickFor::Said(_))) {
            self.close_pick(cx);
        }
        if h.deleted.iter().any(|s| s.sound.is_some()) {
            cx.background_spawn(async { dictate::drop_deleted() }).detach();
        }
        true
    }

    /// One dictation deleted: it closes up where it stood, and goes from
    /// the file. The menu's Copy Last Dictation lets go of it too, and the
    /// one after it is chosen in its place.
    pub fn forget_said(&mut self, said: Rc<Said>, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        if !h.all.iter().any(|s| Rc::ptr_eq(s, &said)) {
            return;
        }
        if h.is_chosen(&said) {
            let going = |s: &Rc<Said>| h.turning.iter().any(|r| r.out && Rc::ptr_eq(&r.said, s));
            let ix = h.shown.iter().position(|s| Rc::ptr_eq(s, &said)).unwrap_or(0);
            let next = h.shown.iter().skip(ix + 1).chain(h.shown[..ix].iter().rev()).find(|s| !going(s)).cloned();
            h.choose(next);
        }
        h.all.retain(|s| !Rc::ptr_eq(s, &said));
        h.turning.retain(|r| !Rc::ptr_eq(&r.said, &said));
        h.turning.push(Turning { said: said.clone(), at: Instant::now(), out: true });
        h.deleted.push(said.clone());
        h.offered = Some(Instant::now());
        h.undoes = true;
        let next = newest(&h.all);
        if self.last.as_ref() == Some(&said.words) {
            self.set_last(next, cx);
        }
        self.settle_history(cx);
        self.wake(UNDO_FOR + Duration::from_millis(20), cx);
        let gone = (*said).clone();
        let done = cx.background_spawn(async move { dictate::forget(&gone) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = done.await {
                let _ = this.update(cx, |this, cx| {
                    this.say_error(tf("Could not save {file}: {e}.", &[("file", &"history.jsonl"), ("e", &e)]), cx);
                    this.refresh_history(cx);
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// The last one deleted put back where it was, and chosen. False when
    /// there is none, or when what is undone is a word typed in the search.
    pub fn undo_forget(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(h) = &mut self.history else { return false };
        let Some(said) = h.deleted.pop() else { return false };
        let place = |all: &[Rc<Said>]| all.iter().position(|s| s.at <= said.at).unwrap_or(all.len());
        h.turning.retain(|r| !Rc::ptr_eq(&r.said, &said));
        h.turning.push(Turning { said: said.clone(), at: Instant::now(), out: false });
        let ix = place(&h.all);
        h.all.insert(ix, said.clone());
        // It may be on its way out still.
        if dictate::has(&said, &h.sought) && !h.shown.iter().any(|s| Rc::ptr_eq(s, &said)) {
            let ix = place(&h.shown);
            h.shown.insert(ix, said.clone());
            h.list.splice(ix..ix, 1);
        }
        if h.shown.iter().any(|s| Rc::ptr_eq(s, &said)) {
            h.choose(Some(said.clone()));
        }
        h.undoes = !h.deleted.is_empty();
        h.offered = h.undoes.then(Instant::now);
        let last = newest(&h.all);
        self.set_last(last, cx);
        self.settle_history(cx);
        self.wake(UNDO_FOR + Duration::from_millis(20), cx);
        let back = (*said).clone();
        let done = cx.background_spawn(async move { dictate::put_back(&back) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = done.await {
                let _ = this.update(cx, |this, cx| this.say_error(tf("Could not save {file}: {e}.", &[("file", &"history.jsonl"), ("e", &e)]), cx));
            }
        })
        .detach();
        cx.notify();
        true
    }

    /// ⌘Z in the sheet, heard before the search's field has it: the
    /// delete's while nothing was typed since.
    pub fn undo_in_history(&mut self, cx: &mut Context<Self>) -> bool {
        self.history.as_ref().is_some_and(|h| h.undoes) && self.undo_forget(cx)
    }

    /// Delete All, asked first in the sheet's head.
    pub fn ask_forget_all(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = &mut self.history {
            h.asks = !h.all.is_empty();
        }
        cx.notify();
    }

    /// The question at the sheet's head let go. False when there is none.
    pub fn unask_forget_all(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.history.as_mut().is_some_and(|h| std::mem::take(&mut h.asks))
    }

    /// All of the history deleted, once that was confirmed: the words and the
    /// recordings, with no way back.
    pub fn forget_all(&mut self, cx: &mut Context<Self>) {
        let Some(h) = self.history.as_mut().filter(|h| h.asks) else { return };
        (h.asks, h.undoes, h.offered) = (false, false, None);
        for all in [&mut h.all, &mut h.shown, &mut h.deleted] {
            all.clear();
        }
        h.turning.clear();
        h.list.reset(0);
        h.choose(None);
        self.set_last(None, cx);
        let done = cx.background_spawn(async { dictate::forget_all() });
        cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = done {
                    this.say_error(tf("The history was not trimmed: {e}.", &[("e", &e)]), cx);
                }
                this.refresh_history(cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// The rows on their way let go of once they have arrived.
    fn settle_history(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                let Some(h) = &mut this.history else { return };
                let (over, still): (Vec<_>, Vec<_>) = std::mem::take(&mut h.turning).into_iter().partition(|r| r.at.elapsed() >= FOLD_ANIM);
                h.turning = still;
                for r in over.into_iter().filter(|r| r.out) {
                    if let Some(ix) = h.shown.iter().position(|s| Rc::ptr_eq(s, &r.said)) {
                        h.shown.remove(ix);
                        h.list.splice(ix..ix + 1, 0);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The window drawn again after a while, when what is offered is over.
    fn wake(&self, after: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The first of what is shown, for a probe.
    pub fn first_said(&self) -> Option<Rc<Said>> {
        self.history.as_ref()?.shown.first().cloned()
    }

    // -- the one chosen, and its voice ---------------------------------------

    pub fn choose_said(&mut self, said: &Rc<Said>, cx: &mut Context<Self>) {
        if let Some(h) = &mut self.history {
            h.choose(Some(said.clone()));
        }
        cx.notify();
    }

    /// The one so many rows from the one chosen, chosen and brought in sight.
    fn choose_beside(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        let Some(last) = h.shown.len().checked_sub(1) else { return };
        let ix = h.shown.iter().position(|s| h.is_chosen(s)).map_or(0, |ix| ix.saturating_add_signed(by).min(last));
        h.choose(Some(h.shown[ix].clone()));
        if by == isize::MAX {
            // How tall those between are is not known yet: from the end.
            h.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(0.) });
        } else {
            h.list.scroll_to_reveal_item(ix);
        }
        // At the list's top it stands clear of the day over it.
        if h.day_over().is_some() {
            let top = h.list.bounds_for_item(ix).map_or(0., |b| f32::from(b.top() - h.list.viewport_bounds().top()));
            h.list.scroll_by(px((top - (DAY.0 + DAY.2 + DAY.3)).min(0.)));
        }
        cx.notify();
    }

    /// The chosen one's recording played, or paused where it is.
    pub fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        let dictating = self.dictating();
        let Some(h) = &mut self.history else { return };
        let Some(file) = h.chosen.as_ref().and_then(|s| s.recording()) else { return };
        cx.notify();
        if h.player.on() {
            return h.player.pause();
        }
        // The microphone would hear it.
        if dictating {
            return;
        }
        h.failed = None;
        let serial = h.serial;
        let told = h.player.play(&file);
        self.paint_as_heard(cx);
        let Some(mut told) = told else { return };
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some((turn, what)) = told.next().await {
                let _ = this.update(cx, |this, cx| {
                    let Some(h) = this.history.as_mut().filter(|h| h.serial == serial) else { return };
                    if h.player.told(turn) && what != crate::player::Told::Ended {
                        eprintln!("kotoba: the recording: {what:?}");
                        h.failed = Some(Instant::now());
                        this.wake(settings_panel::NOTE_FOR + Duration::from_millis(20), cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The wave and the times at the foot painted again by themselves while
    /// the recording plays, nothing else drawn for them, as often as there is
    /// something new to see (`paint_every`).
    fn paint_as_heard(&mut self, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        let every = paint_every(h.player.whole());
        // Beside another app in use it is seen from the corner of an eye.
        let of = move |active: bool| if active { every } else { every.max(Duration::from_millis(50)) };
        let mut wait = of(self.window_active);
        h.clock = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(wait).await;
            let on = this.update(cx, |this, cx| {
                wait = of(this.window_active);
                let on = this.history.as_ref().is_some_and(|h| h.player.on());
                if let Some(window) = this.window.filter(|_| on) {
                    let me = cx.weak_entity();
                    let _ = cx.update_window(window.into(), |_, window, _| {
                        window.request_live_step(move |moved, _, cx| {
                            if !moved {
                                let _ = me.update(cx, |_, cx| cx.notify());
                            }
                        });
                    });
                }
                on
            });
            if !on.unwrap_or(false) {
                return;
            }
        }));
    }

    /// Some seconds on, or back.
    pub fn step_voice(&mut self, by: f64, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        if let Some(file) = h.chosen.as_ref().and_then(|s| s.recording()) {
            h.player.seek(h.player.at() + by, &file);
        }
        cx.notify();
    }

    /// What plays paused where it is: a dictation begins.
    pub fn hush(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = &mut self.history {
            h.player.pause();
            cx.notify();
        }
    }

    /// The wave held where the pointer is, and let go there.
    fn hold_wave(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(h) = &mut self.history {
            let at = h.wave_at.get();
            h.held = Some(((x - at.left()) / at.size.width.max(px(1.))).clamp(0., 1.));
        }
        cx.notify();
    }

    fn drop_wave(&mut self, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        if let (Some(held), Some(said)) = (h.held.take(), h.chosen.clone()) {
            if let Some(file) = said.recording() {
                h.player.seek(f64::from(held) * f64::from(said.secs), &file);
            }
        }
        cx.notify();
    }

    /// A key while the history is open and no field has the keyboard: Space
    /// plays and pauses, ← and → go along the recording, ↑ and ↓ along the
    /// rows, ⌫ deletes the one chosen, which ⌘Z puts back. False for one that
    /// is not the history's.
    pub fn history_struck(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(h) = &self.history else { return false };
        if key.modifiers.modified() {
            return false;
        }
        match key.key.as_str() {
            "space" => self.play_or_pause(cx),
            "left" => self.step_voice(-STEP, cx),
            "right" => self.step_voice(STEP, cx),
            "up" => self.choose_beside(-1, cx),
            "down" => self.choose_beside(1, cx),
            "home" => self.choose_beside(isize::MIN, cx),
            "end" => self.choose_beside(isize::MAX, cx),
            "backspace" | "delete" => {
                if let Some(said) = h.chosen.clone() {
                    self.forget_said(said, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// ⌘C with no field in use: the words of the one chosen.
    pub fn copy_chosen(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(said) = self.history.as_ref().and_then(|h| h.chosen.clone()).filter(|s| !s.words.is_empty()) else { return false };
        self.copy_text(format!("said-{}-words", said.at).into(), said.words.clone(), cx);
        true
    }

    fn said_at(&self, at: i64) -> Option<Rc<Said>> {
        self.history.as_ref()?.shown.iter().find(|s| s.at == at).cloned()
    }

    /// What can be done with one dictation: its words copied, its recording
    /// shown or saved elsewhere, and all of it deleted.
    pub fn said_rows(&self, at: i64) -> Vec<PickRow> {
        let Some(said) = self.said_at(at) else { return Vec::new() };
        let row = |key: &str, icon: &'static str, name: &str, rule: bool| PickRow { key: key.into(), name: name.into(), rule, icon, flag: "" };
        let mut rows = Vec::new();
        if !said.words.is_empty() {
            rows.push(row("copy", "icons/copy.svg", if said.raw.is_some() { t("Copy post-processed") } else { t("Copy") }, false));
        }
        if said.raw.is_some() {
            rows.push(row("copy-heard", "icons/copy.svg", t("Copy as heard"), false));
        }
        if said.sound.is_some() {
            rows.push(row("reveal", "icons/folder-open.svg", t("Show Recording in Finder"), true));
            rows.push(row("save", "icons/file-export.svg", t("Save Recording…"), false));
        }
        rows.push(row("delete", "icons/trash.svg", t("Delete"), true));
        rows
    }

    pub fn said_action(&mut self, at: i64, what: &str, cx: &mut Context<Self>) {
        let Some(said) = self.said_at(at) else { return };
        match what {
            "copy" => self.copy_text(format!("said-{at}-words").into(), said.words.clone(), cx),
            "copy-heard" => self.copy_text(format!("said-{at}-raw").into(), said.raw.clone().unwrap_or_default(), cx),
            "delete" => self.forget_said(said, cx),
            "reveal" => {
                if let Some(file) = said.recording() {
                    crate::sys::reveal(&file);
                }
            }
            "save" => {
                let Some(file) = said.recording() else { return };
                let day = chrono::DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H.%M").to_string()).unwrap_or_default();
                let chosen = crate::browser::recording(format!("{} {day}.m4a", t("Dictation")), cx);
                cx.spawn(async move |this, cx| {
                    let Some(to) = chosen.await else { return };
                    let name = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let done = cx.background_spawn(async move { std::fs::copy(file, to) }).await;
                    if let Err(e) = done {
                        let _ = this.update(cx, |this, cx| this.say_error(tf("Could not save {file}: {e}.", &[("file", &name), ("e", &e)]), cx));
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    // -- drawing --------------------------------------------------------------

    pub fn render_history(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let (serial, list, at, n, seeking, day) = {
            let h = self.history.as_mut()?;
            if !h.guessed && h.list.viewport_bounds().size.width > px(0.) {
                h.guessed = true;
                h.list.reset_with_uniform_height(h.shown.len(), ROW_GUESS);
            }
            let going = h.turning.iter().filter(|r| r.out).count();
            (h.serial, h.list.clone(), h.at.clone(), h.shown.len().saturating_sub(going), !h.sought.is_empty(), h.day_over())
        };
        let keep = dictate::keep(&self.cfg.app.dictate_keep);

        // The wheel is the list's own, and nothing under it hears it. A menu
        // over the list has it instead.
        if self.pick.is_none() {
            let list = list.clone();
            self.scrollers.name_own(at.clone(), Rc::new(move |e: &ScrollEvent, _: &mut Window, _: &mut App| list.scroll_by(-e.delta.pixel_delta(px(20.)).y)) as crate::scroll::Wheel);
        }

        let body = if n == 0 && self.history.as_ref().is_some_and(|h| h.turning.is_empty()) {
            let words = if seeking {
                t("Nothing found.")
            } else if keep.2 == Some(0) {
                t("Dictations are not saved.")
            } else {
                t("Nothing dictated yet.")
            };
            empty_sheet(if seeking { "icons/search.svg" } else { "icons/history.svg" }, words, &theme)
        } else {
            let over = day.map(|(day, up)| {
                // The day whose rows these are stays over them.
                let tall = DAY.0 + DAY.2 + DAY.3;
                div().absolute().top_0().left_0().right_0().h(px(tall)).overflow_hidden().child(div().absolute().top(px(up)).left_0().right_0().h(px(tall)).px(px(ROW_X)).bg(theme.popover).child(day_line(day, DAY.0, &theme)))
            });
            div()
                .id(("history-rows", serial as usize))
                .relative()
                .flex_1()
                .min_h_0()
                .child(gpui::list(list.clone(), cx.processor(|this, ix, window, cx| this.said_row(ix, window, cx))).size_full())
                .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0())
                .children(over)
                .vertical_scrollbar(&list)
                .into_any_element()
        };
        let head = self.history_head(n, seeking, window, cx);
        let foot = self.voice_foot(cx);
        let body = v_flex().flex_1().min_h_0().child(body).children(foot).into_any_element();
        let tall = (f32::from(window.viewport_size().height) - SHORT_BY).min(TALLEST);
        Some(self.over_settings("history", serial, head, (WIDE, tall), body, Rc::new(|this, window, cx| this.close_history(window, cx)), cx))
    }

    /// The sheet's head: its name, how many it holds and for how long, the
    /// folder they are in, the search and Delete All. The way back from a
    /// delete takes the count's place for a while, and Delete All asks where
    /// all of it stood.
    fn history_head(&mut self, n: usize, seeking: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(h) = &self.history else { return div().into_any_element() };
        let (serial, searched, all_n, asks) = (h.serial, h.searched, h.all.len(), h.asks);
        let offered = h.offered.is_some_and(|at| at.elapsed() < UNDO_FOR);
        let failed = h.failed.is_some_and(|at| at.elapsed() < settings_panel::NOTE_FOR);
        // For how long; with none kept the middle of the sheet says it.
        let kept = match dictate::keep(&self.cfg.app.dictate_keep).0 {
            "day" => t("kept 1 day on this Mac"),
            "week" => t("kept 1 week on this Mac"),
            "month" => t("kept 1 month on this Mac"),
            "year" => t("kept 1 year on this Mac"),
            _ => t("kept on this Mac"),
        };
        let many = if seeking { tf("{n} found", &[("n", &n)]) } else { count(all_n, "{n} dictation", "{n} dictations") };

        // The folder the history is kept in, opened in Finder.
        let folder = div()
            .id(("history-folder", serial as usize))
            .relative()
            .size(px(20.))
            .flex_shrink_0()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(mix(theme.muted_foreground, theme.foreground, lit("history-folder")))
            .lights("history-folder", theme.muted)
            .managed_tooltip(|window, cx| tip(t("Open in Finder"), window, cx))
            .on_click(|_, window, cx| {
                swallow_click(window, cx);
                if let Some(dir) = dictate::history_file().parent() {
                    let _ = std::fs::create_dir_all(dir);
                    crate::sys::open_path(dir);
                }
            })
            .child(Icon::default().path("icons/external-link.svg").with_size(px(12.)));
        let line = || h_flex().h(px(20.)).min_w_0().gap(px(4.)).items_center().text_size(px(12.));
        let said = |words: String| div().min_w_0().truncate().child(words);
        let counted = line().text_color(theme.muted_foreground).child(said(format!("{many} · {kept}"))).child(folder);
        // What a press left to say, in the same room: the way back from a
        // delete, or that a recording could not be played.
        let noted = if failed {
            line().text_color(theme.danger).child(said(t("The recording could not be played.").to_string()))
        } else {
            line().text_color(theme.muted_foreground).child(said(if seeking { many.clone() } else { t("Deleted").to_string() })).child(small_pill("history-undo", "icons/undo-2.svg", t("Undo"), Press::Quiet, false, &theme).h(px(20.)).ml(px(4.)).text_size(px(11.5)).managed_tooltip(|window, cx| tip("⌘Z", window, cx)).when(offered, |d| {
                d.on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.undo_forget(cx);
                }))
            }))
        };
        let note = self.motion.there("history-note", offered || failed, cx);
        let under = if note.0 > 0. || note.1 { same_room(counted.into_any_element(), noted.into_any_element(), note) } else { div().child(counted) };

        let (asked, asking) = self.motion.there("history-ask", asks, cx);
        let words = v_flex().flex_1().min_w_0().gap(px(1.)).child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(t("Dictation History"))).when(searched, |d| {
            d.child(if asked >= 0.5 { line().opacity(2. * asked - 1.).child(said(count(all_n, "Delete {n} dictation?", "Delete all {n} dictations?"))) } else { under.opacity(1. - 2. * asked) })
        });
        let tools = if !searched {
            h_flex()
        } else if asked >= 0.5 {
            h_flex()
                .opacity(2. * asked - 1.)
                .child(small_pill("history-keep", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).h(px(28.)).px(px(12.)).when(asks, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.unask_forget_all(cx);
                    }))
                }))
                .child(small_pill("history-delete-all", "icons/trash.svg", t("Delete"), Press::Danger, false, &theme).h(px(28.)).px(px(12.)).when(asks, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.forget_all(cx);
                    }))
                }))
        } else {
            let none = all_n == 0;
            let field = self.history_search.clone().map(|field| div().w(px(200.)).child(soft_field("history", &field, "icons/search.svg", &theme, window, cx)));
            let all = div()
                .id("history-all")
                .relative()
                .size(px(28.))
                .flex_shrink_0()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.muted_foreground)
                .child(Icon::default().path(if none { "icons/trash.svg".into() } else { lively("history-all", "icons/trash.svg") }).with_size(px(15.)))
                .map(|d| if none { d.opacity(0.4) } else { d.cursor_pointer().lights("history-all", theme.muted) })
                .managed_tooltip(|window, cx| tip(t("Delete All"), window, cx))
                .when(!none && !asks, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.ask_forget_all(cx);
                    }))
                });
            h_flex().opacity(1. - 2. * asked).children(field).child(all)
        };
        let shut = self.sheet_shut("history", Rc::new(|this, window, cx| this.close_history(window, cx)), cx);
        h_flex()
            .flex_shrink_0()
            .h(px(66.))
            .pl(px(ROW_X + ROW_PAD))
            .pr(px(14.))
            .gap(px(8.))
            .items_center()
            .border_b_1()
            .border_color(hairline(&theme))
            .child(words)
            .child(tools.flex_shrink_0().gap(px(8.)).items_center())
            .child(shut)
            .when(asking, |d| d.child(next_frame()))
            .into_any_element()
    }

    /// The sheet's foot: the voice of the one chosen, from Play to its
    /// length, and its facts, the day, the time and the model that wrote it.
    /// One with no recording has the facts alone, and where none has any, the
    /// foot is no taller than they are.
    fn voice_foot(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let h = self.history.as_ref().filter(|h| h.searched)?;
        let voiced = self.motion.there(&format!("history-voiced-{}", h.serial), h.all.iter().any(|s| s.sound.is_some()), cx);
        // It goes with the last of them.
        let any = self.motion.there(&format!("history-any-{}", h.serial), !h.all.is_empty(), cx);
        let tall = (FACTS_H + (FOOT_H - FACTS_H) * voiced.0) * any.0;
        let foot = div().relative().flex_shrink_0().overflow_hidden().h(px(tall)).when(any.0 > 0., |d| d.border_t_1()).border_color(hairline(&theme)).when(voiced.1 || any.1, |d| d.child(next_frame()));
        let Some(said) = h.chosen.clone() else { return Some(foot.into_any_element()) };
        let quiet = theme.muted_foreground;
        let mut facts = vec![day_of(&said).map(said_day).unwrap_or_default(), time_of(&said)];
        if said.sound.is_none() {
            facts.push(clock(f64::from(said.secs.round())));
        }
        facts.extend(dictate::name_of(&said.model).map(str::to_string));
        let facts = div().min_w_0().truncate().text_size(px(11.5)).line_height(px(16.)).text_color(quiet).child(facts.join(" · "));
        let Some(sound) = said.sound.clone() else {
            return Some(foot.child(page_in(format!("facts-{}", said.at), h_flex().size_full().px(px(ROW_X + ROW_PAD)).items_center().justify_center().child(facts))).into_any_element());
        };

        let (on, held, whole, wave_at) = (h.player.on(), h.held, f64::from(said.secs), h.wave_at.clone());
        let light = "voice-play";
        let play = div()
            .id(light)
            .absolute()
            .left(px(ROW_X + ROW_PAD))
            .top(px((FOOT_H - 1. - PLAY) / 2.))
            .size(px(PLAY))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(mix(theme.primary, theme.primary.opacity(0.85), lit(light)))
            .text_color(theme.primary_foreground)
            .child(hover_layer(light))
            .managed_tooltip(|window, cx| tip(t("Space"), window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.play_or_pause(cx);
            }))
            .child(Icon::default().path(if on { "icons/pause.svg" } else { "icons/play.svg" }).with_size(px(16.)));

        // The wave and the times are painted by themselves while it plays
        // (`paint_as_heard`).
        let bars: Rc<Vec<f32>> = Rc::new(sound.bars(LEVELS));
        let read = h.player.reading();
        let inks = (mix(theme.foreground.opacity(0.2), theme.foreground.opacity(0.34), lit("voice-wave")), theme.primary);
        let voice = gpui::live(move |_, _| {
            let at = held.map_or_else(&read, |f| f64::from(f) * whole);
            let bars = bars.clone();
            let heard = if whole > 0. { (at / whole) as f32 } else { 0. };
            let time = |words: String| figures(div().text_size(px(11.5)).line_height(px(16.)).text_color(quiet).child(words));
            v_flex()
                .w(px(WAVE_W))
                .gap(px(6.))
                .child(canvas(|_, _, _| (), move |at, _, window, _| paint_wave(&bars, heard, inks, at, window)).w(px(WAVE_W)).h(px(WAVE_H)))
                .child(h_flex().w_full().justify_between().child(time(clock(at))).child(time(clock(whole.round()))))
        });
        // The press on it, and where it is carried, past its ends too.
        let me = cx.entity().downgrade();
        let carried = canvas(
            move |b, _, _| wave_at.set(b),
            move |_, _, window, _| {
                if held.is_none() {
                    return;
                }
                let to = me.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = to.update(cx, |this, cx| this.hold_wave(e.position.x, cx));
                    }
                });
                let to = me.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = to.update(cx, |this, cx| this.drop_wave(cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let press = div()
            .id("voice-wave")
            .absolute()
            .top_0()
            .left_0()
            .w(px(WAVE_W))
            .h(px(WAVE_H))
            .cursor_pointer()
            .child(hover_layer("voice-wave"))
            .child(carried)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.hold_wave(e.position.x, cx);
                }),
            );
        let block = div().relative().child(voice).child(press).child(h_flex().absolute().left(px(64.)).right(px(64.)).bottom_0().justify_center().child(facts));
        let block = div().absolute().left(px(WAVE_X)).top(px((FOOT_H - 1. - WAVE_H - 22.) / 2.)).child(page_in(format!("voice-{}", said.at), block));
        Some(foot.child(div().size_full().when(voiced.0 < 1., |d| d.opacity(voiced.0)).child(play).child(block)).into_any_element())
    }

    /// One dictation: when, its words, and how long it was; over the first of
    /// a day, the day.
    fn said_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(h) = &self.history else { return div().into_any_element() };
        let Some(said) = h.shown.get(ix).cloned() else { return div().into_any_element() };
        let last = ix + 1 == h.shown.len();
        let day = day_of(&said);
        let new_day = h.day_begins(ix);
        let (open, moving) = h.open(&said);
        let tall = h.tall.clone();
        // A day's name stays while another of the day is under it, and goes
        // with the last one.
        let day_open = if h.shown.get(ix + 1).is_some_and(|s| day_of(s) == day) { 1. } else { open };
        let head = day.filter(|_| new_day).map(|day| {
            let above = if ix == 0 { DAY.0 } else { DAY.1 };
            div().h(px((above + DAY.2 + DAY.3) * day_open)).overflow_hidden().opacity(day_open).child(day_line(day, above, &theme))
        });

        let key = format!("said-{}", said.at);
        let at = said.at;
        let on = h.is_chosen(&said);
        let playing = on && h.player.on();
        let menu = self.pick.as_ref().is_some_and(|p| p.what == PickFor::Said(at));
        let over = lit(&key).max(if menu { 1. } else { 0. });
        let quiet = theme.muted_foreground;
        let small = || figures(div().text_size(px(12.)).line_height(px(WORDS.1)).text_color(quiet));

        // The time, and in its place Play, under the pointer and while the
        // recording plays.
        let (plays, turning) = self.motion.there(&format!("{key}-plays"), playing, cx);
        let shown = if said.sound.is_some() { over.max(plays) } else { 0. };
        let play_id: SharedString = format!("{key}-play").into();
        let time = div().relative().flex_shrink_0().w(px(TIME_W)).h(px(WORDS.1)).child(small().opacity(1. - shown).child(time_of(&said))).when(turning, |d| d.child(next_frame())).when(said.sound.is_some(), |d| {
            d.child(
                div()
                    .id(play_id.clone())
                    .absolute()
                    .left(px(-ROW_PAD))
                    .top(px(-8.))
                    .w(px(TIME_W + ROW_PAD - 8.))
                    .h(px(WORDS.1 + 16.))
                    .pl(px(ROW_PAD + 7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .opacity(shown)
                    .inks(play_id, if playing { theme.primary } else { quiet }, if playing { theme.primary } else { theme.foreground })
                    .on_click(cx.listener({
                        let said = said.clone();
                        move |this, _, window, cx| {
                            swallow_click(window, cx);
                            window.focus(&this.focus_handle, cx);
                            this.choose_said(&said, cx);
                            this.play_or_pause(cx);
                        }
                    }))
                    .child(Icon::default().path(if playing { "icons/pause.svg" } else { "icons/play.svg" }).with_size(px(15.))),
            )
        });

        // The length, and in its place what can be done with the row. The one
        // pressed keeps its tick a moment after the pointer has gone.
        let button = |id: String, icon: &'static str, words: Option<&'static str>, held: bool, (rest, to): (Hsla, Hsla)| {
            let id: SharedString = id.into();
            div()
                .id(id.clone())
                .relative()
                .size(px(28.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(if held { 1. } else { over })
                .inks(id, rest, to)
                .when_some(words, |d, words| d.managed_tooltip(move |window, cx| tip(words, window, cx)))
                .child(Icon::default().path(icon).with_size(px(14.)))
        };
        let is_copied = |id: &str| self.copied.as_ref().is_some_and(|k| **k == *id);
        let copy = |id: String, text: String, words: &'static str, cx: &mut Context<Self>| {
            let copied = is_copied(&id);
            let of: SharedString = id.clone().into();
            button(id, if copied { "icons/check.svg" } else { "icons/copy.svg" }, Some(if copied { t("Copied") } else { words }), copied, if copied { (theme.primary, theme.primary) } else { (quiet, theme.foreground) }).on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.copy_text(of.clone(), text.clone(), cx);
            }))
        };
        let words_id = format!("{key}-words");
        let there = if is_copied(&words_id) { 1. } else { over };
        let bin = button(format!("{key}-delete"), "icons/trash.svg", Some(t("Delete")), false, (quiet, theme.danger)).on_click(cx.listener({
            let said = said.clone();
            move |this, _, window, cx| {
                swallow_click(window, cx);
                this.forget_said(said.clone(), cx);
            }
        }));
        let more = button(format!("{key}-more"), "icons/ellipsis.svg", None, false, (if menu { theme.foreground } else { quiet }, theme.foreground))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.pick_toggle(PickFor::Said(at), cx);
            }))
            .child(self.pick_mark(PickFor::Said(at)));
        let aside = div().relative().flex_shrink_0().w(px(ASIDE_W)).h(px(WORDS.1)).child(small().text_right().opacity(1. - there).child(clock(f64::from(said.secs.round())))).child(
            h_flex().absolute().right(px(-7.)).top(px((WORDS.1 - 28.) / 2.)).when(!said.words.is_empty(), |d| d.child(copy(words_id, said.words.clone(), if said.raw.is_some() { t("Copy post-processed") } else { t("Copy") }, cx))).child(bin).child(more),
        );

        // The words, and under them, when asked for, as they were heard: open
        // by itself where the search found something in those alone.
        let Some(h) = &self.history else { return div().into_any_element() };
        let sought = h.sought.clone();
        let lines = h.lines_of(&said, false, &theme, window);
        let raw_lines = said.raw.as_ref().map(|_| h.lines_of(&said, true, &theme, window));
        let long = |lines: &[usize]| lines.len() > FOLD + 1;
        let folds = long(&lines) || raw_lines.as_ref().is_some_and(|l| long(l));
        let only_heard = said.raw.is_some() && !sought.is_empty() && !dictate::has_words(&said.words, &sought);
        let whole = self.motion.there(&format!("{key}-whole"), h.whole.contains(&at), cx);
        let heard = self.motion.there(&format!("{key}-heard"), h.heard.contains(&at) || only_heard, cx);
        let changed = said.raw.as_ref().filter(|_| heard.0 > 0. || heard.1).map(|raw| h.changed.borrow_mut().entry(at).or_insert_with(|| Rc::new(dictate::changed(raw, &said.words))).clone());
        let text = |text: &str, lines: &[usize], (size, line): (f32, f32), ink: Hsla, marks: &[Range<usize>]| {
            let found = dictate::places(text, &sought);
            let cut = long(lines) && whole.0 <= 0. && !whole.1;
            let (part, last) = if cut { folded(text, lines, found.first().map(|r| r.start)) } else { (0..text.len(), 0) };
            let (lead, more) = (if part.start > 0 { "…" } else { "" }, if part.end < text.len() { "…" } else { "" });
            let end = if more.is_empty() { part.end } else { last + with_mark(&text[last..part.end], false, size, &theme, window).end };
            let part = if lead.is_empty() { part.start } else { part.start + with_mark(&text[part.start..part.end], true, size, &theme, window).start }..end;
            let looks = |ranges: &[Range<usize>], look: HighlightStyle| within(ranges, &part, lead.len()).into_iter().map(move |r| (r, look)).collect::<Vec<_>>();
            let looks: Vec<_> = combine_highlights(looks(marks, HighlightStyle { color: Some(theme.foreground), ..Default::default() }), looks(&found, HighlightStyle { background_color: Some(rgba(FOUND).into()), ..Default::default() })).collect();
            let words = StyledText::new(format!("{lead}{}{more}", &text[part.clone()])).with_highlights(looks);
            let el = div().w(px(WORDS_W)).flex_shrink_0().whitespace_normal().text_size(px(size)).line_height(px(line)).text_color(ink).child(words);
            // Folding, it is uncovered from its head.
            let tall = lines_shown(lines.len(), whole.0) * line;
            let el = if cut { el.max_h(px(tall)).overflow_hidden() } else { el };
            (if whole.1 && long(lines) { div().h(px(tall)).overflow_hidden().child(el) } else { div().child(el) }, tall)
        };
        let raw = said.raw.as_ref().zip(raw_lines).filter(|_| heard.0 > 0. || heard.1).map(|(raw, lines)| {
            let (el, tall) = text(raw, &lines, RAW, quiet, changed.as_ref().map_or(&[], |c| c.as_slice()));
            let id = format!("{key}-raw");
            let el = h_flex().pt(px(4.)).items_start().child(el).child(div().relative().w(px(ASIDE_W)).h(px(RAW.1)).child(div().absolute().right(px(49.)).top(px((RAW.1 - 28.) / 2.)).child(copy(id, raw.clone(), t("Copy as heard"), cx))));
            // It opens under the words, over a moment.
            div().when(heard.1, |d| d.h(px((tall + 4.) * heard.0)).overflow_hidden().opacity(heard.0).child(next_frame())).child(el)
        });
        // A long one the model could not write down has its recording alone.
        let words = if said.words.is_empty() { div().text_size(px(WORDS.0)).line_height(px(WORDS.1)).text_color(quiet).child(t("No words were written.")) } else { text(&said.words, &lines, WORDS, theme.foreground, &[]).0 };
        let fold = |id: &'static str, label: AnyElement, (there, _): (f32, bool), does: fn(&mut History) -> &mut HashSet<i64>, cx: &mut Context<Self>| {
            let light: SharedString = format!("{key}-{id}").into();
            h_flex()
                .id(light.clone())
                .relative()
                .h(px(24.))
                .pr(px(10.))
                .gap(px(4.))
                .items_center()
                .cursor_pointer()
                .text_size(px(11.5))
                .inks(light, quiet, theme.foreground)
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    if let Some(h) = &mut this.history {
                        let all = does(h);
                        if !all.remove(&at) {
                            all.insert(at);
                        } else if h.list.logical_scroll_top().item_ix == ix {
                            // Folded from within, its head comes back in sight.
                            h.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(0.) });
                        }
                    }
                    cx.notify();
                }))
                .child(Icon::default().path("icons/chevron-down.svg").with_size(px(12.)).rotate(radians(std::f32::consts::PI * there)))
                .child(label)
        };
        let word = |words: &'static str| div().child(words).into_any_element();
        let folds = (folds || said.raw.is_some()).then(|| {
            h_flex()
                .pt(px(2.))
                .mb(px(-4.))
                .when(said.raw.is_some(), |d| d.child(fold("heard", word(t("As heard")), heard, |h| &mut h.heard, cx)))
                .when(folds, |d| d.child(fold("whole", same_room(word(t("Show all")), word(t("Show less")), whole).into_any_element(), whole, |h| &mut h.whole, cx)))
        });

        let dark = theme.mode.is_dark();
        let (wash, plate) = if dark { (theme.foreground.opacity(0.045), theme.foreground.opacity(0.08)) } else { (theme.foreground.opacity(0.035), theme.foreground.opacity(0.065)) };
        let row = h_flex()
            .id(SharedString::from(format!("{key}-row")))
            .relative()
            .items_start()
            .px(px(ROW_PAD))
            .py(px(8.))
            .rounded(px(10.))
            .lights_or(key, on, wash, plate)
            .on_click(cx.listener({
                let said = said.clone();
                move |this, e: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    window.focus(&this.focus_handle, cx);
                    this.choose_said(&said, cx);
                    if e.click_count() == 2 {
                        this.play_or_pause(cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let said = said.clone();
                    move |this, e: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.choose_said(&said, cx);
                        this.pick_open(PickFor::Said(at), hung_by(e.position), cx);
                    }
                }),
            )
            .child(time)
            .child(v_flex().w(px(WORDS_W)).flex_shrink_0().child(words).children(raw.map(|raw| div().w(px(WORDS_W + ASIDE_W)).child(raw))).children(folds))
            .child(aside)
            .child(canvas(
                {
                    let tall = tall.clone();
                    move |b, _, _| {
                        tall.borrow_mut().insert(at, f32::from(b.size.height));
                    }
                },
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0());
        // On its way it is as tall as it has come, cut at its foot; the
        // height it had is known, since it was drawn to be deleted.
        let room = tall.borrow().get(&at).copied().unwrap_or(f32::from(ROW_GUESS));
        let row = div().mb(px(ROW_GAP * open)).when(moving || open < 1., |d| d.h(px(room * open)).overflow_hidden().opacity(open).child(next_frame())).child(row);
        div().w_full().px(px(ROW_X)).when(last, |d| d.pb(px(12.))).children(head).child(row).into_any_element()
    }
}

/// How long the wave at the foot stands between two paintings while so many
/// seconds of recording play: a bar takes the accent in a dozen shades, and a
/// frame between two of them is one nobody sees. No more than thirty a second,
/// and no fewer than ten, for the seconds beside it to change on time.
fn paint_every(whole: f64) -> Duration {
    Duration::from_secs_f64((whole / (LEVELS as f64 * 12.)).clamp(1. / 30., 0.1))
}

/// How many lines of a text show, `whole` of the way from folded to all.
fn lines_shown(n: usize, whole: f32) -> f32 {
    if n > FOLD + 1 { FOLD as f32 + (n - FOLD) as f32 * whole } else { n as f32 }
}

/// The line between the sheet's parts. The dark palette's border is a shade
/// off the sheet and cannot be seen on it: a line of the ink.
fn hairline(theme: &gpui_component::Theme) -> Hsla {
    if theme.mode.is_dark() { theme.foreground.opacity(0.1) } else { theme.border }
}

/// A day's name, in line with the words under it.
fn day_line(day: chrono::NaiveDate, above: f32, theme: &gpui_component::Theme) -> Div {
    div().pl(px(ROW_PAD + TIME_W)).pt(px(above)).pb(px(DAY.3)).text_size(px(11.5)).line_height(px(DAY.2)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(said_day(day))
}

#[cfg(test)]
mod tests {
    use super::{folded, lines_shown, within, BAR, FOLD, LEVELS, WAVE_W, WAVE_X, WIDE};

    /// A folded text shows from its beginning, and under a search from the
    /// line over what was found further down.
    #[test]
    fn a_fold_shows_what_was_found() {
        let text = "0123456789".repeat(12);
        let lines: Vec<usize> = (0..12).map(|n| n * 10).collect();
        assert_eq!(folded(&text, &lines, None), (0..50, 40));
        assert_eq!(folded(&text, &lines, Some(49)), (0..50, 40), "it shows as it is");
        assert_eq!(folded(&text, &lines, Some(50)), (40..90, 80));
        assert_eq!(folded(&text, &lines, Some(119)), (70..120, 110), "at the very end, as many lines");
        assert_eq!(folded("", &[0], None), (0..0, 0));
    }

    #[test]
    fn a_mark_is_cut_to_what_shows() {
        assert_eq!(within(&[2..4, 8..12, 30..31], &(10..20), 3), [3..5]);
        assert_eq!(within(&[0..100], &(10..20), 0), [0..10]);
        assert!(within(&[0..10, 20..22], &(10..20), 0).is_empty());
    }

    #[test]
    fn a_line_more_is_not_folded() {
        assert_eq!((lines_shown(FOLD + 1, 0.), lines_shown(30, 0.), lines_shown(30, 1.)), (FOLD as f32 + 1., FOLD as f32, 30.));
    }

    /// A long recording's wave is painted no oftener than it changes.
    #[test]
    fn a_long_wave_is_painted_seldom() {
        let ms = |whole| super::paint_every(whole).as_millis();
        assert_eq!((ms(0.), ms(4.), ms(108.), ms(600.), ms(7200.)), (33, 33, 69, 100, 100));
    }

    /// The wave begins with the words and ends in line with the lengths.
    #[test]
    fn the_wave_is_as_wide_as_the_rows() {
        let right = WIDE - 2. - (super::ROW_X + super::ROW_PAD);
        assert!((WAVE_X + WAVE_W - right).abs() < BAR.1, "{} and {right} with {LEVELS} bars", WAVE_X + WAVE_W);
    }
}
