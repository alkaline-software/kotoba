//! The settings window, Kotoba's only window but the file browser: a rail
//! of sections at the left, under the window's traffic lights, and the
//! chosen section's rows at the right, as Emaki's settings panel has them.
//! Permissions asks for the microphone and Accessibility ahead of the
//! first dictation. The history (`history.rs`), Terms and Avoid open on
//! sheets over it (`over_settings`), and lists drop down over all of it
//! (`controls.rs`); each of those is drawn in a `gpui::leaving`, which
//! fades it where it was once it is shut.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputState, Textarea};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};
use kotoba_core::{dictate, told, update};

use crate::kotoba::{Control, Dictate, Escape, Find, Kotoba, Lane, PickFor, Trigger, WordList, KEY_CONTEXT, SECTIONS};
use crate::i18n::{count, t, tf};
use crate::sys::{Login, Mic};
use crate::widgets::{chosen, dictate_key_signs, drop_pill, float_shadow, hover_layer, key_combo, key_text, lit, mix, next_frame, page_in, press_off, round_pill, run, same_room, small_pill, swallow_click, tip, tip_wrap, Lights as _, Press, FOLD_ANIM, MENU_IN, MENU_OUT};

/// The rail's width, and the page's margin at either side.
const RAIL_W: Pixels = px(190.);
const PAGE_X: Pixels = px(36.);
/// What the widest controls at a row's right take (the key with More and
/// Reset, the history's), so those on a page start and end together.
const CONTROL_W: Pixels = px(336.);
/// The key's field and the history's list, and the key's More and Reset.
const FIELD_W: Pixels = px(160.);
const DICTATE_PILL_W: Pixels = px(80.);
/// A permission's state or button, and the update's button. Each is
/// one width in every state and every language, measured with the text
/// system over every word it can show (`docs/design.md`, A press moves
/// nothing): a button that took the width of its new words moved its
/// edge at the press.
const PERMIT_W: Pixels = px(168.);
const UPDATE_W: Pixels = px(194.);
/// Copy All on a list's sheet, which says Copied a moment after.
const COPY_W: Pixels = px(134.);
/// The language's list at General's top right.
const LANGUAGE_W: Pixels = px(136.);
/// The two slots at a model's right, one width, so every button down a
/// lane is one size and stands in one column, and holds its longest word
/// in every language (Download in Japanese and French).
const MODEL_SLOT_W: Pixels = px(110.);
/// The preferences' field: this tall, or in a short window what room
/// is left above it (the window's top, the field's name) and below it
/// (dictation's card above, the words' row below, the page's foot), and
/// never shorter than the least.
/// Filling the window was tried: the field outgrew what is typed in it.
const PREFERENCES_H: Pixels = px(300.);
const PREFERENCES_ROOM: Pixels = px(438.);
const PREFERENCES_LEAST: Pixels = px(160.);
/// The window's top, clear for the traffic lights and dragged by.
const TOP_H: Pixels = px(52.);
/// The room under a list that scrolls to a sheet's foot: a sheet is
/// rounded 18, and a row's ground cut at the very foot stood square
/// past the curve.
pub(crate) const SHEET_FOOT: f32 = 8.;
/// How long the window takes to fade into a new language.
const LANG_FADE: Duration = Duration::from_millis(260);

impl Render for Kotoba {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::widgets::drawing(window, cx);
        self.viewport_h = window.viewport_size().height;
        // The preferences changed from outside the field: it takes them as
        // one edit of the stretch that differs, the caret kept where it
        // stood among the words, as Onyx's note takes the disk's text
        // (`one_edit`). Set whole, the caret went to the end.
        if std::mem::take(&mut self.told_reload) {
            if let Some(field) = self.clean_prompt.clone() {
                let text = self.told.preferences.clone();
                field.update(cx, |s, cx| {
                    let now = s.value().to_string();
                    if now == text {
                        return;
                    }
                    let (range, middle) = one_edit(&now, &text);
                    let at = s.cursor();
                    let cursor = if at <= range.start {
                        at
                    } else if at >= range.end {
                        at + middle.len() - range.len()
                    } else {
                        range.start + middle.len()
                    };
                    s.replace_bytes(range, middle, cursor, window, cx);
                });
            }
        }
        // The scrollers name themselves again as they are drawn, the page's
        // before anything on it. A sheet or a list over the page has the
        // wheel to itself: under it nothing scrolls.
        self.scrollers.begin();
        self.scrollers.name(&self.settings_scroll);
        if self.history.is_some() || self.words_sheet.is_some() || self.pick.is_some() {
            self.scrollers.over();
        }
        let theme = cx.theme().clone();
        div()
            .id("kotoba")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .bg(theme.popover)
            .text_color(theme.foreground)
            // Escape stops dictation before anything else it does, in
            // whatever field has the keys.
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.cancel_dictation(cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &gpui_component::input::Escape, _, cx| {
                if this.cancel_dictation(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.words_confirm.is_some() {
                    this.words_confirm = None;
                    cx.notify();
                } else if this.words_sheet.is_some() {
                    this.close_words(window, cx);
                } else if this.history.is_some() {
                    this.close_history(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Dictate, _, cx| this.toggle_dictation(cx)))
            .on_action(cx.listener(|this, _: &Control, _, cx| this.toggle_control(cx)))
            // With the keyboard in no field: the history's own undo, and
            // its search.
            .on_action(cx.listener(|this, _: &gpui_component::input::Undo, _, cx| {
                this.undo_forget(cx);
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                if let Some(field) = this.history_search.clone().filter(|_| this.history.is_some()) {
                    field.update(cx, |s, cx| s.focus(window, cx));
                }
            }))
            .child(crate::scroll::router(&self.scrollers, cx.entity_id()))
            // A new language: the window fades into it, once, off the
            // change's own clock.
            .child({
                let fade = self.lang_at.map(|at| run(at, LANG_FADE)).filter(|(_, moving)| *moving);
                div().size_full().when_some(fade, |d, (t, _)| d.opacity(0.3 + 0.7 * t).child(next_frame())).child(self.render_settings(cx))
            })
            .child(gpui::leaving("history-over", MENU_OUT, self.render_history(window, cx)))
            .child(gpui::leaving("words-over", MENU_OUT, self.words_sheet.map(|(list, serial)| self.render_words(list, serial, window, cx))))
            .child(gpui::leaving("pick-over", MENU_OUT, self.render_pick(window, cx)))
    }
}

impl Kotoba {
    fn render_settings(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let app = self.cfg.app.clone();

        let said = |t: &'static str| Some(div().child(t).into_any_element());

        let section = self.section;
        let rows: Vec<AnyElement> = match section {
            "dictation" => self.dictation_rows(cx),
            "models" => self.models_rows(cx),
            "control" => self.control_rows(cx),
            "files" => self.file_rows(cx),
            // General: how the app stands on this Mac, and what the system
            // has to allow.
            "general" => {
                let appearance_key = match app.appearance.as_str() {
                    "light" => "light",
                    "dark" => "dark",
                    _ => "system",
                };
                let appearance = div().w(CONTROL_W).child(self.motion.segmented("appearance", vec![("system", "icons/device-desktop.svg", t("System").into()), ("light", "icons/sun.svg", t("Light").into()), ("dark", "icons/moon.svg", t("Dark").into())], appearance_key, true, Rc::new(|this: &mut Self, key, window, cx| this.set_appearance(key, window, cx)), cx)).into_any_element();
                // Opening at login is the system's to keep: while it waits
                // on the person in Login Items, the way there stands in
                // the room before the switch, and what to do there is its
                // tooltip. A line under the row's name grew the card at
                // the press. It fades in and out with the state.
                let waiting = self.login == Login::Waiting;
                let (there, moving) = self.motion.there("login-items", waiting, cx);
                let items = (there > 0. || moving).then(|| {
                    let pill = small_pill("login-items", "icons/external-link.svg", t("Login Items"), Press::Quiet, false, &theme).h(px(28.)).managed_tooltip(|window, cx| tip(t("Allow Kotoba in Login Items."), window, cx)).when(waiting, |d| d.on_click(|_, _, _| crate::sys::open_login_items()));
                    div().opacity(there).when(moving, |d| d.child(next_frame())).child(pill)
                });
                let login = h_flex()
                    .gap(px(10.))
                    .items_center()
                    .children(items)
                    .child(self.motion.switch("login", self.login != Login::Off, Rc::new(|this: &mut Self, on, _, cx| this.set_login(on, cx)), cx))
                    .into_any_element();
                let shown = self.motion.switch("bar-icon", app.bar_icon, Rc::new(|this: &mut Self, on, _, cx| this.set_bar_icon(on, cx)), cx);
                let swap = self.motion.switch("bar-swap", app.bar_swap, Rc::new(|this: &mut Self, on, _, cx| this.set_bar_swap(on, cx)), cx);
                // Each permission: whether it is given, and the one thing
                // to do about it when it is not. Asked here ahead of the
                // first dictation, so it does not stop to ask then.
                let given = |id: &'static str| h_flex().id(id).h(px(28.)).w_full().gap(px(6.)).items_center().justify_center().rounded(px(8.)).bg(theme.success.opacity(0.1)).text_size(px(12.5)).text_color(theme.success).child(Icon::default().path("icons/check.svg").with_size(px(14.))).child(t("Allowed"));
                let press = |id: &'static str, icon: &'static str, label: &'static str, kind: Press| small_pill(id, icon, label, kind, false, &theme).h(px(28.)).w_full().justify_center();
                let ax = if self.outside_on {
                    given("ax-given").into_any_element()
                } else {
                    press("ax-allow", "icons/shield.svg", t("Allow"), Press::Primary).on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.allow_accessibility(cx);
                    })).into_any_element()
                };
                let mic = match self.mic {
                    Mic::Allowed => given("mic-given").into_any_element(),
                    Mic::Unasked => press("mic-allow", "icons/microphone.svg", t("Allow"), Press::Primary)
                        .on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.allow_microphone(cx);
                        }))
                        .into_any_element(),
                    Mic::Refused => press("mic-open", "icons/external-link.svg", t("Open Settings"), Press::Quiet)
                        .on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.allow_microphone(cx);
                        }))
                        .into_any_element(),
                };
                let permit = |el: AnyElement| div().w(PERMIT_W).child(el).into_any_element();
                // Both of the microphone's lines in one room, so its row
                // is one height whatever the system answers.
                let refused = self.mic == Mic::Refused;
                let mic_line = same_room(div().child(t("To hear you.")).into_any_element(), div().child(t("Turn it on in System Settings.")).into_any_element(), self.motion.there("mic-line", refused, cx)).into_any_element();
                vec![
                    group(
                        Some(t("App")),
                        None,
                        vec![
                            line(t("Theme"), None, appearance, &theme),
                            line(t("Launch at login"), None, login, &theme),
                            line(t("Show in menu bar"), said(t("When hidden, open Kotoba again to come back here.")), shown, &theme),
                            line(t("Swap clicks"), said(t("Left click shows the menu, right click opens settings.")), swap, &theme),
                        ],
                        &theme,
                    ),
                    group(Some(t("Permissions")), None, vec![line(t("Microphone"), Some(mic_line), permit(mic), &theme), line(t("Accessibility"), said(t("For the shortcut and paste.")), permit(ax), &theme)], &theme),
                ]
            }
            // About, as in every product of the studio's: the title card,
            // the pills, then the updates.
            "about" => {
                let current = update::current_version();
                let updates = self.updates_group(cx);
                let link = |id: &'static str, name: &'static str, url: &'static str| {
                    div()
                        .id(id)
                        .relative()
                        .cursor_pointer()
                        .text_color(mix(theme.foreground, theme.primary, lit(id)))
                        .text_decoration_1()
                        .text_decoration_color(mix(theme.foreground.opacity(0.35), theme.primary, lit(id)))
                        .child(hover_layer(id))
                        .on_click(move |_, _, _| crate::sys::open(url))
                        .child(name)
                };
                let prose = || h_flex().flex_wrap().justify_center().text_size(px(13.5)).line_height(px(22.)).text_color(theme.muted_foreground);
                let go = |id: &'static str, icon: &'static str, label: &'static str, url: String| small_pill(id, icon, label, Press::Quiet, false, &theme).h(px(28.)).on_click(move |_, _, _| crate::sys::open(&url));
                let accent = theme.primary;
                let site = update::repo_page();
                vec![
                    // A title card, set in the middle as a film's first
                    // one is, on a plain plate of the fields' ground: who
                    // presents, the app, its version.
                    v_flex()
                        .w_full()
                        .items_center()
                        .pt(px(30.))
                        .pb(px(28.))
                        .rounded(CARD_R)
                        .border_1()
                        .border_color(theme.border)
                        .bg(card_ground(&theme))
                        .child(weave(t("{studio} presents"), vec![("studio", link("about-studio", "Alkaline Software", "https://github.com/alkaline-software").into_any_element())], prose().text_size(px(14.))))
                        .child(div().id("about-icon").relative().mt(px(18.)).cursor_pointer().opacity(1. - 0.18 * lit("about-icon")).child(hover_layer("about-icon")).on_click({
                            let site = site.clone();
                            move |_, _, _| crate::sys::open(&site)
                        }).child(img("icon/icon-512.png").size(px(88.)).flex_shrink_0()))
                        .child(
                            div()
                                .id("about-name")
                                .relative()
                                .mt(px(6.))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .opacity(1. - 0.18 * lit("about-name"))
                                .child(hover_layer("about-name"))
                                .on_click({
                                    let site = site.clone();
                                    move |_, _, _| crate::sys::open(&site)
                                })
                                .line_height(px(48.))
                                .text_color(accent)
                                .child(div().text_size(px(42.)).when_some(crate::fonts::wordmark_family(cx), |d, f| d.font_family(f)).child("Kotoba"))
                                .child(crate::fonts::kanji(42., cx)),
                        )
                        .child(div().mt(px(4.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(tf("Version {v}", &[("v", &current)])))
                        .into_any_element(),
                    h_flex()
                        .w_full()
                        .justify_center()
                        .pt(px(4.))
                        .gap(px(8.))
                        .child(go("about-source", "icons/github.svg", "GitHub", site.clone()))
                        .child(go("about-notes", "icons/file-text.svg", t("Release Notes"), update::release_page(current)))
                        .child(small_pill("about-licenses", "icons/book-open.svg", t("Licenses"), Press::Quiet, false, &theme).h(px(28.)).on_click(|_, _, _| crate::licenses::show()))
                        .into_any_element(),
                    // More room over it than the page's gap, so the pills
                    // close the credits and the card starts something else.
                    div().w_full().pt(px(12.)).child(updates).into_any_element(),
                ]
            }
            // Every section is one of `SECTIONS` (`show_settings`).
            _ => Vec::new(),
        };
        // The language, by the system's or by a flag and its letters, in
        // a list that drops down; a press on it is not a drag of the top.
        let (lang_icon, lang_label) = match crate::i18n::CHOICES.iter().find(|(c, _, _)| *c == app.language) {
            Some((_, flag, letters)) => (Some(*flag), letters.to_string()),
            None => (Some("icons/globe.svg"), t("System").to_string()),
        };
        let language = page_in(
            "language-pick",
            div().w(LANGUAGE_W).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(self.settings_pick_h(PickFor::Language, "language", lang_icon, lang_label, px(28.), cx)),
        );
        let title = SECTIONS.iter().find(|(k, _, _)| *k == section).map(|(_, name, _)| t(name)).unwrap_or(t("General"));
        let notice = self.notice_line(cx);
        let rail = self.settings_rail(cx);
        h_flex()
            .size_full()
            .items_stretch()
            .child(rail)
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    // The window's top is dragged by, and holds the
                    // section's name, level with the traffic lights, as
                    // the Mac's own settings do. It fades in with the page.
                    // At its right a notice, in the top's empty room, then,
                    // on General, the window's language. Where a language's
                    // words leave no room for both, what is at the right
                    // goes under the title whole: it never meets the title,
                    // and never leaves the page.
                    .child(
                        Self::drag_region(h_flex().min_h(TOP_H).flex_wrap().flex_shrink_0().w_full().px(PAGE_X).items_center(), cx)
                            .child(page_in(format!("title-{section}"), h_flex().h(TOP_H).flex_shrink_0().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)))
                            .child(
                                h_flex()
                                    .h(px(40.))
                                    .flex_1()
                                    .min_w(LANGUAGE_W)
                                    .items_center()
                                    .child(div().flex_1().min_w(px(16.)))
                                    .children(notice)
                                    .when(section == "general", |d| d.child(div().w(px(12.)).flex_shrink_0()).child(language)),
                            ),
                    )
                    .child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(
                                v_flex()
                                    .id("settings-body")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.settings_scroll)
                                    .px(PAGE_X)
                                    .pt(px(2.))
                                    .pb(px(16.))
                                    .child(page_in(
                                        format!("page-{section}"),
                                        v_flex().gap(px(18.)).children(rows),
                                    )),
                            )
                            .vertical_scrollbar(&self.settings_scroll),
                    ),
            )
    }

    /// The rail of sections at the window's left, under its traffic
    /// lights: an icon and a name per section, the chosen one on a plate.
    /// General wears a dot while a permission is not given, and About
    /// while a newer Kotoba waits.
    fn settings_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let current = self.section;
        let wanting = !self.all_allowed();
        let update_waiting = self.update.available.is_some();
        Self::drag_region(
            v_flex()
                .w(RAIL_W)
                .h_full()
                .flex_shrink_0()
                .pt(TOP_H)
                .px(px(10.))
                .gap(px(2.))
                .bg(if theme.mode.is_dark() { theme.sidebar } else { theme.muted.opacity(0.5) })
                .border_r_1()
                .border_color(theme.border),
            cx,
        )
        .children(SECTIONS.iter().map(|(key, label, icon)| {
            let active = *key == current;
            let key: &'static str = key;
            let dot = (key == "general" && wanting) || (key == "about" && update_waiting);
            let (there, moving) = self.motion.there(&format!("nav-dot-{key}"), dot, cx);
            // The chosen one's plate and the pointer's are one ground,
            // which a press takes from the one to the other.
            let light = format!("nav-{key}");
            h_flex()
                .id(SharedString::from(format!("settings-nav-{key}")))
                .relative()
                .h(px(30.))
                .px(px(10.))
                .gap(px(9.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .lights_or(light.clone(), active, theme.sidebar_accent.opacity(0.6), theme.sidebar_accent)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.section != key {
                        this.section = key;
                        this.settings_scroll.set_offset(point(px(0.), px(0.)));
                        this.mic = crate::sys::mic();
                    }
                    cx.notify();
                }))
                .child(Icon::default().path(*icon).with_size(px(15.)).text_color(mix(theme.muted_foreground, theme.foreground, chosen(&light, active))))
                .child(div().flex_1().min_w_0().text_size(px(13.)).child(crate::widgets::weighted(t(label), chosen(&light, active), theme.foreground, theme.sidebar_foreground)))
                .when(there > 0. || moving, |d| d.child(div().size(px(7.)).flex_shrink_0().rounded_full().bg(theme.primary).opacity(there).when(moving, |d| d.child(next_frame()))))
        }))
        .into_any_element()
    }

    /// Updates, under the credits, as little as possible: one button that
    /// is "Check for updates" until a check finds something and "Update to
    /// x" after, in one width, and what a check found, or the new
    /// release's notes, beside the row's name, in room the row has in
    /// every state. That note goes after `UPDATE_NOTE_FOR`, fading where
    /// it stands; a download's progress stays while it runs. A line under
    /// the name grew the row and moved the card under it, and a result
    /// left on the button stayed there (`docs/design.md`, A press moves
    /// nothing).
    fn updates_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let u = &self.update;
        let lasting = u.installing;
        let said: String = if u.installing {
            match u.progress {
                Some((done, Some(total))) if total > 0 => tf("Downloading… {p}%", &[("p", &(done * 100 / total))]),
                Some(_) => t("Downloading…").to_string(),
                None => t("Installing… Kotoba restarts by itself.").to_string(),
            }
        } else if !u.install_error.is_empty() {
            tf("The update did not go through: {e}", &[("e", &u.install_error)])
        } else if !u.error.is_empty() {
            t("Could not reach GitHub.").to_string()
        } else if u.available.is_none() && u.answered && !u.automatic {
            t("Up to date.").to_string()
        } else {
            String::new()
        };
        let can_install = u.available.is_some() && !u.installing;
        let checking = u.checking;
        let notes_url = u.available.as_deref().map(update::release_page);
        let press = |id: &'static str, icon: &'static str, label: String, kind: Press, off: bool| small_pill(id, icon, label, kind, off, &theme).h(px(28.)).w(UPDATE_W).justify_center();
        let button = if can_install {
            press("update-now", "icons/download.svg", tf("Update to {v}", &[("v", &u.available.as_deref().unwrap_or(""))]), Press::Primary, false).on_click(cx.listener(|this, _, _, cx| this.install_update_now(cx))).into_any_element()
        } else if u.installing {
            press("update-busy", "icons/download.svg", t("Updating…").to_string(), Press::Quiet, true).into_any_element()
        } else {
            press("update-check", "icons/refresh.svg", if checking { t("Checking…") } else { t("Check for updates") }.to_string(), Press::Quiet, checking).when(!checking, |d| d.on_click(cx.listener(|this, _, _, cx| this.check_updates_now(cx)))).into_any_element()
        };
        let note: Option<AnyElement> = if !said.is_empty() {
            let whole: SharedString = said.clone().into();
            Some(div().id("update-said").min_w_0().truncate().managed_tooltip(move |window, cx| tip_wrap(whole.clone(), window, cx)).child(said).into_any_element())
        } else {
            notes_url.map(|url| {
                let (ink, over) = (theme.muted_foreground, lit("update-notes"));
                div()
                    .id("update-notes")
                    .relative()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_color(mix(ink, theme.primary, over))
                    .text_decoration_1()
                    .text_decoration_color(mix(ink.opacity(0.6), theme.primary, over))
                    .child(hover_layer("update-notes"))
                    .on_click(move |_, _, _| crate::sys::open(&url))
                    .child(t("Release notes"))
                    .into_any_element()
            })
        };
        // Progress stays while it runs; anything else passes.
        let note = note.and_then(|n| if lasting { Some(n) } else { passing("update-note", n, &u.said, cx) });
        let auto_check = self.motion.switch("update-auto", self.cfg.app.check_updates, Rc::new(|this: &mut Self, on, _, cx| this.set_check_updates(on, cx)), cx);
        group(None, None, vec![line_noted(t("Updates"), note, button, &theme), line(t("Check automatically"), None, auto_check, &theme)], &theme)
    }

    /// The notice, in the window's top beside the section's name: room
    /// that is there in every state, so a notice moves nothing on the page
    /// (opened at the page's head, it pushed the page down at the press
    /// that asked for it). At most two lines; what is cut is in its
    /// tooltip. It fades in, fades out from what it last said, and goes at
    /// a click.
    fn notice_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        if let Some(n) = &self.notice {
            *self.notice_kept.borrow_mut() = (n.words.clone(), n.error);
        }
        let on = self.notice.is_some();
        let (there, moving) = self.motion.there("notice", on, cx);
        if there <= 0. && !on && !moving {
            return None;
        }
        let (words, error) = self.notice_kept.borrow().clone();
        let ink = if error { theme.danger } else { theme.muted_foreground };
        let all = words.clone();
        let chip = h_flex()
            .id("notice")
            .min_w_0()
            .flex_shrink(1.)
            .max_w(px(460.))
            .gap(px(7.))
            .px(px(10.))
            .py(px(5.))
            .items_center()
            .rounded(px(8.))
            .bg(if error { theme.danger.opacity(0.08) } else { theme.muted.opacity(0.7) })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .managed_tooltip(move |window, cx| tip_wrap(all.clone(), window, cx))
            .when(on, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.notice = None;
                    cx.notify();
                }))
            })
            .child(Icon::default().path(if error { "icons/triangle-alert.svg" } else { "icons/info.svg" }).with_size(px(14.)).text_color(ink).flex_shrink_0())
            .child(div().min_w_0().text_size(px(12.)).line_height(px(15.)).line_clamp(2).text_ellipsis().text_color(theme.foreground).child(words));
        Some(chip.opacity(there).when(moving, |d| d.child(next_frame())).into_any_element())
    }

    /// Models: speech to text over post-processing, each with all its
    /// models. Why a download stopped is on that model's Download.
    fn models_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![self.dictate_lane(Lane::Speech, cx), self.dictate_lane(Lane::Clean, cx)]
    }

    /// Dictation: one card of its key, the microphone, and how long the
    /// history keeps what was written, with the way to it; then Customize,
    /// what the person tells it (`told_rows`).
    fn dictation_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let theme_ref = &theme;
        let rows = vec![
            self.key_row(Trigger::Dictate, t("Starts and stops dictation."), cx),
            // The microphone it listens to: the system's input unless one
            // is chosen.
            line(
                t("Input"),
                None,
                div().w(CONTROL_W).child(self.settings_pick_h(PickFor::Mic, "mic", Some("icons/microphone.svg"), self.mic_label(), px(28.), cx)).into_any_element(),
                theme_ref,
            ),
            self.history_row(cx),
        ];
        let mut all = vec![group(None, None, rows, &theme)];
        all.extend(self.told_rows(cx));
        all
    }

    /// A key's row, for dictation or for control: its field, More and
    /// Reset at the row's right, and under the row, across the card, what
    /// is said of the key.
    fn key_row(&mut self, which: Trigger, under: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let control = which == Trigger::Control;
        let current = if control { self.cfg.app.control_key.clone() } else { self.cfg.app.dictate_key.clone() };
        let first = kotoba_core::config::AppConfig::default();
        let at_first = current == if control { first.control_key } else { first.dictate_key };
        let recording = self.dictate_key_rec && self.key_for == which;
        let (field_id, more_id, reset_id, pick_for) = if control { ("control-key", "control-key-more", "control-key-reset", PickFor::ControlKey) } else { ("dictate-key", "dictate-key-more", "dictate-key-reset", PickFor::DictateKey) };
        let focus = if control { self.control_key_focus.clone() } else { self.dictate_key_focus.clone() };
        let kept = if control { &self.control_kept } else { &self.dictate_kept };
        let field = div()
            .id(field_id)
            .track_focus(&focus)
            .w_full()
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(theme.muted)
            .border_1()
            .border_color(if recording { theme.primary } else { gpui::transparent_black() })
            .cursor_pointer()
            .text_size(px(13.))
            .on_click(cx.listener(move |this, _, window, cx| {
                // A second press leaves the key as it was.
                this.dictate_key_rec = !(this.dictate_key_rec && this.key_for == which);
                this.key_for = which;
                this.dictate_key_note = None;
                window.focus(if which == Trigger::Control { &this.control_key_focus } else { &this.dictate_key_focus }, cx);
                cx.notify();
            }))
            .child(if recording { div().text_color(theme.muted_foreground).child(t("Press the keys")).into_any_element() } else { key_combo(&dictate_key_signs(&current), theme.muted_foreground).into_any_element() })
            .into_any_element();
        // Modifiers alone, which no key pressed in the field can be, and
        // the F keys, are chosen from the list that drops from More.
        let more_open = self.pick.as_ref().is_some_and(|p| p.what == pick_for);
        let more = div()
            .relative()
            .flex_shrink_0()
            .child(
                drop_pill(more_id, t("More"), more_open, &theme)
                    .min_w(DICTATE_PILL_W)
                    .managed_tooltip(|window, cx| tip(t("Modifier keys and F keys"), window, cx))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        this.dictate_key_rec = false;
                        this.dictate_key_note = None;
                        this.pick_toggle(pick_for, cx);
                    })),
            )
            .child(self.pick_mark(pick_for, cx));
        // Why a key was not taken stands in the line under the row's
        // name, in the room of what the key does, and the two fade one
        // into the other. A note folding open under the row moved the card
        // at the press.
        let note = self.dictate_key_note.clone().filter(|_| self.key_for == which);
        if let Some(n) = &note {
            kept.borrow_mut().0 = n.clone();
        }
        let said = kept.borrow().0.clone();
        let noted = note.is_some();
        let under = same_room(
            div().whitespace_nowrap().child(under).into_any_element(),
            // One line's height, whatever its keys' caps: a cap is taller
            // than the line, and the row grew by it at the press.
            div().h(px(15.)).flex().items_center().text_color(theme.warning).child(key_text(&said)).into_any_element(),
            self.motion.there(&format!("{field_id}-note"), noted, cx),
        )
        .into_any_element();
        // With Fn chosen and the Mac giving it a job of its own, a tap
        // would do both; with F1 to F12 and the Mac's keys doing what is
        // printed on them, the key would not reach Kotoba at all. A mark
        // on the key's field says so, its tooltip says what to change,
        // and a click opens Keyboard settings. It goes once the window
        // comes back with that done. A guide folding open under the row
        // moved the card at the press that chose the key.
        let key_job = if crate::kotoba::key_has_use(&current) { self.key_use.flatten() } else { None };
        if let Some(job) = key_job {
            let mut kept = kept.borrow_mut();
            kept.1 = job;
            kept.2 = dictate_key_signs(&current);
        }
        let job = kept.borrow().1;
        let words = if job == "printed" {
            let key = kept.borrow().2.clone();
            format!("{} {}", tf("On Apple keyboards, {key} does what is printed on it unless Fn 🌐 is held.", &[("key", &key)]), t("Or turn on “Use F1, F2, etc. keys as standard function keys” in Keyboard Shortcuts."))
        } else {
            let also = match job {
                "input" => t("Fn 🌐 would also change the input source."),
                "emoji" => t("Fn 🌐 would also show emoji and symbols."),
                "dictation" => t("Fn 🌐 would also start Apple's dictation."),
                _ => t("Fn 🌐 also has a use in macOS."),
            };
            format!("{also} {}", t("Set it to Do Nothing."))
        };
        let words = format!("{words} {}", t("Click to open Keyboard Settings."));
        let (mark_there, mark_moving) = self.motion.there(&format!("{field_id}-job"), key_job.is_some(), cx);
        let mark = (mark_there > 0. || mark_moving).then(|| {
            div()
                .id(SharedString::from(format!("{field_id}-job")))
                .absolute()
                .right(px(6.))
                .top(px(5.))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .cursor_pointer()
                .lights(format!("{field_id}-job"), theme.warning.opacity(0.14))
                .opacity(mark_there)
                .when(mark_moving, |d| d.child(next_frame()))
                .managed_tooltip(move |window, cx| tip_wrap(words.clone(), window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, window, cx| {
                    swallow_click(window, cx);
                    crate::sys::open(crate::sys::KEYBOARD_SETTINGS_URL);
                })
                .child(Icon::default().path("icons/triangle-alert.svg").with_size(px(14.)).text_color(theme.warning))
                .into_any_element()
        });
        let theme_ref = &theme;
        line(
            t("Shortcut"),
            Some(under),
            h_flex()
                .w(CONTROL_W)
                .items_center()
                .gap(px(8.))
                .child(div().relative().flex_1().min_w_0().child(field).children(mark))
                .child(more)
                .child(
                    small_pill(reset_id, "icons/rotate.svg", t("Reset"), Press::Quiet, at_first, &theme)
                        .h(px(28.))
                        .min_w(DICTATE_PILL_W)
                        .justify_center()
                        .flex_shrink_0()
                        .when(!at_first, |d| d.on_click(cx.listener(move |this, _, _, cx| this.reset_key(which, cx)))),
                )
                .into_any_element(),
            theme_ref,
        )
    }

    /// Control: its key, and who takes what needs the screen read.
    fn control_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let chosen = match self.cfg.app.control_agent.as_str() {
            "claude" => "claude",
            "codex" => "codex",
            _ => "none",
        };
        let agents = div().w(CONTROL_W).child(self.motion.segmented("agent", vec![("none", "", t("None").into()), ("claude", "", "Claude Code".into()), ("codex", "", "Codex".into())], chosen, true, Rc::new(|this: &mut Self, agent, _, cx| this.set_agent(if agent == "none" { "" } else { agent }, cx)), cx)).into_any_element();
        // Both of the Agent's lines in one room: as long as the longer in
        // every language, so a choice never changes the row's height.
        let agent = chosen != "none";
        let note = same_room(div().child(t("For what needs the screen read. Nothing leaves this Mac.")).into_any_element(), div().child(t("Reads the screen. What you say and what it reads go to that service.")).into_any_element(), self.motion.there("agent-line", agent, cx)).into_any_element();
        let key = self.key_row(Trigger::Control, t("Control this Mac by voice."), cx);
        vec![group(None, None, vec![key, line(t("Agent"), Some(note), agents, &theme)], &theme)]
    }

    /// Files: what asks for one, the studio's panel or the Mac's, and the
    /// folders pinned in the first.
    fn file_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let system = self.cfg.app.file_browser == crate::browser::SYSTEM;
        let browser = div()
            .w(CONTROL_W)
            .child(self.motion.segmented(
                "file-browser",
                vec![("builtin", "icons/folder-open.svg", t("Built-in").into()), (crate::browser::SYSTEM, "icons/device-desktop.svg", t("The System's").into())],
                if system { crate::browser::SYSTEM } else { "builtin" },
                true,
                Rc::new(|this: &mut Self, key, _, cx| {
                    crate::browser::take(key);
                    this.set(|app| app.file_browser = key.to_string(), cx);
                }),
                cx,
            ))
            .into_any_element();
        let made = file_browser::places_made(cx);
        let places = small_pill("places-reset", "icons/rotate.svg", t("Reset"), Press::Quiet, !made, &theme)
            .h(px(28.))
            .min_w(DICTATE_PILL_W)
            .justify_center()
            .when(made, |d| {
                d.on_click(cx.listener(|_, _, _, cx| {
                    file_browser::places_reset(cx);
                    cx.notify();
                }))
            })
            .into_any_element();
        vec![group(Some(t("File browser")), None, vec![line(t("Open and save with"), None, browser, &theme), line(t("Pinned folders"), None, places, &theme)], &theme)]
    }

    /// The folder the preferences and the lists are kept in: Kotoba's own
    /// or one the person chose, its path under the row's name, or that it
    /// is not there, and a round button beside it that opens it in Finder. What it holds is what the page shows.
    fn folder_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dir = told::dir(&self.cfg.app);
        let shown = told::shown(&dir);
        let chosen = told::chosen_dir(&self.cfg.app);
        let label = match &chosen {
            Some(path) => path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| shown.clone()),
            None => t("Default").to_string(),
        };
        let there = chosen.is_none() || dir.is_dir();
        let detail = if there { div().min_w_0().truncate().child(shown) } else { div().min_w_0().truncate().text_color(theme.danger).child(tf("Not found: {path}", &[("path", &shown)])) };
        line(
            t("Folder"),
            Some(detail.into_any_element()),
            h_flex()
                .w(CONTROL_W)
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(self.settings_pick_h(PickFor::Folder, "writing-folder", Some("icons/folder-open.svg"), label, px(28.), cx)))
                .child(round_pill("writing-folder-open", "icons/external-link.svg", Press::Quiet, !there, &theme).managed_tooltip(|window, cx| tip(t("Open in Finder"), window, cx)).when(there, |d| {
                    d.on_click(move |_, window, cx| {
                        swallow_click(window, cx);
                        // Kotoba's own is made if it is not there yet.
                        let _ = std::fs::create_dir_all(&dir);
                        crate::sys::open_path(&dir);
                    })
                }))
                .into_any_element(),
            &theme,
        )
    }

    /// How long what dictation writes is kept, and the way to it.
    fn history_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let keep = t(kotoba_core::dictate::keep(&self.cfg.app.dictate_keep).1).to_string();
        line(
            t("History"),
            Some(div().child(t("Kept on this Mac only.")).into_any_element()),
            h_flex()
                .w(CONTROL_W)
                .items_center()
                .gap(px(8.))
                .child(div().w(FIELD_W).child(self.settings_pick_h(PickFor::DictateKeep, "dictate-keep", Some("icons/history.svg"), keep, px(28.), cx)))
                .child(small_pill("dictate-history", "icons/list-bullets.svg", t("Show History"), Press::Quiet, false, &theme).h(px(28.)).flex_1().justify_center().on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    this.open_history(cx);
                })))
                .into_any_element(),
            &theme,
        )
    }

    /// One lane of Models, a group: its name (post-processing's with its
    /// switch at the right), and every model on its card, the most
    /// capable first, in an order that stays put as one is chosen.
    fn dictate_lane(&self, lane: Lane, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let in_use = self.lane_chosen(lane);
        let title = match lane {
            Lane::Speech => t("Speech to Text"),
            Lane::Clean => t("Post-processing"),
        };
        let models = lane.models();
        let switch = (lane == Lane::Clean).then(|| {
            let on = self.cfg.app.clean_on && in_use.is_some();
            self.motion.switch("clean-on", on, Rc::new(|this: &mut Self, on, _, cx| this.set_clean_on(on, cx)), cx)
        });
        let last = models.len().saturating_sub(1);
        let rows: Vec<AnyElement> = models.iter().enumerate().map(|(i, m)| self.model_row(lane, m, in_use, (i == 0, i == last), cx)).collect();
        v_flex().gap(px(6.)).child(group_head(Some(div().child(title).into_any_element()), switch, &theme)).child(card(rows, &theme)).into_any_element()
    }

    /// One model on its row of the lane's card: its maker's mark, its
    /// name with its size, what sets it apart and its languages, and at
    /// the right what is done with it: Download (a line filling as it
    /// comes, with Stop), Use, or "In use", with Remove once it is here.
    /// The one in use is washed with the accent, rounded where it meets
    /// the card's corners (`ends`, first and last), and a click on a row
    /// that is here takes it up.
    fn model_row(&self, lane: Lane, m: &'static dictate::Model, in_use: Option<&'static dictate::Model>, ends: (bool, bool), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let well = theme.muted;
        let here = dictate::installed(m);
        let using = in_use.is_some_and(|u| u.key == m.key);
        // A post-processing model chosen while it is off is not in use:
        // the accent goes from its row. Nothing is faded: every button here
        // works with the switch off.
        let resting = lane == Lane::Clean && !self.cfg.app.clean_on;
        let (rest, rest_moving) = self.motion.there(&format!("lane-resting-{}", lane.key()), resting, cx);
        let coming = self.dictate_dl.iter().find(|(k, _, _)| *k == m.key).map(|(_, got, stop)| (got.load(std::sync::atomic::Ordering::Relaxed), std::sync::Arc::clone(stop)));
        let mark = if m.maker == "Cohere" { "icons/makers/cohere.svg" } else { "icons/makers/qwen.svg" };
        let size = if m.bytes >= 1_000_000_000 { format!("{:.1} GB", m.bytes as f64 / 1e9) } else { format!("{} MB", m.bytes / 1_000_000) };
        let slot = |el: AnyElement| div().w(MODEL_SLOT_W).flex_shrink_0().flex().justify_center().child(el).into_any_element();
        let pill = |id: String, icon: &'static str, word: &'static str, kind: Press| small_pill(SharedString::from(id), icon, word, kind, false, &theme).h(px(28.)).w(MODEL_SLOT_W).px(px(8.)).justify_center();
        let (first, second): (Option<AnyElement>, AnyElement) = if let Some((got, stop)) = coming {
            let share = (got as f32 / m.bytes.max(1) as f32).clamp(0.0, 1.0);
            let bar = v_flex()
                .w_full()
                .gap(px(5.))
                .child(div().h(px(3.)).w_full().rounded_full().bg(well).child(div().h_full().rounded_full().bg(theme.primary).w(relative(share))))
                .child(div().text_size(px(11.5)).text_color(theme.muted_foreground).child(format!("{}%", (share * 100.) as u32)))
                .into_any_element();
            let stop = pill(format!("dictate-stop-{}", m.key), "icons/close.svg", t("Stop"), Press::Quiet).on_click(move |_, window, cx| {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
                swallow_click(window, cx);
            });
            (Some(bar), stop.into_any_element())
        } else if here {
            let state = if using {
                let said = |rest: bool| h_flex().h(px(28.)).gap(px(5.)).items_center().justify_center().text_size(px(12.)).text_color(if rest { theme.muted_foreground } else { theme.primary }).child(Icon::default().path("icons/check.svg").with_size(px(13.))).child(if rest { t("Chosen") } else { t("In use") }).into_any_element();
                // Post-processing's switch turned: one word goes before the
                // other comes, since at once the two would stand on each
                // other.
                same_room(said(false), said(true), (rest, rest_moving)).w_full().into_any_element()
            } else {
                pill(format!("dictate-use-{}", m.key), "icons/check.svg", t("Use"), Press::Quiet)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.lane_use(lane, m, cx);
                    }))
                    .into_any_element()
            };
            let remove = pill(format!("dictate-remove-{}", m.key), "icons/trash.svg", t("Remove"), Press::Danger).on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                // Off the main thread: it waits for a model at work, and
                // a model is a large file to delete.
                cx.spawn(async move |this, cx| {
                    let gone = cx
                        .background_spawn(async move {
                            match lane {
                                Lane::Speech => dictate::remove(m),
                                Lane::Clean => kotoba_core::clean::remove(m),
                            }
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if let Err(e) = gone {
                            this.say_error(tf("Not removed: {e}.", &[("e", &e)]), cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }));
            (Some(state), remove.into_any_element())
        } else {
            // A download that stopped short says why on its own button:
            // a line under the lanes lengthened the page at the press.
            let failed = self.dictate_dl_error.as_ref().filter(|(k, _)| *k == m.key).map(|(_, why)| SharedString::from(why.clone()));
            let get = pill(format!("dictate-get-{}", m.key), if failed.is_some() { "icons/triangle-alert.svg" } else { "icons/download.svg" }, t("Download"), Press::Quiet).when_some(failed, |d, why| d.managed_tooltip(move |window, cx| tip_wrap(why.clone(), window, cx))).on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.download_model(m, cx);
                cx.notify();
            }));
            (None, get.into_any_element())
        };
        let side: AnyElement = h_flex().gap(px(8.)).items_center().child(slot(first.unwrap_or_else(|| div().into_any_element()))).child(slot(second)).into_any_element();
        // The wash of the one in use comes and goes over a moment, over the
        // pointer's.
        let light = format!("model-{}", m.key);
        let on = using && !resting;
        let inner_r = CARD_R - px(1.);
        let ground = crate::widgets::ground(&light, on, theme.muted_foreground.opacity(if here { 0.06 } else { 0. }), theme.primary.opacity(0.07));
        h_flex()
            .id(SharedString::from(format!("dictate-row-{}", m.key)))
            .relative()
            .w_full()
            .px(px(14.))
            .py(px(8.))
            .gap(px(12.))
            .items_center()
            .when(ends.0, |d| d.rounded_t(inner_r))
            .when(ends.1, |d| d.rounded_b(inner_r))
            .bg(ground)
            .child(hover_layer(light))
            // A model that is here, and not the one in use, is taken up by
            // a click anywhere on its row.
            .when(here && !using, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.lane_use(lane, m, cx);
                }))
            })
            .child(div().size(px(30.)).flex_shrink_0().rounded(px(8.)).bg(well).flex().items_center().justify_center().child(Icon::default().path(mark).with_size(px(16.)).text_color(theme.foreground)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    // The name and its size, then what sets it apart and
                    // the languages it knows; the maker is its mark. In a
                    // narrow window the name gives way, cut at its end.
                    .child(h_flex().min_w_0().gap(px(8.)).items_baseline().child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(m.name)).child(div().flex_shrink_0().text_size(px(11.5)).text_color(theme.muted_foreground).child(size)))
                    .child(div().min_w_0().truncate().text_size(px(11.5)).text_color(theme.muted_foreground).child(format!("{} · {}", t(m.about), t(m.languages)))),
            )
            .child(div().flex_shrink_0().child(side))
            .into_any_element()
    }

    /// A sheet over the settings: smaller than the window both ways, so
    /// it reads as lying on it, with its title, a line under it, and a ×.
    /// It rises in as it fades in, and is drawn in a `gpui::leaving`, which
    /// fades it out where it was once it is shut. A press off it, the ×,
    /// and Escape in any field on it put it away (`close`); the settings
    /// beside it still answer the pointer. `aside` stands at the end of the
    /// line under the title.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn over_settings(&self, key: &'static str, serial: u32, title: &'static str, sub: Option<String>, aside: Option<AnyElement>, tools: Option<AnyElement>, body: AnyElement, close: Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let n = serial as usize;
        let shut_light = format!("{key}-close");
        let shut = div()
            .id(SharedString::from(shut_light.clone()))
            .size(px(28.))
            .flex_shrink_0()
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(theme.muted_foreground)
            .child(Icon::default().path(crate::widgets::lively(&shut_light, "icons/close.svg")).with_size(px(15.)))
            .lights(shut_light, theme.muted)
            .managed_tooltip(|window, cx| tip(t("Close (esc)"), window, cx))
            .on_click({
                let close = Rc::clone(&close);
                cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    close(this, window, cx);
                })
            });
        let undo = key == "history";
        let sheet = v_flex()
            .id(SharedString::from(format!("{key}-sheet-{n}")))
            .occlude()
            .on_click(|_, window, cx| swallow_click(window, cx))
            // A press on it is no press beside it.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .w(px(540.))
            .h(crate::kotoba::SETTINGS_H - px(72.))
            .max_w(relative(0.86))
            .max_h(relative(0.86))
            .rounded(px(18.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(float_shadow(&theme))
            .overflow_hidden()
            .capture_action({
                let close = Rc::clone(&close);
                cx.listener(move |this, _: &gpui_component::input::Escape, window, cx| {
                    close(this, window, cx);
                    cx.stop_propagation();
                })
            })
            .when(undo, |d| {
                d.capture_action(cx.listener(|this, _: &gpui_component::input::Undo, _, cx| {
                    if this.undo_in_history(cx) {
                        cx.stop_propagation();
                    }
                }))
            })
            .child(
                h_flex()
                    .flex_shrink_0()
                    .pl(px(22.))
                    .pr(px(14.))
                    .pt(px(16.))
                    .pb(px(14.))
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(v_flex().flex_1().min_w_0().gap(px(2.)).child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)).children(sub.map(|sub| h_flex().min_w_0().gap(px(4.)).items_center().child(div().min_w_0().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(sub)).children(aside))))
                    .children(tools.map(|tools| div().flex_shrink_0().mr(px(8.)).child(tools)))
                    .child(shut),
            )
            .child(body);
        press_off(div().id(SharedString::from(format!("{key}-scrim-{n}"))), cx.listener(move |this, _, window, cx| close(this, window, cx)))
            .absolute()
            .inset_0()
            .bg(theme.overlay)
            .flex()
            .items_center()
            .justify_center()
            .child(sheet.with_animation(ElementId::Name(format!("{key}-rise-{n}").into()), Animation::new(MENU_IN * 2).with_easing(ease_out_quint()), |d, t| d.mt(px(14.) * (1. - t))))
            .with_animation(ElementId::Name(format!("{key}-in-{n}").into()), Animation::new(MENU_IN * 2).with_easing(ease_out_quint()), |d, t| d.opacity(t))
            .into_any_element()
    }

    /// File, which drops the list of what can be done with a part's file:
    /// import, export, and show it in Finder.
    /// On a row it is a row's control, 28 tall; on a sheet's head, 24.
    fn file_pill(&self, part: told::Part, on_row: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let what = PickFor::File(part);
        let open = self.pick.as_ref().is_some_and(|p| p.what == what);
        let id = SharedString::from(format!("file-{}", part.file_name()));
        div()
            .relative()
            .flex_shrink_0()
            .child(
                drop_pill(id, t("File"), open, &theme)
                    .map(|d| if on_row { d.min_w(DICTATE_PILL_W) } else { d.h(px(24.)) })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        this.pick_toggle(what, cx);
                    })),
            )
            .child(self.pick_mark(what, cx))
            .into_any_element()
    }

    /// Customize, what the person tells dictation, under its card: one
    /// card of the folder the three are kept in, then the preferences, a
    /// row with File and under it a field of one size, kept as typed,
    /// which scrolls inside itself once they are longer than it, then one
    /// row of both lists, terms at the left and the words to avoid at the
    /// right, each its name, how many it has on a badge (none while it is
    /// empty), and Edit, which opens the list on a sheet. In the order
    /// they are set: where, then how, then which words.
    fn told_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(prompt) = self.clean_prompt.clone() else { return Vec::new() };
        let focus = prompt.read(cx).focus_handle(cx);
        // The field scrolls itself: a wheel on it moves the field, never the
        // page under it.
        let at = self.prefs_at.clone();
        let field = prompt.clone();
        self.scrollers.name_own(at.clone(), Rc::new(move |e: &ScrollEvent, window: &mut Window, cx: &mut App| field.update(cx, |s, cx| s.scroll_wheel(e, window, cx))));
        // The field is a control on the card: the muted shade, as the
        // others are, under its row's name.
        let file = self.file_pill(told::Part::Preferences, true, cx);
        let preferences = v_flex()
            .child(line(t("Preferences"), None, file, &theme))
            .child(
                div().px(px(14.)).pb(px(14.)).child(
                    div()
                        .id("clean-prompt")
                        .track_focus(&focus)
                        .relative()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .w_full()
                        .h(PREFERENCES_H.min(self.viewport_h - PREFERENCES_ROOM).max(PREFERENCES_LEAST))
                        .rounded(px(8.))
                        .bg(theme.muted)
                        .text_size(px(13.5))
                        .cursor_text()
                        // The textarea pads its own words by 8.
                        .px(px(4.))
                        .py(px(6.))
                        .child(Textarea::new(&prompt).appearance(false).bordered(false).h(relative(1.)))
                        .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0()),
                ),
            )
            .into_any_element();
        // Each list, half the row: its name with how many words it has,
        // and Edit, which opens it on a sheet. The number alone: the
        // list's name says what it counts.
        let badge = theme.muted_foreground.opacity(0.12);
        let half = |list: WordList, title: &'static str, n: usize, cx: &mut Context<Self>| {
            let edit = small_pill(SharedString::from(format!("{}-open", list.key())), "icons/pencil.svg", t("Edit"), Press::Quiet, false, &theme).h(px(28.)).min_w(DICTATE_PILL_W).justify_center().on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                this.open_words(list, window, cx);
            }));
            let name = h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .items_center()
                .child(div().min_w_0().truncate().text_size(px(13.)).child(title))
                .when(n > 0, |d| d.child(div().flex_shrink_0().h(px(18.)).min_w(px(18.)).px(px(6.)).flex().items_center().justify_center().rounded_full().bg(badge).text_size(px(11.)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(n.to_string())));
            h_flex().flex_1().min_w_0().min_h(px(46.)).px(px(14.)).py(px(8.)).gap(px(12.)).items_center().child(name).child(edit)
        };
        let (terms, avoided) = (self.told.terms.len(), self.told.avoid.len());
        let both = h_flex().items_stretch().child(half(WordList::Terms, t("Terms"), terms, cx)).child(half(WordList::Avoid, t("Avoid"), avoided, cx).border_l_1().border_color(theme.border)).into_any_element();
        let folder = self.folder_row(cx);
        vec![group(Some(t("Customize")), None, vec![folder, preferences, both], &theme)]
    }

    /// A list of the person's words, on a sheet over the settings: its
    /// field with Add at the top, several words at once, and the words
    /// under it as chips, each with its own ×. One comes in, and goes,
    /// opening and closing its room.
    fn render_words(&mut self, list: WordList, serial: u32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let well = if theme.mode.is_dark() { theme.sidebar } else { theme.muted };
        let (words, input) = self.words_of(list);
        let words = words.clone();
        let Some(input) = input else { return div().into_any_element() };
        let blank = input.read(cx).value().trim().is_empty();
        let key = list.key();
        if self.pick.is_none() {
            self.scrollers.name_over(&self.words_scroll);
        }
        // Add is the round + at the field's end, in the accent once there
        // is something to add, and ↩ does the same.
        let light = format!("{key}-add");
        let ready = chosen(&light, !blank);
        let plus = div()
            .id(SharedString::from(light.clone()))
            .relative()
            .flex_shrink_0()
            .size(px(28.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(mix(well, mix(theme.primary, theme.primary.opacity(0.88), lit(&light)), ready))
            .text_color(mix(theme.muted_foreground, theme.primary_foreground, ready))
            .map(|d| if blank { d.cursor_default() } else { d.cursor_pointer() })
            .managed_tooltip(|window, cx| tip(t("Add (↩)"), window, cx))
            .when(!blank, |d| {
                d.on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.add_words(list, window, cx);
                }))
            })
            .child(Icon::default().path("icons/plus.svg").with_size(px(15.)))
            .child(hover_layer(light))
            .into_any_element();
        let add = sheet_field(key, &input, None, Some(plus), &theme, window, cx);
        // The words as they are, with those on their way out where they
        // stood, and how far open each stands.
        let mut all: Vec<(String, Option<usize>, f32)> = words
            .iter()
            .enumerate()
            .map(|(ix, word)| {
                let fresh = self.words_new.iter().find(|(l, w, _)| *l == list && w == word).map(|(_, _, at)| run(*at, FOLD_ANIM).0);
                (word.clone(), Some(ix), fresh.unwrap_or(1.))
            })
            .collect();
        for (l, ix, word, at) in &self.words_leaving {
            let (t, moving) = run(*at, FOLD_ANIM);
            if *l == list && moving {
                all.insert((*ix).min(all.len()), (word.clone(), None, 1. - t));
            }
        }
        let moving = self.words_new.iter().any(|(l, _, at)| *l == list && run(*at, FOLD_ANIM).1) || self.words_leaving.iter().any(|(l, ..)| *l == list);
        let (empty_icon, empty_words, title, sub) = match list {
            WordList::Terms => ("icons/case-sensitive.svg", t("No terms yet."), t("Terms"), t("Written as saved, capitals and all.")),
            WordList::Avoid => ("icons/ban.svg", t("No words to avoid yet."), t("Avoid"), t("Never written: left out of what was heard.")),
        };
        let body = if all.is_empty() {
            empty_sheet(empty_icon, empty_words, &theme)
        } else {
            // Set in lines here, by how wide each chip is, so only the lines
            // in sight are made however long the list grows.
            let wide: Vec<f32> = all.iter().map(|(word, _, open)| self.chip_width(word, &theme, window) * open).collect();
            let gaps: Vec<f32> = all.iter().map(|(_, _, open)| CHIP_GAP * open).collect();
            let sheet = 540f32.min(f32::from(window.viewport_size().width) * 0.86) - 2.;
            let lines = lines_of(&wide, &gaps, sheet - 2. * SHEET_X);
            let scroll = self.words_scroll.clone();
            let rows = crate::scroll::rows_in_sight(&scroll, SHEET_X, CHIP_H + CHIP_GAP, CHIP_GAP, lines.len(), |line| {
                h_flex()
                    .h(px(CHIP_H))
                    .flex_shrink_0()
                    .children(lines[line].clone().map(|i| {
                        let (word, ix, open) = &all[i];
                        self.chip(list, word, *ix, *open, wide[i], &theme, cx).mr(px(gaps[i]))
                    }))
                    .into_any_element()
            });
            v_flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(v_flex().id(SharedString::from(format!("{key}-list-{serial}"))).flex_1().min_h_0().overflow_y_scroll().track_scroll(&scroll).child(div().flex_shrink_0().px(px(SHEET_X)).py(px(SHEET_X)).child(rows)))
                .vertical_scrollbar(&scroll)
                .when(moving, |d| d.child(next_frame()))
                .into_any_element()
        };
        // At the sheet's foot: the whole list copied as one line, and the
        // whole list deleted, which asks first, in the same place.
        let n = words.len();
        let confirming = self.words_confirm == Some(list);
        let copy_key: SharedString = format!("{key}-copy-all").into();
        let copied = self.copied.as_ref() == Some(&copy_key);
        let all_words = words.join(", ");
        let ask = match list {
            WordList::Terms => count(n, "Delete {n} term?", "Delete all {n} terms?"),
            WordList::Avoid => count(n, "Delete {n} word?", "Delete all {n} words?"),
        };
        let foot_pill = |id: &'static str, icon: &'static str, label: &'static str, kind: Press, off: bool| small_pill(SharedString::from(format!("{key}-{id}")), icon, label, kind, off, &theme).h(px(28.)).px(px(12.));
        // The question takes the buttons' place and gives it back, the one
        // gone before the other comes.
        let (asked, asking) = self.motion.there(&format!("{key}-ask"), confirming, cx);
        let foot = if asked >= 0.5 {
            h_flex()
                .flex_1()
                .gap(px(8.))
                .items_center()
                .opacity(2. * asked - 1.)
                .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).child(ask))
                .child(foot_pill("delete-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false).when(confirming, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.words_confirm = None;
                        cx.notify();
                    }))
                }))
                .child(foot_pill("delete-yes", "icons/trash.svg", t("Delete"), Press::Danger, false).when(confirming, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.delete_words(list, cx);
                    }))
                }))
        } else {
            h_flex()
                .flex_1()
                .gap(px(8.))
                .items_center()
                .justify_end()
                .opacity(1. - 2. * asked)
                .child(foot_pill("copy-all", if copied { "icons/check.svg" } else { "icons/copy.svg" }, if copied { t("Copied") } else { t("Copy All") }, Press::Quiet, n == 0).w(COPY_W).justify_center().when(n > 0, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.copy_text(copy_key.clone(), all_words.clone(), cx);
                    }))
                }))
                .child(foot_pill("delete-all", "icons/trash.svg", t("Delete All"), Press::Danger, n == 0).when(n > 0 && !confirming, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.words_confirm = Some(list);
                        cx.notify();
                    }))
                }))
        };
        let foot = foot.when(asking, |d| d.child(next_frame()));
        let foot = h_flex().flex_shrink_0().h(px(52.)).px(px(16.)).items_center().border_t_1().border_color(theme.border).child(foot);
        let body = v_flex().flex_1().min_h_0().child(add).child(body).child(foot).into_any_element();
        let tools = Some(self.file_pill(list.part(), false, cx));
        self.over_settings(key, serial, title, Some(sub.to_string()), None, tools, body, Rc::new(|this: &mut Self, window, cx| this.close_words(window, cx)), cx)
    }

    /// How wide a word's chip is, kept once it was measured: a list is set
    /// in lines at every draw.
    fn chip_width(&self, word: &str, theme: &gpui_component::Theme, window: &Window) -> f32 {
        if let Some(w) = self.chip_widths.borrow().get(word) {
            return *w;
        }
        let run = TextRun { len: word.len(), font: font(theme.font_family.clone()), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let words = f32::from(window.text_system().shape_line(SharedString::from(word.to_string()), px(13.5), &[run], None).width).ceil().min(CHIP_WORDS);
        let w = words + 11. + 4. + 22. + 4.;
        self.chip_widths.borrow_mut().insert(word.to_string(), w);
        w
    }

    /// A word on its chip, `open` of its width in sight: it is uncovered,
    /// and covered, from its end.
    #[allow(clippy::too_many_arguments)]
    fn chip(&self, list: WordList, word: &str, ix: Option<usize>, open: f32, wide: f32, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Div {
        let well = if theme.mode.is_dark() { theme.sidebar } else { theme.muted };
        let id = format!("{}-x-{word}", list.key());
        let over = lit(&id);
        let chip = h_flex()
            .flex_shrink_0()
            .h(px(CHIP_H))
            .pl(px(11.))
            .pr(px(4.))
            .gap(px(4.))
            .items_center()
            .rounded(px(8.))
            .bg(well)
            .child(div().max_w(px(CHIP_WORDS)).truncate().text_size(px(13.5)).child(word.to_string()))
            .child(
                div()
                    .id(SharedString::from(id.clone()))
                    .size(px(22.))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(mix(theme.muted_foreground, theme.foreground, over))
                    .lights(id, theme.foreground.opacity(0.08))
                    .managed_tooltip(|window, cx| tip(t("Remove"), window, cx))
                    .when_some(ix, |d, ix| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            this.remove_word(list, ix, cx);
                        }))
                    })
                    .child(Icon::new(IconName::Close).with_size(px(12.))),
            );
        h_flex().flex_shrink_0().when(open < 1., |d| d.w(px(wide)).overflow_hidden().opacity(open)).child(chip)
    }
}

/// A chip's height, the room between two and the widest its words grow;
/// and a sheet's margin.
const CHIP_H: f32 = 30.;
const CHIP_GAP: f32 = 8.;
const CHIP_WORDS: f32 = 220.;
const SHEET_X: f32 = 16.;

/// Things `wide`, each with a gap after it, set in lines of `room`: which
/// stand on each.
fn lines_of(wide: &[f32], gaps: &[f32], room: f32) -> Vec<std::ops::Range<usize>> {
    let (mut lines, mut from, mut x) = (Vec::new(), 0, 0.);
    for (ix, w) in wide.iter().enumerate() {
        if x + w > room && ix > from {
            lines.push(from..ix);
            (from, x) = (ix, 0.);
        }
        x += w + gaps[ix];
    }
    if from < wide.len() {
        lines.push(from..wide.len());
    }
    lines
}

/// A sheet with nothing on it: a mark on a plate and a line, in the middle.
pub(crate) fn empty_sheet(icon: &'static str, words: &'static str, theme: &gpui_component::Theme) -> AnyElement {
    let well = if theme.mode.is_dark() { theme.sidebar } else { theme.muted };
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .pb(px(24.))
        .child(div().size(px(44.)).rounded_full().bg(well).flex().items_center().justify_center().child(Icon::default().path(icon).with_size(px(20.)).text_color(theme.muted_foreground)))
        .child(div().text_size(px(13.5)).text_color(theme.muted_foreground).child(words))
        .into_any_element()
}

/// The field at a sheet's head, for new words or for a search. What is
/// typed and what is kept are told apart by their grounds: the field is on
/// a band of its own, the card's shade with a hairline under it, its edge
/// in the accent while it has the keys; what is kept is on the sheet under
/// it. `end` stands at the field's end.
pub(crate) fn sheet_field(key: &str, input: &Entity<InputState>, icon: Option<&'static str>, end: Option<AnyElement>, theme: &gpui_component::Theme, window: &Window, cx: &App) -> AnyElement {
    let focus = input.read(cx).focus_handle(cx);
    let light = format!("{key}-field");
    let typing = chosen(&light, focus.is_focused(window));
    let field = h_flex()
        .id(SharedString::from(light.clone()))
        .relative()
        .track_focus(&focus)
        .flex_1()
        .min_w_0()
        .h(px(40.))
        // The input pads its own words by 8.
        .pl(px(if icon.is_some() { 12. } else { 4. }))
        .pr(px(6.))
        .gap(px(if icon.is_some() { 0. } else { 8. }))
        .items_center()
        .rounded(px(10.))
        .bg(gpui_component::input::ground(theme))
        .border_1()
        .border_color(theme.primary.opacity(typing))
        .text_size(px(13.5))
        .child(hover_layer(light))
        .children(icon.map(|icon| Icon::default().path(icon).with_size(px(15.)).flex_shrink_0().text_color(theme.muted_foreground)))
        // The text's pointer over the words' room alone: over what stands
        // at the end, its own.
        .child(div().flex_1().min_w_0().cursor_text().child(Input::new(input).appearance(false).bordered(false)))
        .children(end);
    h_flex().flex_shrink_0().px(px(SHEET_X)).py(px(14.)).bg(card_ground(theme)).border_b_1().border_color(theme.border).child(field).into_any_element()
}

/// A group of the settings: its name over it, with what stands at the
/// name's right (`aside`), and its rows on one card.
fn group(title: Option<&'static str>, aside: Option<AnyElement>, rows: Vec<AnyElement>, theme: &gpui_component::Theme) -> AnyElement {
    v_flex().gap(px(6.)).when(title.is_some() || aside.is_some(), |d| d.child(group_head(title.map(|t| div().child(t).into_any_element()), aside, theme))).child(card(rows, theme)).into_any_element()
}

/// A group's name, small and quiet, and what stands at its right, each
/// in line with the rows' names and controls under it.
fn group_head(title: Option<AnyElement>, aside: Option<AnyElement>, theme: &gpui_component::Theme) -> Div {
    h_flex()
        .min_h(px(20.))
        .px(px(14.))
        .gap(px(12.))
        .items_center()
        .justify_between()
        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).children(title))
        .children(aside)
}

/// The ground of a group: a card a shade off the page, with a hairline
/// between its rows. A row that paints its own ground rounds it where it
/// meets the card's corners (`CARD_R`): a clip in gpui is a rectangle.
fn card(rows: Vec<AnyElement>, theme: &gpui_component::Theme) -> Div {
    v_flex()
        .w_full()
        .rounded(CARD_R)
        .border_1()
        .border_color(theme.border)
        .bg(card_ground(theme))
        .children(rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |d| d.border_t_1().border_color(theme.border)).child(row)))
}

const CARD_R: Pixels = px(12.);

fn card_ground(theme: &gpui_component::Theme) -> Hsla {
    if theme.mode.is_dark() {
        theme.sidebar
    } else {
        theme.muted.opacity(0.4)
    }
}

/// A row of a card: its name, and under it a line where the name does
/// not say it all; its control at the right.
fn line(title: &'static str, detail: Option<AnyElement>, control: AnyElement, theme: &gpui_component::Theme) -> AnyElement {
    h_flex()
        .min_h(px(46.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(16.))
        .items_center()
        .child(v_flex().flex_1().min_w_0().gap(px(1.)).child(div().text_size(px(13.)).child(title)).children(detail.map(|d| div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).child(d))))
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

/// How long a note beside a row's name stands before it goes, and how long
/// it takes to come and go.
pub const UPDATE_NOTE_FOR: Duration = Duration::from_secs(6);
const NOTE_FADE: Duration = Duration::from_millis(400);

/// A row whose name has a passing note beside it, on the name's own line,
/// in room the row has in every state: the row is one height with the
/// note or without it.
fn line_noted(title: &'static str, note: Option<AnyElement>, control: AnyElement, theme: &gpui_component::Theme) -> AnyElement {
    h_flex()
        .min_h(px(46.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(16.))
        .items_center()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(10.))
                .items_baseline()
                .child(div().flex_shrink_0().text_size(px(13.)).child(title))
                .children(note.map(|n| div().min_w_0().flex().text_size(px(11.5)).text_color(theme.muted_foreground).child(n))),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

/// Where a note a press left is in its time (`passing`): not drawn yet,
/// drawn since an instant, or fading out since one. `New` again at each
/// new saying.
#[derive(Clone, Copy, Default)]
pub(crate) enum Said {
    #[default]
    New,
    Since(Instant),
    Going(Instant),
}

/// A note a press left, fading in where it stands as it is first drawn,
/// standing `UPDATE_NOTE_FOR`, then fading out over `NOTE_FADE` from the
/// first frame after that; none once it has gone. A frame is asked for at
/// each end, since nothing else moves then. The fade's box gives way as
/// the note does, or a long note ran on under the button uncut. The fade
/// out is timed from the frame that starts it: the system wakes a timer
/// of six seconds up to a tenth of its wait late, to gather wakeups, and
/// a fade timed from the note's first drawing was cut to a frame or two.
fn passing(id: &str, note: impl IntoElement, said: &Cell<Said>, cx: &mut Context<Kotoba>) -> Option<AnyElement> {
    fn wake(wait: Duration, cx: &mut Context<Kotoba>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }
    let now = Instant::now();
    let out = match said.get() {
        Said::New => {
            said.set(Said::Since(now));
            wake(UPDATE_NOTE_FOR, cx);
            false
        }
        Said::Since(t) if now.duration_since(t) < UPDATE_NOTE_FOR => false,
        Said::Since(_) => {
            said.set(Said::Going(now));
            wake(NOTE_FADE, cx);
            true
        }
        Said::Going(t) if now.duration_since(t) < NOTE_FADE => true,
        Said::Going(_) => return None,
    };
    let key = ElementId::Name(format!("{id}-{}", if out { "out" } else { "in" }).into());
    Some(div().min_w_0().child(note).with_animation(key, Animation::new(NOTE_FADE).with_easing(ease_out_quint()), move |d, t| d.opacity(if out { 1. - t } else { t })).into_any_element())
}

/// A sentence with things that are not words in it (links), in the
/// language in use: `{name}` in the translated sentence is where each
/// goes, so each language puts them where its order wants them.
fn weave(sentence: &str, mut things: Vec<(&str, AnyElement)>, row: Div) -> Div {
    let mut row = row;
    let mut rest = sentence;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
        if open > 0 {
            row = row.child(rest[..open].to_string());
        }
        let name = &rest[open + 1..close];
        if let Some(i) = things.iter().position(|(n, _)| *n == name) {
            row = row.child(things.remove(i).1);
        }
        rest = &rest[close + 1..];
    }
    if !rest.is_empty() {
        row = row.child(rest.to_string());
    }
    row
}

#[cfg(test)]
mod tests {
    use super::lines_of;

    #[test]
    fn chips_are_set_in_lines() {
        assert_eq!(lines_of(&[40., 40., 40.], &[8.; 3], 90.), [0..2, 2..3]);
        // One wider than a line has one of its own.
        assert_eq!(lines_of(&[40., 200., 40.], &[8.; 3], 90.), [0..1, 1..2, 2..3]);
        assert!(lines_of(&[], &[], 90.).is_empty());
    }
}

/// Where `now` and `then` differ, as one edit: the byte range of `now` to
/// replace and what goes there, found from both ends on characters'
/// starts (Onyx's `editor::one_edit`).
fn one_edit<'a>(now: &str, then: &'a str) -> (std::ops::Range<usize>, &'a str) {
    let head = now.char_indices().zip(then.chars()).take_while(|((_, a), b)| a == b).last().map_or(0, |((i, a), _)| i + a.len_utf8());
    let room = now.len().min(then.len()) - head;
    let tail = now[head..]
        .chars()
        .rev()
        .zip(then[head..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |sum, n| {
            *sum += n;
            Some(*sum)
        })
        .take_while(|sum| *sum <= room)
        .last()
        .unwrap_or(0);
    (head..now.len() - tail, &then[head..then.len() - tail])
}

#[cfg(test)]
mod one_edit_tests {
    use super::one_edit;

    #[test]
    fn the_stretch_that_differs() {
        assert_eq!(one_edit("abcdef", "abXYef"), (2..4, "XY"));
        assert_eq!(one_edit("ab", "abc"), (2..2, "c"));
        assert_eq!(one_edit("aaa", "aa"), (2..3, ""));
        assert_eq!(one_edit("说中文", "说英文"), (3..6, "英"));
        assert_eq!(one_edit("", "new"), (0..0, "new"));
    }
}
