//! A dictation's recording played: one at a time, by the system's own player
//! (`AVAudioPlayer`), on a thread of its own, since beginning to play waits
//! for the Mac's sound output to wake, as a chime does (`sys::play_sound`).
//!
//! Where it stands is reckoned from when the sound began, so the wave asks
//! nothing of that thread, and the thread waits for the sound's end by its
//! length. Everything asked has a number, and what comes back for an earlier
//! one is passed over: a pause pressed while the sound output wakes is a
//! pause.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};

/// Where the sound stands: at `at` seconds, and going on from there since
/// `since`.
#[derive(Clone, Copy, Default)]
struct Stand {
    turn: u32,
    at: f64,
    since: Option<Instant>,
}

impl Stand {
    fn now(&self, whole: f64) -> f64 {
        (self.at + self.since.map_or(0., |s| s.elapsed().as_secs_f64())).min(whole)
    }
}

enum Ask {
    Play { path: PathBuf, from: f64, turn: u32 },
    Pause,
}

/// What the player says by itself.
#[derive(Debug, PartialEq)]
pub enum Told {
    Ended,
    Failed(String),
}

/// The one recording that can be heard now, and where it stands.
#[derive(Default)]
pub struct Player {
    asks: Option<mpsc::Sender<Ask>>,
    stand: Arc<Mutex<Stand>>,
    on: bool,
    whole: f64,
}

impl Player {
    /// Another recording taken up, `whole` seconds long, at its beginning and
    /// silent.
    pub fn take(&mut self, whole: f64) {
        self.pause();
        self.whole = whole;
        self.go_to(0.);
    }

    pub fn on(&self) -> bool {
        self.on
    }

    /// How long it is, in seconds.
    pub fn whole(&self) -> f64 {
        self.whole
    }

    /// Where it stands, in seconds.
    pub fn at(&self) -> f64 {
        self.stand().now(self.whole)
    }

    /// The same as it is asked for while it is drawn by itself.
    pub fn reading(&self) -> impl Fn() -> f64 + 'static {
        let (stand, whole) = (self.stand.clone(), self.whole);
        move || stand.lock().unwrap_or_else(|e| e.into_inner()).now(whole)
    }

    fn stand(&self) -> Stand {
        *self.stand.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Set down at a place: the next number, and nothing moving.
    fn set(&self, at: f64) -> u32 {
        let mut stand = self.stand.lock().unwrap_or_else(|e| e.into_inner());
        *stand = Stand { turn: stand.turn.wrapping_add(1), at: at.clamp(0., self.whole), since: None };
        stand.turn
    }

    /// Played from where it stands, or from its beginning when it is at its
    /// end. The first time there is something to listen to: what it says.
    pub fn play(&mut self, path: &Path) -> Option<UnboundedReceiver<(u32, Told)>> {
        let from = Some(self.at()).filter(|at| *at < self.whole - 0.05).unwrap_or(0.);
        let turn = self.set(from);
        self.on = true;
        let mut said = None;
        let asks = self.asks.get_or_insert_with(|| {
            let (tell, told) = unbounded();
            said = Some(told);
            begin(self.stand.clone(), tell)
        });
        let _ = asks.send(Ask::Play { path: path.to_path_buf(), from, turn });
        said
    }

    pub fn pause(&mut self) {
        if std::mem::take(&mut self.on) {
            self.set(self.at());
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Pause);
            }
        }
    }

    /// Gone to a place, playing on from there when it plays.
    pub fn seek(&mut self, at: f64, path: &Path) {
        self.go_to(at);
        if self.on {
            // At the very end there is nothing to play on to.
            if at >= self.whole - 0.05 { self.pause() } else { self.play(path); }
        }
    }

    pub fn go_to(&mut self, at: f64) {
        self.set(at);
    }

    /// What it said, taken in: true when it is of what plays now. At its end
    /// it stands at its beginning again.
    pub fn told(&mut self, turn: u32) -> bool {
        let now = self.on && self.stand().turn == turn;
        if now {
            self.on = false;
            self.set(0.);
        }
        now
    }
}

/// Whether nobody is to hear it: a run a script drives.
fn muted() -> bool {
    crate::sys::apart() || ["KOTOBA_GO", "KOTOBA_SHOT"].iter().any(|v| std::env::var_os(v).is_some())
}

/// The player's thread, which ends with the window that asks: the sound
/// stops as it goes.
fn begin(stand: Arc<Mutex<Stand>>, tell: UnboundedSender<(u32, Told)>) -> mpsc::Sender<Ask> {
    use objc2::rc::Retained;
    use objc2_avf_audio::AVAudioPlayer;
    let (tx, rx) = mpsc::channel::<Ask>();
    let run = move || {
        let mut open: Option<(PathBuf, Retained<AVAudioPlayer>)> = None;
        // What plays, and when its end is due.
        let mut due: Option<(u32, Duration)> = None;
        loop {
            let ask = match due {
                Some((_, after)) => rx.recv_timeout(after),
                None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            let more = objc2::rc::autoreleasepool(|_| {
                match ask {
                    Ok(Ask::Play { path, from, turn }) => {
                        due = None;
                        if open.as_ref().is_none_or(|(p, _)| *p != path) {
                            if let Some((_, player)) = open.take() {
                                unsafe { player.stop() };
                            }
                            match load(&path) {
                                Ok(player) => open = Some((path, player)),
                                Err(e) => {
                                    let _ = tell.unbounded_send((turn, Told::Failed(e)));
                                    return true;
                                }
                            }
                        }
                        let Some((_, player)) = &open else { return true };
                        unsafe {
                            player.setCurrentTime(from);
                            if !player.play() {
                                let _ = tell.unbounded_send((turn, Told::Failed(String::new())));
                                return true;
                            }
                        }
                        due = Some((turn, going(player, &stand, turn)));
                    }
                    Ok(Ask::Pause) => {
                        due = None;
                        if let Some((_, player)) = &open {
                            unsafe { player.pause() };
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let (Some((_, player)), Some((turn, _))) = (&open, due) else { return true };
                        // The sound's clock and the Mac's part by a moment
                        // over a long one.
                        due = unsafe { player.isPlaying() }.then(|| (turn, going(player, &stand, turn)));
                        if due.is_none() {
                            let _ = tell.unbounded_send((turn, Told::Ended));
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if let Some((_, player)) = &open {
                            unsafe { player.stop() };
                        }
                        return false;
                    }
                }
                true
            });
            if !more {
                return;
            }
        }
    };
    let _ = std::thread::Builder::new().name("kotoba-player".into()).spawn(run);
    tx
}

fn load(path: &Path) -> Result<objc2::rc::Retained<objc2_avf_audio::AVAudioPlayer>, String> {
    use objc2::AllocAnyThread as _;
    use objc2_foundation::{NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let player = unsafe { objc2_avf_audio::AVAudioPlayer::initWithContentsOfURL_error(objc2_avf_audio::AVAudioPlayer::alloc(), &url) }.map_err(|e| e.localizedDescription().to_string())?;
    if muted() {
        unsafe { player.setVolume(0.) };
    }
    Ok(player)
}

/// Where it stands, told to the one who draws it, unless they asked for
/// something else meanwhile; and how long until its end.
fn going(player: &objc2_avf_audio::AVAudioPlayer, stand: &Mutex<Stand>, turn: u32) -> Duration {
    let (at, whole) = unsafe { (player.currentTime(), player.duration()) };
    let mut stand = stand.lock().unwrap_or_else(|e| e.into_inner());
    if stand.turn == turn {
        (stand.at, stand.since) = (at, Some(Instant::now()));
    }
    Duration::from_secs_f64((whole - at).clamp(0., 86_400.) + 0.03)
}

/// Seconds as a clock has them: 0:07, 12:30, 1:02:03.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::{clock, Player};
    use std::path::Path;

    /// With no thread behind it: where it stands, and what it takes to heart.
    #[test]
    fn it_stands_where_it_was_put() {
        let mut p = Player::default();
        p.take(10.);
        p.go_to(4.);
        assert_eq!((p.at(), p.on()), (4., false));
        p.go_to(99.);
        assert_eq!(p.at(), 10., "never past its end");
        p.seek(-3., Path::new("none"));
        assert_eq!(p.at(), 0.);
        p.take(3.);
        assert_eq!((p.at(), p.reading()()), (0., 0.));
    }

    /// What is said of an earlier asking changes nothing, and at its end a
    /// recording stands at its beginning. A file that is not there says so.
    #[test]
    fn it_says_what_became_of_it() {
        let mut p = Player::default();
        p.take(10.);
        p.go_to(4.);
        let mut told = p.play(Path::new("/nowhere/at/all.m4a")).expect("the first time, what it says");
        assert!(p.on());
        let (turn, said) = futures::executor::block_on(async {
            use futures::StreamExt as _;
            told.next().await.unwrap()
        });
        assert!(matches!(said, super::Told::Failed(why) if !why.is_empty()));
        assert!(!p.told(turn.wrapping_sub(1)) && p.on(), "of one before");
        assert!(p.told(turn) && !p.on() && p.at() == 0.);
        assert!(!p.told(turn), "once");
    }

    #[test]
    fn a_length_reads_as_a_clock() {
        assert_eq!([0.4, 7., 59.9, 750., 3723.].map(clock), ["0:00", "0:07", "0:59", "12:30", "1:02:03"]);
    }
}
