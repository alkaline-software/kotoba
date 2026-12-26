//! Dictation shown at the top of the screen: a black pill hangs from the
//! screen's top edge while Kotoba listens and writes; on a Mac with a
//! notch it wraps the notch, the wave on the menu bar at its left and the
//! voice at its right. It is a window of its own that never takes the
//! keyboard or the pointer, so the app in front stays in front. A Mac's
//! alone, as dictation is. Lifted whole from Emaki.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, Icon, Sizable as _};

use crate::ambient::{self, Ambient};
use crate::widgets::Glide;

/// How many of the microphone's last moments the bars show.
pub const BARS: usize = 10;
/// Each side of the pill, beside the notch or the middle.
const EAR: f32 = 64.;
/// The wave's own room, with words beside it and no notch between.
const EAR_MARK: f32 = 32.;
/// A side as wide as a few words, for what is said in it beside a notch, and
/// the widest it grows for a reason said whole.
const EAR_SAID: f32 = 150.;
const EAR_MOST: f32 = 260.;
/// The room at either end of a side's words, and their size.
const SAID_PAD: (f32, f32) = (6., 14.);
const SAID_TEXT: f32 = 12.;
/// The pill's height while the menu bar is hidden. Otherwise it is the
/// menu bar's own, or the notch's.
const PLAIN_H: f32 = 30.;
/// How far the pill's sides flare out as they meet the screen's top edge,
/// as a notch's do, each side.
const FLARE: f32 = 8.;
const ENTER: Duration = Duration::from_millis(220);
const LEAVE: Duration = Duration::from_millis(180);
const GROW: Duration = Duration::from_millis(200);
/// How long the wave takes from one of the bars back to the same, while the
/// words are written.
const WAVE: Duration = Duration::from_millis(1047);

pub enum Phase {
    Listening,
    Writing,
    /// A few words, such as nothing having been heard.
    Said(SharedString),
}

pub struct Pill {
    phase: Phase,
    /// The voice's loudness, newest last: read as the bars are painted, by
    /// themselves, so a voice draws nothing else (`ambient::live`).
    levels: Rc<RefCell<VecDeque<f32>>>,
    ambient: Entity<Ambient>,
    /// The notch's width, 0 with none, and the pill's height.
    middle: f32,
    notch: bool,
    height: f32,
    /// How far down it has come, and each side's width as it grows or
    /// shrinks to a new phase.
    shown: Glide,
    leaving: bool,
    ear: Glide,
    mark: Glide,
}

/// The pill's window: as wide as the pill can grow, at the top of the
/// screen under the pointer.
pub fn open(cx: &mut App) -> Option<WindowHandle<Pill>> {
    let place = crate::sys::pill_place()?;
    let (middle, height) = match place.notch {
        Some((left, right, top)) => ((place.width - left - right).max(0.), top),
        None => (8., if place.bar > 0. { place.bar } else { PLAIN_H }),
    };
    let width = (middle + 2. * EAR_MOST + 2. * FLARE).min(place.width);
    let bounds = Bounds::new(point(px((place.width - width) / 2.), px(0.)), size(px(width), px(height)));
    let handle = cx
        .open_window_sync(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: Some(DisplayId::new(place.display as u64)),
                window_background: WindowBackgroundAppearance::Transparent,
                inactive_frame_interval: None,
                ..Default::default()
            },
            |window, cx| {
                crate::sys::float_pill(window);
                cx.new(|cx| Pill { phase: Phase::Listening, levels: Rc::default(), ambient: cx.new(|_| Ambient::default()), middle, notch: place.notch.is_some(), height, shown: Glide::going(0., 1., ENTER).soft(), leaving: false, ear: Glide::rest(EAR, GROW).soft(), mark: Glide::rest(EAR, GROW).soft() })
            },
        )
        .ok()?;
    Some(handle)
}

impl Pill {
    /// The voice's loudness, newest last, 0 to 1: the bars painted again for
    /// it, by themselves. They change with it alone, so while Kotoba listens
    /// no clock turns between one moment and the next.
    pub fn set_levels(&mut self, levels: &VecDeque<f32>, window: &mut Window, cx: &mut Context<Self>) {
        let levels: VecDeque<f32> = levels.iter().rev().take(BARS).rev().copied().collect();
        if *self.levels.borrow() == levels {
            return;
        }
        *self.levels.borrow_mut() = levels;
        let me = cx.weak_entity();
        window.request_live_step(move |moved, _, cx| {
            if !moved {
                let _ = me.update(cx, |_, cx| cx.notify());
            }
        });
    }

    pub fn set_phase(&mut self, phase: Phase, window: &mut Window, cx: &mut Context<Self>) {
        let wide = match &phase {
            Phase::Said(words) => {
                let run = TextRun { len: words.len(), font: window.text_style().font(), color: gpui::white(), background_color: None, underline: None, strikethrough: None };
                let words = window.text_system().shape_line(words.clone(), px(SAID_TEXT), &[run], None).width;
                (f32::from(words).ceil() + SAID_PAD.0 + SAID_PAD.1 + 2.).clamp(if self.notch { EAR_SAID } else { EAR }, EAR_MOST)
            }
            _ => EAR,
        };
        self.ear.head(wide);
        self.mark.head(if matches!(phase, Phase::Said(_)) && !self.notch { EAR_MARK } else { EAR });
        self.phase = phase;
        cx.notify();
    }

    /// The pill goes back up into the top edge, and its window closes
    /// when it is gone.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.leaving {
            return;
        }
        self.leaving = true;
        self.shown = Glide::going(self.shown.now(), 0., LEAVE).soft();
        cx.notify();
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(LEAVE + Duration::from_millis(30)).await;
            let _ = cx.update(|window, _| window.remove_window());
        })
        .detach();
    }
}

/// The voice's bars: as loud as the last moments were, and a wave passing
/// through them while the words are written, on the window's clock. They are
/// painted by themselves, and nothing else is drawn for them.
fn bars(levels: Rc<RefCell<VecDeque<f32>>>, writing: bool) -> impl IntoElement {
    ambient::live(move |_, _| {
        let white = gpui::white();
        let t = if writing { ambient::phase(WAVE) * std::f32::consts::TAU } else { 0. };
        let levels = levels.borrow();
        // Each stands in a slot as tall as the tallest, so the row is one
        // size whatever it says.
        let bar = |tall: f32, ink: f32| div().w(px(3.)).h(px(16.)).flex().items_center().child(div().w(px(3.)).h(px(tall)).rounded_full().bg(white.opacity(ink)));
        h_flex().gap(px(2.5)).items_center().children((0..BARS).map(|i| {
            if writing {
                let at = 0.5 + 0.5 * (t - i as f32 * 0.55).sin();
                bar(4. + 6. * at, 0.4 + 0.35 * at)
            } else {
                let at = (levels.len() + i).checked_sub(BARS).and_then(|j| levels.get(j)).copied().unwrap_or(0.0);
                bar(4. + 12. * at, 0.6 + 0.4 * at)
            }
        }))
    })
}

/// The pill's shape, in black: wide at the top, where each side curves
/// out into the screen's top edge, and rounded at the foot. A corner of
/// a box rounds outward only, so the shape is drawn as one path.
fn paint_shape(b: Bounds<Pixels>, foot: f32, window: &mut Window) {
    let (flare, foot) = (px(FLARE), px(foot));
    let (left, right, top, bottom) = (b.origin.x, b.origin.x + b.size.width, b.origin.y, b.origin.y + b.size.height);
    let mut path = PathBuilder::fill();
    path.move_to(point(left, top));
    path.line_to(point(right, top));
    path.curve_to(point(right - flare, top + flare), point(right - flare, top));
    path.line_to(point(right - flare, bottom - foot));
    path.curve_to(point(right - flare - foot, bottom), point(right - flare, bottom));
    path.line_to(point(left + flare + foot, bottom));
    path.curve_to(point(left + flare, bottom - foot), point(left + flare, bottom));
    path.line_to(point(left + flare, top + flare));
    path.curve_to(point(left, top), point(left + flare, top));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, gpui::black());
    }
}

impl Render for Pill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::widgets::drawing(window, cx);
        // How far down it has come: in from the top edge, and back up.
        let (shown, ear) = (self.shown.now(), self.ear.now());
        let moving = !(self.shown.done() && self.ear.done() && self.mark.done());
        // Round a notch both sides are as wide, the notch in the middle; with
        // none the words stand by the wave, and the pill as a whole is in
        // the middle of the screen.
        let left = if self.notch { ear } else { self.mark.now() };
        let h = self.height;
        let white = gpui::white();
        let phase = match self.phase {
            Phase::Listening => 0usize,
            Phase::Writing => 1,
            Phase::Said(_) => 2,
        };
        let content: AnyElement = match &self.phase {
            Phase::Listening => bars(self.levels.clone(), false).into_any_element(),
            Phase::Writing => bars(self.levels.clone(), true).into_any_element(),
            Phase::Said(words) => div().text_size(px(SAID_TEXT)).text_color(white.opacity(0.9)).truncate().child(words.clone()).into_any_element(),
        };
        let ambient = self.ambient.clone();
        div().size_full().flex().justify_center().child(
            div().relative().flex_shrink_0().mt(px(-h * (1. - shown))).h(px(h)).w(px(self.middle + left + ear + 2. * FLARE)).child(canvas(|_, _, _| (), move |bounds, _, window, _| paint_shape(bounds, h * 0.42, window)).absolute().size_full()).child(
                h_flex()
                .absolute()
                .top_0()
                .left(px(FLARE))
                .h(px(h))
                .w(px(self.middle + left + ear))
                .overflow_hidden()
                .child(h_flex().w(px(left)).h_full().flex_shrink_0().pl(px(14.)).items_center().child(Icon::default().path("icons/wave-sine.svg").with_size(px(15.)).text_color(white)))
                .child(div().w(px(self.middle)).flex_shrink_0())
                .child(
                    h_flex()
                        .w(px(ear))
                        .h_full()
                        .flex_shrink_0()
                        .pl(px(SAID_PAD.0))
                        .pr(px(SAID_PAD.1))
                        .items_center()
                        .when(!matches!(self.phase, Phase::Said(_)), |d| d.justify_end())
                        .opacity(shown)
                        .child(div().min_w_0().child(content).with_animation(("pill-phase", phase), Animation::new(Duration::from_millis(180)), |d, t| d.opacity(t))),
                ),
            ),
        )
        .when(moving, |d| d.child(crate::widgets::next_frame()))
        .child(self.ambient.clone())
        // The last thing painted: what goes by the clock asks for its next
        // step.
        .child(canvas(|_, _, _| (), move |_, _, window, cx| ambient::after_frame(&ambient, window, cx)).absolute().size_0())
    }
}
