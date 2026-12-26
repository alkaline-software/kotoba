//! Dictation's history: a sheet over the settings, the newest first under
//! the day each was said, with a search over it. Each row has a Copy for
//! each text it holds and a Delete, which show on the pointer; what was
//! deleted can be put back, by Undo at the sheet's head or ⌘Z.
//!
//! It grows for as long as Kotoba is used, so only the rows in sight are
//! made (gpui's `list`, which learns a row's height as it is drawn), the
//! file is read off the main thread, and a row deleted or put back opens
//! or closes its own room, those under it moving with it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};
use kotoba_core::dictate::{self, Said};

use crate::i18n::{count, t, tf};
use crate::kotoba::Kotoba;
use crate::settings::{empty_sheet, sheet_field, SHEET_FOOT};
use crate::widgets::{hover_layer, lit, mix, next_frame, run, said_day, small_pill, swallow_click, tip, Lights as _, Press, FOLD_ANIM};

/// About as tall as a row stands before it was ever drawn, for the bar.
const ROW_GUESS: Pixels = px(76.);
/// How far past the sheet's list its rows are made, each way.
const OVER: Pixels = px(300.);
/// How long the way back from a delete stands at the sheet's head. ⌘Z has
/// no end while the sheet is open.
const UNDO_FOR: Duration = Duration::from_secs(8);
/// What a search found, as in every find of the studio's.
const FOUND: u32 = 0xffc7_004e;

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
    at: Rc<std::cell::Cell<Bounds<Pixels>>>,
}

impl History {
    fn sift(&mut self) {
        self.shown = self.all.iter().filter(|s| dictate::has(s, &self.sought)).cloned().collect();
        self.list.reset_with_uniform_height(self.shown.len(), ROW_GUESS);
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
}

fn day_of(said: &Said) -> Option<chrono::NaiveDate> {
    chrono::DateTime::from_timestamp(said.at, 0).map(|t| t.with_timezone(&chrono::Local).date_naive())
}

impl Kotoba {
    /// The search's field, made with the window, which it belongs to.
    pub fn history_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search")));
        cx.subscribe_in(&field, window, |this, field, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let sought = dictate::sought(field.read(cx).value().as_ref());
                if let Some(h) = &mut this.history {
                    h.undoes = false;
                    if h.sought != sought {
                        h.sought = sought;
                        h.sift();
                    }
                }
                cx.notify();
            }
        })
        .detach();
        self.history_search = Some(field);
    }

    /// Dictation's history, opened over the settings once it is read. ⌘F
    /// goes to its search.
    pub fn open_history(&mut self, cx: &mut Context<Self>) {
        self.sheet_serial += 1;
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
        });
    }

    /// The history put away: it fades where it was.
    pub fn close_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One still being read does not open after this.
        self.sheet_serial += 1;
        if self.history.take().is_some() {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// One dictation deleted: it closes up where it stood, and goes from
    /// the file. The menu's Copy Last Dictation lets go of it too.
    pub fn forget_said(&mut self, said: Rc<Said>, cx: &mut Context<Self>) {
        let Some(h) = &mut self.history else { return };
        if !h.all.iter().any(|s| Rc::ptr_eq(s, &said)) {
            return;
        }
        h.all.retain(|s| !Rc::ptr_eq(s, &said));
        h.turning.retain(|r| !Rc::ptr_eq(&r.said, &said));
        h.turning.push(Turning { said: said.clone(), at: Instant::now(), out: true });
        h.deleted.push(said.clone());
        h.offered = Some(Instant::now());
        h.undoes = true;
        let next = h.all.first().map(|s| s.words.clone());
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

    /// The last one deleted put back where it was. False when there is
    /// none, or when what is undone is a word typed in the search.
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
        h.undoes = !h.deleted.is_empty();
        h.offered = h.undoes.then(Instant::now);
        let newest = h.all.first().map(|s| s.words.clone());
        self.set_last(newest, cx);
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

    pub fn render_history(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let (serial, list, at, searched, n, all_n, seeking, offered) = {
            let h = self.history.as_mut()?;
            if !h.guessed && h.list.viewport_bounds().size.width > px(0.) {
                h.guessed = true;
                h.list.reset_with_uniform_height(h.shown.len(), ROW_GUESS);
            }
            let offered = h.offered.is_some_and(|at| at.elapsed() < UNDO_FOR);
            let going = h.turning.iter().filter(|r| r.out).count();
            (h.serial, h.list.clone(), h.at.clone(), h.searched, h.shown.len().saturating_sub(going), h.all.len(), !h.sought.is_empty(), offered)
        };
        let keep = dictate::keep(&self.cfg.app.dictate_keep);
        // Under the title, how many and for how long; with none kept the
        // middle of the sheet says it.
        let kept = match keep.0 {
            "day" => t("kept 1 day on this Mac"),
            "week" => t("kept 1 week on this Mac"),
            "month" => t("kept 1 month on this Mac"),
            "year" => t("kept 1 year on this Mac"),
            _ => t("kept on this Mac"),
        };
        let many = if seeking { tf("{n} found", &[("n", &n)]) } else { count(all_n, "{n} dictation", "{n} dictations") };
        let sub = searched.then(|| format!("{many} · {kept}"));

        // The wheel is the list's own, and nothing under it hears it.
        let rows = {
            let list = list.clone();
            Rc::new(move |e: &ScrollEvent, _: &mut Window, _: &mut App| list.scroll_by(-e.delta.pixel_delta(px(20.)).y)) as crate::scroll::Wheel
        };
        self.scrollers.name_own(at.clone(), rows);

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
            // The list ends above the sheet's foot by its corner's room,
            // so a row cut at its edge stays inside the corner: a sheet
            // floats over the page and cannot be painted round.
            v_flex()
                .flex_1()
                .min_h_0()
                .pb(px(SHEET_FOOT))
                .child(
                    div()
                        .id(("history-rows", serial as usize))
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(gpui::list(list.clone(), cx.processor(|this, ix, _, cx| this.said_row(ix, cx))).size_full())
                        .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0())
                        .vertical_scrollbar(&list),
                )
                .into_any_element()
        };
        let search = searched.then(|| self.history_search.clone()).flatten().map(|field| sheet_field("history", &field, Some("icons/search.svg"), None, &theme, window, cx));
        let body = v_flex().flex_1().min_h_0().children(search).child(body).into_any_element();

        // The folder the history is kept in, opened in Finder.
        let over = lit("history-folder");
        let folder = div()
            .id(("history-folder", serial as usize))
            .size(px(20.))
            .flex_shrink_0()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(mix(theme.muted_foreground, theme.foreground, over))
            .lights("history-folder", theme.muted)
            .managed_tooltip(|window, cx| tip(t("Open in Finder"), window, cx))
            .on_click(|_, window, cx| {
                swallow_click(window, cx);
                if let Some(dir) = dictate::history_file().parent() {
                    let _ = std::fs::create_dir_all(dir);
                    crate::sys::open_path(dir);
                }
            })
            .child(Icon::default().path("icons/external-link.svg").with_size(px(12.)))
            .into_any_element();
        // The way back from a delete, for a while, in room the head has.
        let (there, moving) = self.motion.there("history-undo", offered, cx);
        let undo = (there > 0. || moving).then(|| {
            div()
                .opacity(there)
                .when(moving, |d| d.child(next_frame()))
                .child(small_pill("history-undo", "icons/undo-2.svg", t("Undo"), Press::Quiet, false, &theme).managed_tooltip(|window, cx| tip("⌘Z", window, cx)).when(offered, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.undo_forget(cx);
                    }))
                }))
                .into_any_element()
        });
        Some(self.over_settings("history", serial, t("Dictation History"), sub, Some(folder), undo, body, Rc::new(|this, window, cx| this.close_history(window, cx)), cx))
    }

    /// One dictation: its words and what was heard, each with its Copy,
    /// and under them when, how long and by which model; over the first of
    /// a day, the day.
    fn said_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(h) = &self.history else { return div().into_any_element() };
        let Some(said) = h.shown.get(ix).cloned() else { return div().into_any_element() };
        let last = ix + 1 == h.shown.len();
        let day = day_of(&said);
        let of_day = |ix: Option<usize>| ix.and_then(|ix| h.shown.get(ix)).is_some_and(|s| day_of(s) == day);
        let new_day = ix == 0 || !of_day(ix.checked_sub(1));
        let (open, moving) = h.open(&said);
        let tall = h.tall.clone();
        let sought = h.sought.clone();
        // A day's name stays while another of the day is under it, and goes
        // with the last one.
        let day_open = if of_day(Some(ix + 1)) { 1. } else { open };
        let head = new_day.then(|| {
            let (above, line, below) = (if ix == 0 { 6. } else { 14. }, 18., 4.);
            div()
                .h(px((above + line + below) * day_open))
                .overflow_hidden()
                .opacity(day_open)
                .child(div().px(px(10.)).pt(px(above)).pb(px(below)).text_size(px(11.5)).line_height(px(line)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(day.map(said_day).unwrap_or_default()))
        });
        let time = chrono::DateTime::from_timestamp(said.at, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string());
        let secs = said.secs.round() as u64;
        let mut meta = vec![time.unwrap_or_default(), format!("{}:{:02}", secs / 60, secs % 60)];
        meta.extend(dictate::name_of(&said.model).map(str::to_string));

        // The buttons beside the words show on the pointer, and the one
        // pressed keeps its tick a moment.
        let key = format!("said-{}", said.at);
        let shown = lit(&key);
        let well = if theme.mode.is_dark() { theme.sidebar } else { theme.muted };
        let button = |id: String, icon: &'static str, words: &'static str, held: bool, ink: Hsla| {
            let id: SharedString = id.into();
            div()
                .id(id.clone())
                .relative()
                .size(px(26.))
                .flex_shrink_0()
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .bg(mix(theme.popover, well, lit(&id)))
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .opacity(if held { 1. } else { shown })
                .child(hover_layer(id))
                .managed_tooltip(move |window, cx| tip(words, window, cx))
                .child(Icon::default().path(icon).with_size(px(13.)).text_color(ink))
        };
        let copy = |id: String, text: String, words: &'static str, cx: &mut Context<Self>| {
            let copied = self.copied.as_ref().is_some_and(|k| **k == *id);
            let of: SharedString = id.clone().into();
            button(id, if copied { "icons/check.svg" } else { "icons/copy.svg" }, if copied { t("Copied") } else { words }, copied, if copied { theme.primary } else { theme.muted_foreground })
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.copy_text(of.clone(), text.clone(), cx);
                }))
                .into_any_element()
        };
        let bin = {
            let id = format!("{key}-delete");
            let ink = mix(theme.muted_foreground, theme.danger, lit(&id));
            let said = said.clone();
            button(id, "icons/trash.svg", t("Delete"), false, ink)
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.forget_said(said.clone(), cx);
                }))
                .into_any_element()
        };
        // What the search found, marked where it stands.
        let marked = |text: &str| {
            let looks: Vec<_> = dictate::places(text, &sought).into_iter().map(|r| (r, HighlightStyle { background_color: Some(rgba(FOUND).into()), ..Default::default() })).collect();
            StyledText::new(text.to_string()).with_highlights(looks)
        };
        let line = |text: Div, buttons: Vec<AnyElement>| h_flex().items_start().gap(px(10.)).child(text.flex_1().min_w_0().whitespace_normal()).child(h_flex().w(px(56.)).flex_shrink_0().gap(px(4.)).children(buttons));
        let words = line(
            div().text_size(px(13.5)).line_height(px(20.)).child(marked(&said.words)),
            vec![copy(format!("{key}-words"), said.words.clone(), if said.raw.is_some() { t("Copy post-processed") } else { t("Copy") }, cx), bin],
        );
        // As it was heard, when post-processing changed it.
        let heard = said.raw.clone().map(|raw| line(div().text_size(px(12.5)).line_height(px(18.)).text_color(theme.muted_foreground).child(marked(&raw)), vec![copy(format!("{key}-raw"), raw, t("Copy as heard"), cx)]));
        let wash = if theme.mode.is_dark() { theme.foreground.opacity(0.05) } else { theme.muted.opacity(0.7) };
        let at = said.at;
        let row = v_flex()
            .id(SharedString::from(format!("{key}-row")))
            .relative()
            .pl(px(10.))
            .pr(px(8.))
            .py(px(8.))
            .gap(px(4.))
            .rounded(px(10.))
            .lights(key, wash)
            .child(words)
            .children(heard)
            .child(div().text_size(px(11.5)).text_color(theme.muted_foreground.opacity(0.85)).child(meta.join(" · ")))
            .child({
                let tall = tall.clone();
                canvas(
                    move |b, _, _| {
                        tall.borrow_mut().insert(at, f32::from(b.size.height));
                    },
                    |_, _, _, _| ()).absolute().inset_0()
            });
        // On its way it is as tall as it has come, cut at its foot; the
        // height it had is known, since it was drawn to be deleted.
        let room = tall.borrow().get(&at).copied().unwrap_or(f32::from(ROW_GUESS));
        let row = div().when(moving || open < 1., |d| d.h(px(room * open)).overflow_hidden().opacity(open).child(next_frame())).child(row);
        div().w_full().px(px(12.)).when(ix == 0, |d| d.pt(px(6.))).when(last, |d| d.pb(px(14.))).children(head).child(row).into_any_element()
    }
}
