//! The settings' lists: fields whose lists drop down (`settings_pick_h`,
//! `render_pick`), the menu of what can be done with a file, More's kinds
//! of key with their keys beside them, and the window's drag. A switch, a
//! choice and whatever comes and goes are `widgets::Motion`'s.
//!
//! While a list is open the keyboard is its own (`pick_struck`): the
//! arrows, Home and End go along it, a letter goes to the next that begins
//! with it, Return or Space takes the one lit and Escape puts it away. On
//! More's, → goes into the keys beside a kind and ← back. No key reaches
//! what is under it but a shortcut, which puts it away and does what it
//! does.

use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};
use kotoba_core::dictate;

use crate::kotoba::{KeyGroup, Kotoba, PickFor, PickMenu, PickRow, Trigger};
use crate::widgets::{chosen, dictate_key_signs, float_shadow_at, hover_layer, key_combo, lift, lit, mix, next_frame, press_off, run, swallow_click, Flyout, Lights as _, MENU_IN};

/// A list's rows: a choice's height, a thing to do's, a kind of key's, and
/// the room a line between two groups takes.
const CHOICE_H: f32 = 33.;
const MENU_H: f32 = 30.;
const RULE_H: f32 = 7.;
const ROW_GAP: f32 = 2.;
/// The room round a list's rows, in its card.
const CARD_P: f32 = 5.;
/// The F keys stand four to a row.
const F_ACROSS: usize = 4;

/// What a key does in a list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Struck {
    /// The keys are on this row now.
    To(usize),
    Take(usize),
    Away,
    /// Nothing, and what is under the list does not have it either.
    None,
    /// A shortcut: the list goes, and the key does what it does.
    Past,
}

/// What a key does among a list's rows, by their words, `on` being the one
/// the keys are on, with so many to a line.
fn by_key(words: &[String], on: Option<usize>, across: usize, key: &Keystroke) -> Struck {
    let m = &key.modifiers;
    if m.platform || m.control || m.alt || m.function || dictate::f_key(&key.key).is_some() {
        return Struck::Past;
    }
    if key.key == "escape" {
        return Struck::Away;
    }
    let Some(last) = words.len().checked_sub(1) else { return Struck::None };
    match key.key.as_str() {
        "down" => Struck::To(on.map_or(0, |at| if at + across <= last { at + across } else { at % across })),
        "up" => Struck::To(on.map_or(last, |at| if at >= across { at - across } else { (at..=last).step_by(across).last().unwrap_or(at) })),
        "right" if across > 1 => Struck::To(on.map_or(0, |at| (at + 1).min(last))),
        "left" if across > 1 => Struck::To(on.map_or(0, |at| at.saturating_sub(1))),
        "tab" => by_key(words, on, across, &Keystroke { key: if m.shift { "up" } else { "down" }.into(), ..Default::default() }),
        "home" | "pageup" => Struck::To(0),
        "end" | "pagedown" => Struck::To(last),
        "enter" | "space" => on.map_or(Struck::None, Struck::Take),
        _ => {
            let typed = key.key_char.as_deref().unwrap_or(&key.key).to_lowercase();
            let begins = |ix: &usize| typed.chars().count() == 1 && words[*ix].to_lowercase().starts_with(&typed);
            (0..words.len()).filter(|ix| on.is_some_and(|at| *ix > at)).chain(0..words.len()).find(begins).map_or(Struck::None, Struck::To)
        }
    }
}

/// The keys of a kind, as the settings keep them.
fn group_keys(group: KeyGroup) -> Vec<String> {
    match group {
        KeyGroup::F => (1..=dictate::F_KEYS).map(|n| format!("f{n}")).collect(),
        _ => dictate::TAPS.iter().filter(|t| t.pair() == (group == KeyGroup::Two)).map(|t| format!("{}{}", dictate::TAP_PREFIX, t.key)).collect(),
    }
}

/// How wide and tall the card of a kind's keys is.
fn group_size(group: KeyGroup) -> (f32, f32) {
    let around = 2. * CARD_P + 2.;
    let n = group_keys(group).len() as f32;
    match group {
        KeyGroup::F => {
            let lines = (n / F_ACROSS as f32).ceil();
            (F_ACROSS as f32 * 47. + (F_ACROSS as f32 - 1.) * ROW_GAP + around, lines * (30. + ROW_GAP) + RULE_H + around)
        }
        _ => (168., n * 30. + (n - 1.) * ROW_GAP + around),
    }
}

/// A language's flag, drawn as a picture, so it keeps its colors.
fn picture(flag: &'static str) -> Img {
    img(flag).w(px(17.)).h(px(12.)).flex_shrink_0()
}

/// How much of a list shows in `most`: all of it, or as many rows as are
/// whole, since one cut in two at the foot reads as a fault. Each row says
/// how tall it is with the gap before it.
fn whole_rows(rows: &[f32], most: f32) -> f32 {
    let mut down = 0.;
    for h in rows {
        if down + h > most {
            break;
        }
        down += h;
    }
    down
}

impl Kotoba {
    /// A field that opens a list, the controls' width: the choice in the
    /// middle among buttons whose words are, the mark of a list at its
    /// right, that tall to stand level with a pill beside it.
    pub fn settings_pick_h(&self, what: PickFor, id: &'static str, icon: Option<&'static str>, label: String, h: Pixels, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let open = self.pick.as_ref().is_some_and(|p| p.what == what);
        let light = format!("field-{id}");
        let ground = mix(theme.muted, theme.muted_foreground.opacity(0.16), lit(&light).max(chosen(&light, open)));
        div()
            .relative()
            .w_full()
            .child(
                h_flex()
                    .id(SharedString::from(format!("{id}-trigger")))
                    .relative()
                    .h(h)
                    .px(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(8.))
                    .bg(ground)
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .child(hover_layer(light))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        this.pick_toggle(what, cx);
                    }))
                    .child(
                        // As far from both ends as the list's mark is from
                        // its own, so the words sit in the middle.
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .px(px(18.))
                            .gap(px(7.))
                            .items_center()
                            .justify_center()
                            .children(icon.map(|icon| if icon.starts_with("icons/flags/") { picture(icon).into_any_element() } else { Icon::default().path(icon).with_size(px(14.)).text_color(theme.muted_foreground).into_any_element() }))
                            .child(div().min_w_0().truncate().child(label)),
                    )
                    .child(div().absolute().right(px(10.)).top_0().bottom_0().flex().items_center().child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(13.)).text_color(theme.muted_foreground))),
            )
            .child(self.pick_mark(what, cx))
            .into_any_element()
    }

    /// Laid over whatever opens a list, it keeps where that is drawn.
    pub fn pick_mark(&self, what: PickFor, cx: &Context<Self>) -> impl IntoElement {
        let at = self.pill_at.clone();
        let entity = cx.entity().downgrade();
        div().absolute().inset_0().child(
            canvas(
                // What opens a list moves as what is beside it changes,
                // and its list is drawn where it was a frame ago: a move
                // asks for one more draw.
                move |b, _, cx| {
                    if at.borrow_mut().insert(what, b) != Some(b) {
                        if let Some(e) = entity.upgrade() {
                            cx.defer(move |cx| {
                                e.update(cx, |this, cx| {
                                    if this.pick.is_some() {
                                        cx.notify();
                                    }
                                })
                            });
                        }
                    }
                },
                |_, _, _, _| {},
            )
            // Over the field: with no place given it stood after it, a
            // field's height lower.
            .absolute()
            .inset_0(),
        )
    }

    /// A press on a field with a list: the list opens, or, open, closes.
    pub fn pick_toggle(&mut self, what: PickFor, cx: &mut Context<Self>) {
        if self.pick.as_ref().is_some_and(|p| p.what == what) {
            return self.close_pick(cx);
        }
        let (rows, current) = self.pick_rows(what);
        let by = self.pill_at.borrow().get(&what).copied().unwrap_or_default();
        if rows.is_empty() {
            return;
        }
        // One plugged in since the window came is in the list once read.
        if what == PickFor::Mic {
            self.read_mics(cx);
        }
        self.pick_serial += 1;
        self.key_group = None;
        (self.pick_on, self.group_on) = (None, None);
        self.flyout = Flyout::away();
        self.pick_scroll = ScrollHandle::new();
        let keyed = |p: &PickRow| p.key == current;
        self.pick = Some(PickMenu { what, on: rows.iter().position(keyed), rows: Rc::new(rows), current, by, serial: self.pick_serial, born: Default::default() });
        // The keys, before anything under the list has them.
        let (this, home) = (cx.weak_entity(), self.window);
        self.pick_keys = Some(cx.intercept_keystrokes(move |e, window, cx| {
            if home.is_some_and(|h| h.window_id() != window.window_handle().window_id()) {
                return;
            }
            if this.update(cx, |this, cx| this.pick_struck(&e.keystroke, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
        cx.notify();
    }

    /// A key pressed while a list is open. False for one that is not the
    /// list's: a shortcut of the app's.
    pub fn pick_struck(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.pick.clone() else { return false };
        // Escape stops a dictation before anything else it does.
        if key.key == "escape" && self.dictating() {
            return false;
        }
        let keys = menu.keys();
        // In the keys beside a kind.
        if let (true, Some(group), Some(on)) = (keys, self.key_group, self.group_on) {
            let all = group_keys(group);
            let across = if group == KeyGroup::F { F_ACROSS } else { 1 };
            if key.key == "left" && on % across == 0 {
                self.group_on = None;
                cx.notify();
                return true;
            }
            match by_key(&vec![String::new(); all.len()], Some(on), across, key) {
                Struck::To(ix) => self.group_on = Some(ix),
                Struck::Take(ix) => self.pick_chosen(menu.what, &all[ix], cx),
                Struck::Away => self.close_pick(cx),
                Struck::None => {}
                Struck::Past => {
                    self.close_pick(cx);
                    return false;
                }
            }
            cx.notify();
            return true;
        }
        if keys && matches!(key.key.as_str(), "right" | "enter" | "space") {
            if let Some(group) = self.pick_on.and_then(|ix| KeyGroup::ALL.get(ix).copied()) {
                self.key_group = Some(group);
                self.group_on = Some(group_keys(group).iter().position(|k| *k == menu.current).unwrap_or(0));
            }
            cx.notify();
            return true;
        }
        let words: Vec<String> = menu.rows.iter().map(|r| r.name.clone()).collect();
        match by_key(&words, self.pick_on.or(menu.on), 1, key) {
            Struck::To(ix) => {
                self.pick_on = Some(ix);
                if keys {
                    self.key_group = KeyGroup::ALL.get(ix).copied();
                }
                // The lines between groups are rows of the scroller too.
                let rules = menu.rows.iter().take(ix + 1).skip(1).filter(|r| r.rule).count();
                self.pick_scroll.scroll_to_item(ix + rules);
            }
            Struck::Take(ix) => self.pick_chosen(menu.what, &menu.rows[ix].key.clone(), cx),
            Struck::Away => self.close_pick(cx),
            Struck::None => {}
            Struck::Past => {
                self.close_pick(cx);
                return false;
            }
        }
        cx.notify();
        true
    }

    /// A kind on More's list pointed at or pressed: its keys show beside it.
    pub fn open_key_group(&mut self, group: KeyGroup, cx: &mut Context<Self>) {
        if self.key_group == Some(group) {
            return;
        }
        self.key_group = Some(group);
        self.group_on = None;
        cx.notify();
    }

    /// The open list's choices read again, when it is `what`'s: what it
    /// offers changed while it was open.
    pub fn refresh_pick(&mut self, what: PickFor) {
        if self.pick.as_ref().is_some_and(|p| p.what == what) {
            let (rows, current) = self.pick_rows(what);
            self.pick_on = None;
            if let Some(p) = self.pick.as_mut() {
                p.on = rows.iter().position(|r| r.key == current);
                p.rows = Rc::new(rows);
                p.current = current;
            }
        }
    }

    /// The list is put away: it fades where it was.
    pub fn close_pick(&mut self, cx: &mut Context<Self>) {
        self.pick = None;
        self.pick_keys = None;
        self.key_group = None;
        cx.notify();
    }

    /// A choice pressed on a list. The one already set changes nothing.
    fn pick_chosen(&mut self, what: PickFor, key: &str, cx: &mut Context<Self>) {
        let same = self.pick.as_ref().is_some_and(|p| p.current == key);
        self.close_pick(cx);
        if same {
            return;
        }
        match what {
            PickFor::DictateKey => self.set_key(Trigger::Dictate, key.to_string(), cx),
            PickFor::ControlKey => self.set_key(Trigger::Control, key.to_string(), cx),
            PickFor::DictateKeep => self.set_dictate_keep(key, cx),
            PickFor::Mic => self.set_mic(key, cx),
            PickFor::Language => self.set_language(key, cx),
            PickFor::File(part) => self.file_action(part, key, cx),
            PickFor::Folder => self.set_folder(key, cx),
        }
    }

    /// The choices of a list as they stand now, and the one that is set.
    fn pick_rows(&self, what: PickFor) -> (Vec<PickRow>, String) {
        use kotoba_core::dictate;
        match what {
            // The kinds of key, each opening its keys beside it
            // (`render_key_group`). What the Mac does with Fn, or with F1
            // to F12, is said under the key's row once it is chosen.
            PickFor::DictateKey | PickFor::ControlKey => {
                let rows = KeyGroup::ALL.iter().map(|g| PickRow { key: g.key().to_string(), name: g.name().to_string(), rule: false, icon: "", flag: "" }).collect();
                (rows, if what == PickFor::ControlKey { self.cfg.app.control_key.clone() } else { self.cfg.app.dictate_key.clone() })
            }
            // The system's, then each language by its flag and letters.
            PickFor::Language => {
                let system = PickRow { key: "system".into(), name: crate::i18n::t("System").into(), rule: false, icon: "", flag: "" };
                let rows = std::iter::once(system).chain(crate::i18n::CHOICES.iter().enumerate().map(|(ix, (code, flag, letters))| PickRow { key: code.to_string(), name: letters.to_string(), rule: ix == 0, icon: "", flag })).collect();
                (rows, self.cfg.app.language.clone())
            }
            // The system's, by the name of the one it has, then under a
            // line each the Mac has.
            PickFor::Mic => {
                let system = PickRow { key: "system".into(), name: match &self.system_mic {
                    Some(name) => crate::i18n::tf("System ({name})", &[("name", name)]),
                    None => crate::i18n::t("System").to_string(),
                }, rule: false, icon: "", flag: "" };
                let rows = std::iter::once(system).chain(self.mics.iter().enumerate().map(|(ix, m)| PickRow { key: m.id.clone(), name: m.name.clone(), rule: ix == 0, icon: "", flag: "" })).collect();
                let current = if self.cfg.app.dictate_mic.is_empty() { "system".to_string() } else { self.cfg.app.dictate_mic.clone() };
                (rows, current)
            }
            // What is copied in and out, then the file in Finder.
            PickFor::File(_) => {
                let row = |key: &str, icon: &'static str, name: &str, rule: bool| PickRow { key: key.into(), name: name.into(), rule, icon, flag: "" };
                let rows = vec![
                    row("import", "icons/file-import.svg", crate::i18n::t("Import…"), false),
                    row("export", "icons/file-export.svg", crate::i18n::t("Export…"), false),
                    row("reveal", "icons/folder-open.svg", crate::i18n::t("Show in Finder"), true),
                ];
                (rows, String::new())
            }
            // Kotoba's own folder, the one chosen last, then another.
            PickFor::Folder => {
                let app = &self.cfg.app;
                let mut rows = vec![PickRow { key: "default".into(), name: crate::i18n::t("Default").into(), rule: false, icon: "", flag: "" }];
                let last = app.writing_folder_last.trim();
                if !last.is_empty() {
                    let path = kotoba_core::paths::expand_tilde(last);
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| last.to_string());
                    rows.push(PickRow { key: last.to_string(), name, rule: false, icon: "", flag: "" });
                }
                rows.push(PickRow { key: "choose".into(), name: crate::i18n::t("Choose Folder…").into(), rule: true, icon: "", flag: "" });
                let current = if app.writing_folder.trim().is_empty() { "default".to_string() } else { app.writing_folder.trim().to_string() };
                (rows, current)
            }
            // Not saving, then the times, then always.
            PickFor::DictateKeep => {
                let rows = dictate::KEEPS.iter().enumerate().map(|(ix, k)| PickRow { key: k.0.to_string(), name: crate::i18n::t(k.1).to_string(), rule: ix == 1, icon: "", flag: "" }).collect();
                (rows, dictate::keep(&self.cfg.app.dictate_keep).0.to_string())
            }
        }
    }

    /// The list that is open, hanging off its field: up from one low in the
    /// window, down from one high in it, its edge on the field's nearer the
    /// window's side. It comes in over a moment, rising into place, and is
    /// drawn in a `gpui::leaving`, which fades it where it was once it is
    /// shut.
    pub fn render_pick(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut menu = self.pick.clone()?;
        // Where its field is now, not where it was when the list opened.
        menu.by = self.pill_at.borrow().get(&menu.what).copied().unwrap_or(menu.by);
        self.scrollers.name_over(&self.pick_scroll);
        let theme = cx.theme().clone();
        let view = window.viewport_size();
        let up = menu.by.center().y > view.height * 0.5;
        let gap = px(6.);
        let born = menu.born.get().unwrap_or_else(|| {
            let now = Instant::now();
            menu.born.set(Some(now));
            now
        });
        let (t, moving) = run(born, MENU_IN);
        let (solid, shadow) = lift(t);
        // Where it rests: its foot over the field, or its head under it.
        let rest = if up { view.height - menu.by.top() + gap } else { menu.by.bottom() + gap };
        let off = px(6.) * (1. - t);
        let room = if up { menu.by.top() - gap - px(12.) } else { view.height - menu.by.bottom() - gap - px(12.) };
        let doing = menu.rows.iter().any(|r| !r.icon.is_empty());
        let card = if doing { self.menu_card(&menu, window, cx) } else { self.choices_card(&menu, room, view, cx) };
        let card = card
            .absolute()
            .occlude()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(float_shadow_at(&theme, shadow))
            .opacity(solid)
            .map(|d| if up { d.bottom(rest - off) } else { d.top(rest - off) })
            .when(moving, |d| d.child(next_frame()));
        let beside = if menu.keys() { self.render_key_group(&menu, view, solid, cx) } else { None };
        // A press off the card, on what opened it too, puts it away and
        // goes no further.
        let sheet = press_off(div().id("pick-sheet").absolute().inset_0(), cx.listener(|this, _, _, cx| this.close_pick(cx)));
        Some(div().absolute().inset_0().child(sheet).child(card).children(beside).into_any_element())
    }

    /// The wash of a list's row, under the pointer or with the keys on it.
    fn row_wash(theme: &gpui_component::Theme) -> Hsla {
        // The dark palette's own hover is a shade off the card and cannot
        // be seen on it: a wash of the ink.
        if theme.mode.is_dark() { theme.foreground.opacity(0.11) } else { theme.list_hover }
    }

    /// The line between two groups of a list. The dark palette's border is a
    /// shade off the card and cannot be seen on it: a line of the ink, as a
    /// hover is.
    fn rule_ink(theme: &gpui_component::Theme) -> Hsla {
        if theme.mode.is_dark() { theme.foreground.opacity(0.14) } else { theme.border }
    }

    /// A list of choices, the one set ticked, or More's kinds of key, each
    /// with the key in use at the right of its own.
    fn choices_card(&self, menu: &PickMenu, room: Pixels, view: Size<Pixels>, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let keys = menu.keys();
        let what = menu.what;
        let right = menu.by.left() + px(240.) > view.width - px(8.);
        let wash = Self::row_wash(&theme);
        let held = if theme.mode.is_dark() { theme.foreground.opacity(0.06) } else { theme.muted };
        let row_h = if keys { MENU_H } else { CHOICE_H };
        let mut tall: Vec<f32> = Vec::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (ix, PickRow { key, name, rule, flag, .. }) in menu.rows.iter().enumerate() {
            let gap = if ix > 0 { ROW_GAP } else { 0. };
            let light = format!("pick-{}-{ix}", menu.serial);
            let on = self.pick_on == Some(ix) && self.group_on.is_none();
            if let Some(group) = keys.then(|| KeyGroup::ALL[ix]) {
                let open = self.key_group == Some(group);
                let at = self.key_group_at.clone();
                let quiet = theme.muted_foreground;
                tall.push(row_h + gap);
                rows.push(
                    h_flex()
                        .id(("pick-row", ix))
                        .relative()
                        .flex_shrink_0()
                        .h(px(row_h))
                        .px(px(10.))
                        .gap(px(10.))
                        .items_center()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .lights_or(light, open || on, wash, wash)
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if *over {
                                this.pick_on = None;
                                this.open_key_group(group, cx);
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_key_group(group, cx)))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(name.clone()))
                        .child(div().flex_1())
                        .when(KeyGroup::of(&menu.current) == Some(group), |d| d.child(key_combo(&dictate_key_signs(&menu.current), quiet).text_size(px(13.)).text_color(quiet)))
                        .child(Icon::default().path("icons/chevron-right.svg").with_size(px(12.)).text_color(quiet))
                        .child(
                            canvas(
                                move |b, _, _| {
                                    at.borrow_mut().insert(group, b);
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .into_any_element(),
                );
                continue;
            }
            let active = *key == menu.current && !key.is_empty();
            if *rule && ix > 0 {
                tall.push(RULE_H + ROW_GAP);
                rows.push(div().flex_shrink_0().h(px(1.)).mx(px(6.)).my(px((RULE_H - 1.) / 2.)).bg(Self::rule_ink(&theme)).into_any_element());
            }
            let key = key.clone();
            tall.push(row_h + gap);
            rows.push(
                h_flex()
                    .id(("pick-row", ix))
                    .relative()
                    .flex_shrink_0()
                    .h(px(row_h))
                    .px(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(mix(if active { held } else { wash.opacity(0.) }, wash, lit(&light).max(chosen(&light, on))))
                    .child(hover_layer(light))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        // The pointer takes the place of the keys.
                        if *over && this.pick_on.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_chosen(what, &key, cx)))
                    .when(!flag.is_empty(), |d| d.child(picture(flag)))
                    .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(name.clone()))
                    .when(active, |d| d.child(div().flex_1()).child(Icon::new(IconName::Check).with_size(px(12.)).flex_shrink_0().text_color(theme.primary)))
                    .into_any_element(),
            );
        }
        // As many rows as are whole in the room there is.
        let most = whole_rows(&tall, f32::from(room.min(px(440.))) - 2. * CARD_P - 2.);
        // The room above and below the rows is the card's, not theirs, so a
        // row cut at an edge stays inside its corner: a clip is a rectangle.
        let rows = v_flex().id(("pick-rows", menu.serial as usize)).max_h(px(most)).overflow_y_scroll().track_scroll(&self.pick_scroll).px(px(CARD_P)).gap(px(ROW_GAP)).children(rows);
        v_flex()
            .id(("pick-card", menu.serial as usize))
            .min_w(if keys { px(220.) } else { menu.by.size.width })
            .max_w(if keys { px(320.) } else { menu.by.size.width.max(px(240.)) })
            .py(px(CARD_P))
            .overflow_hidden()
            .rounded(px(12.))
            .map(|d| if right { d.right(view.width - menu.by.right()) } else { d.left(menu.by.left()) })
            .child(rows)
            .vertical_scrollbar(&self.pick_scroll)
    }

    /// A list of things to do (File's), drawn as Emaki's menus are, the
    /// family's pattern for a menu: a small card as wide as its longest
    /// choice, each row 30 tall with its icon before its words, the
    /// groups parted by a line, a plate under the pointer. It hangs off
    /// what opened it as a list of choices does, its edge on that one's
    /// right edge, and comes and goes as one does.
    fn menu_card(&self, menu: &PickMenu, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let view = window.viewport_size();
        // An icon's drawing stops short of its box by about two pixels a
        // side, so the row is that much tighter at the left.
        let (row_pl, row_pr, icon_w, icon_gap) = (8., 10., 15., 9.);
        // As wide as its longest choice and no wider: measured here, since
        // the card is placed before it is laid out.
        let face = font(theme.font_family.clone());
        let longest = menu
            .rows
            .iter()
            .map(|r| {
                let run = TextRun { len: r.name.len(), font: face.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
                f32::from(window.text_system().shape_line(SharedString::from(r.name.clone()), px(13.), &[run], None).width)
            })
            .fold(0f32, f32::max);
        let w = px((longest + icon_w + icon_gap + row_pl + row_pr + 2. * CARD_P + 2.).ceil());
        let what = menu.what;
        let wash = if dark { theme.foreground.opacity(0.11) } else { theme.sidebar_accent };
        let mut card = v_flex().id(("menu-card", menu.serial as usize)).w(w).p(px(CARD_P)).rounded(px(10.)).right(view.width - menu.by.right());
        for (ix, row) in menu.rows.iter().enumerate() {
            if row.rule && ix > 0 {
                let line = Self::rule_ink(&theme);
                card = card.child(div().h(px(9.)).flex().items_center().child(div().h(px(1.)).w_full().mx(px(6.)).bg(line)));
            }
            let key = row.key.clone();
            let light = format!("menu-{}-{ix}", menu.serial);
            let on = self.pick_on == Some(ix);
            let by = lit(&light).max(chosen(&light, on));
            card = card.child(
                h_flex()
                    .id(("menu-item", ix))
                    .h(px(MENU_H))
                    .pl(px(row_pl))
                    .pr(px(row_pr))
                    .gap(px(icon_gap))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .whitespace_nowrap()
                    .relative()
                    .child(crate::look::row_plate(6.).bg(wash.opacity(wash.a * by)))
                    .child(hover_layer(light))
                    .child(Icon::default().path(row.icon).with_size(px(icon_w)).text_color(theme.foreground).flex_shrink_0())
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        // The pointer takes the place of the keys.
                        if *over && this.pick_on.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_chosen(what, &key, cx)))
                    .child(row.name.clone()),
            );
        }
        card
    }

    /// The keys of the kind under the pointer, on one card beside More's
    /// list: at the side with room, its first key level with the kind's
    /// row. At the next kind the card slides to its row and takes its size
    /// while the keys in it are changed (`widgets::Flyout`). The modifiers
    /// are listed on their caps; the F keys stand four to a row, as a
    /// keyboard groups them, with a line under F12, where a Mac's own keys
    /// end.
    fn render_key_group(&mut self, menu: &PickMenu, view: Size<Pixels>, solid: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let (inner, gap) = (px(CARD_P + 1.), px(4.));
        let place = self.key_group.and_then(|group| {
            let row = self.key_group_at.borrow().get(&group).copied()?;
            let ix = KeyGroup::ALL.iter().position(|g| *g == group)?;
            let (wide, tall) = group_size(group);
            let top = (row.top() - inner).min(view.height - px(12.) - px(tall)).max(px(12.));
            Some((ix, f32::from(top), wide, tall, row))
        });
        self.flyout.head(place.map(|(ix, top, _, tall, _)| (ix, top, tall)));
        let (out, top, high) = self.flyout.seen();
        let row = place.map(|p| p.4).or_else(|| self.key_group_at.borrow().get(&KeyGroup::One).copied())?;
        if let Some((_, _, wide, ..)) = place {
            if out <= 0. {
                self.flyout_wide = crate::widgets::Glide::rest(wide, crate::widgets::SLIDE).soft();
            }
            self.flyout_wide.head(wide);
        }
        if out <= 0. && place.is_none() {
            return None;
        }
        let wide = self.flyout_wide.now();
        let moving = self.flyout.moving() || !self.flyout_wide.done();
        // Its side is the one with room for the widest of them.
        let widest = KeyGroup::ALL.iter().map(|g| group_size(*g).0).fold(0., f32::max);
        let to_right = row.right() + inner + gap + px(widest) <= view.width - px(8.);
        let (solid, shadow) = lift(out.min(solid));
        let showing = place.map(|p| p.0);
        let bodies: Vec<AnyElement> = self
            .flyout
            .within
            .seen()
            .into_iter()
            .map(|(ix, by)| {
                let live = showing == Some(ix);
                let body = self.group_body(menu, KeyGroup::ALL[ix], live, cx);
                let el = div().absolute().top(px(CARD_P)).left(px(CARD_P)).w(px(group_size(KeyGroup::ALL[ix]).0 - 2. * CARD_P - 2.)).opacity(by).child(body);
                // The one going takes no press.
                if live { el.into_any_element() } else { el.child(div().absolute().inset_0().occlude()).into_any_element() }
            })
            .collect();
        let card = div()
            .id("key-group")
            .absolute()
            .occlude()
            .top(px(top))
            .w(px(wide))
            .h(px(high))
            .overflow_hidden()
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(float_shadow_at(&theme, shadow))
            .opacity(solid)
            .map(|d| if to_right { d.left(row.right() + inner + gap - px(6.) * (1. - out)) } else { d.right(view.width - (row.left() - inner) + gap - px(6.) * (1. - out)) })
            .children(bodies)
            .when(moving, |d| d.child(next_frame()));
        Some(card.into_any_element())
    }

    fn group_body(&self, menu: &PickMenu, group: KeyGroup, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let what = menu.what;
        let wash = Self::row_wash(&theme);
        let held = if theme.mode.is_dark() { theme.foreground.opacity(0.06) } else { theme.muted };
        let keys = group_keys(group);
        let cell = |ix: usize, full: String, active: bool, cx: &mut Context<Self>| {
            let light = format!("key-{}-{ix}", group.key());
            let on = live && self.group_on == Some(ix);
            h_flex()
                .id((SharedString::from(format!("key-group-{}", group.key())), ix))
                .relative()
                .h(px(30.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .bg(mix(if active { held } else { wash.opacity(0.) }, wash, lit(&light).max(chosen(&light, on))))
                .child(hover_layer(light))
                .when(live, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_chosen(what, &full, cx))))
        };
        if group != KeyGroup::F {
            return v_flex()
                .gap(px(ROW_GAP))
                .children(keys.into_iter().enumerate().map(|(ix, full)| {
                    let active = full == menu.current;
                    let signs = dictate_key_signs(&full);
                    cell(ix, full, active, cx)
                        .px(px(10.))
                        .gap(px(6.))
                        .child(key_combo(&signs, theme.muted_foreground).text_size(px(13.)).font_weight(FontWeight::MEDIUM))
                        .when(active, |d| d.child(div().flex_1()).child(Icon::new(IconName::Check).with_size(px(12.)).text_color(theme.primary)))
                }))
                .into_any_element();
        }
        let mut grid = v_flex().gap(px(ROW_GAP));
        for (line, keys) in keys.chunks(F_ACROSS).enumerate() {
            if line == 3 {
                grid = grid.child(div().h(px(1.)).mx(px(6.)).my(px((RULE_H - 1.) / 2.)).bg(Self::rule_ink(&theme)));
            }
            grid = grid.child(h_flex().gap(px(ROW_GAP)).children(keys.iter().enumerate().map(|(i, full)| {
                let ix = line * F_ACROSS + i;
                let active = *full == menu.current;
                cell(ix, full.clone(), active, cx).w(px(47.)).justify_center().text_size(px(13.)).font_weight(FontWeight::MEDIUM).when(active, |d| d.text_color(theme.primary)).child(format!("F{}", ix + 1))
            })));
        }
        grid.into_any_element()
    }

    /// Empty space along the window's top moves the window. The app owns
    /// that drag (`app_owns_titlebar_drag`): a press there becomes a move
    /// once the pointer moves with the button down, and a double click is
    /// the title bar's.
    pub fn drag_region(el: Div, cx: &mut Context<Self>) -> Div {
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, window, _| {
                this.win_move = true;
                if ev.click_count == 2 {
                    this.win_move = false;
                    window.titlebar_double_click();
                }
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _| {
            if !this.win_move {
                return;
            }
            this.win_move = false;
            if ev.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        }))
    }
}


#[cfg(test)]
mod tests {
    use super::{by_key, group_keys, group_size, whole_rows, KeyGroup, Keystroke, Struck};

    #[test]
    fn the_keys_go_along_a_list() {
        let words = ["Apple", "Banana", "Avocado"].map(String::from);
        let of = |on, k: &str| by_key(&words, on, 1, &Keystroke::parse(k).unwrap());
        assert_eq!((of(None, "down"), of(Some(0), "down"), of(Some(2), "down")), (Struck::To(0), Struck::To(1), Struck::To(0)));
        assert_eq!((of(None, "up"), of(Some(1), "up"), of(Some(0), "up")), (Struck::To(2), Struck::To(0), Struck::To(2)));
        assert_eq!((of(None, "enter"), of(Some(1), "enter"), of(Some(1), "space")), (Struck::None, Struck::Take(1), Struck::Take(1)));
        assert_eq!((of(Some(0), "a"), of(Some(2), "a"), of(None, "b"), of(None, "z")), (Struck::To(2), Struck::To(0), Struck::To(1), Struck::None));
        assert_eq!((of(Some(1), "home"), of(Some(1), "end"), of(None, "escape")), (Struck::To(0), Struck::To(2), Struck::Away));
        // A shortcut is the app's, and so is dictation's key alone.
        assert_eq!((of(Some(1), "cmd-w"), of(Some(1), "f5"), of(Some(1), "alt-cmd-k")), (Struck::Past, Struck::Past, Struck::Past));
    }

    /// The F keys: four to a line, the arrows along and between them.
    #[test]
    fn the_keys_go_over_a_grid() {
        let words = vec![String::new(); group_keys(KeyGroup::F).len()];
        let of = |on, k: &str| by_key(&words, Some(on), 4, &Keystroke::parse(k).unwrap());
        assert_eq!((of(0, "right"), of(5, "left"), of(5, "down"), of(5, "up")), (Struck::To(1), Struck::To(4), Struck::To(9), Struck::To(1)));
        assert_eq!((of(17, "down"), of(1, "up"), of(19, "right")), (Struck::To(1), Struck::To(17), Struck::To(19)));
    }

    #[test]
    fn a_long_list_ends_at_a_whole_row() {
        assert_eq!(whole_rows(&[33., 35., 9., 35.], 200.), 112.);
        assert_eq!(whole_rows(&[33., 35., 9., 35.], 100.), 77.);
    }

    #[test]
    fn a_card_of_keys_is_as_tall_as_its_rows() {
        assert_eq!(group_size(KeyGroup::F), (206., 179.));
        let n = group_keys(KeyGroup::One).len() as f32;
        assert_eq!(group_size(KeyGroup::One).1, n * 32. - 2. + 12.);
    }
}
