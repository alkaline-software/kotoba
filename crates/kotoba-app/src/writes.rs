//! The recordings being written down. A person who speaks sentence after
//! sentence presses the key again while the last words are still being
//! written, so listening and writing go on side by side: each recording is
//! written in the order it was spoken (`Kotoba::on_write_thread`), and this
//! says which of them the pill and Escape are for.

use kotoba_core::dictate::Stop;

/// How many seconds of speech Escape does not throw away: pressed in haste,
/// or meant for the app in front, it lost what took minutes to say.
pub const LONG: f32 = 10.;

struct Write {
    id: u32,
    stop: Stop,
    /// How long someone speaks in it, in seconds, once that is known.
    spoken: f32,
    /// Its words go into the history alone, and nowhere are they pasted.
    unpasted: bool,
}

/// What Escape did with what was being written.
#[derive(Debug, PartialEq)]
pub enum Escaped {
    /// There was nothing.
    Nothing,
    Stopped,
    /// A long one: it is written on, into the history.
    Kept,
}

/// All that is being written, the oldest first.
#[derive(Default)]
pub struct Writes {
    all: Vec<Write>,
    last: u32,
}

impl Writes {
    pub fn begin(&mut self, unpasted: bool) -> (u32, Stop) {
        self.last += 1;
        let stop = Stop::default();
        self.all.push(Write { id: self.last, stop: stop.clone(), spoken: 0., unpasted });
        (self.last, stop)
    }

    /// The recording is in, with so many seconds of speech. False when it
    /// was stopped meanwhile.
    pub fn heard(&mut self, id: u32, spoken: f32) -> bool {
        self.all.iter_mut().find(|w| w.id == id).map(|w| w.spoken = spoken).is_some()
    }

    /// Whether the person waits for words: what goes into the history alone
    /// is written behind their back.
    pub fn awaited(&self) -> bool {
        self.all.iter().any(|w| !w.unpasted)
    }

    /// Escape, for the one spoken last.
    pub fn escape(&mut self) -> Escaped {
        let Some(at) = self.all.iter().rposition(|w| !w.unpasted) else { return Escaped::Nothing };
        if self.all[at].spoken >= LONG {
            self.all[at].unpasted = true;
            return Escaped::Kept;
        }
        self.all.remove(at).stop.stop();
        Escaped::Stopped
    }

    /// One is written, or given up on. Whether its words are for the history
    /// alone; none when it was stopped, and what came of it is nobody's.
    pub fn over(&mut self, id: u32) -> Option<bool> {
        let at = self.all.iter().position(|w| w.id == id)?;
        Some(self.all.remove(at).unpasted)
    }

    /// All of them given up on, at quit.
    pub fn stop_all(&mut self) {
        self.all.drain(..).for_each(|w| w.stop.stop());
    }

    pub fn none(&self) -> bool {
        self.all.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Escaped, Writes, LONG};

    /// Escape stops the one spoken last, and leaves those before it be.
    #[test]
    fn escape_is_for_the_last_one() {
        let mut w = Writes::default();
        let ((one, first), (two, second)) = (w.begin(false), w.begin(false));
        assert!(w.heard(one, 3.) && w.heard(two, 4.));
        assert_eq!(w.escape(), Escaped::Stopped);
        assert!(second.stopped() && !first.stopped() && w.awaited());
        assert!(!w.heard(two, 4.) && w.over(two).is_none(), "what comes of it is passed over");
        assert_eq!(w.over(one), Some(false));
        assert!(w.none() && !w.awaited());
        assert_eq!(w.escape(), Escaped::Nothing);
    }

    /// A long one is written on, into the history alone, and a second Escape
    /// goes to the one before it.
    #[test]
    fn a_long_one_is_kept() {
        let mut w = Writes::default();
        let ((one, _), (two, stop)) = (w.begin(false), w.begin(false));
        w.heard(two, LONG);
        assert_eq!(w.escape(), Escaped::Kept);
        assert!(!stop.stopped() && w.awaited());
        assert_eq!(w.escape(), Escaped::Stopped, "the first, whose length is not known yet");
        assert!(!w.awaited() && !w.none());
        assert_eq!(w.escape(), Escaped::Nothing, "Escape is the app's in front again");
        assert_eq!((w.over(one), w.over(two)), (None, Some(true)));
    }

    /// One stopped while it was spoken is written behind the person's back,
    /// and at quit everything stops.
    #[test]
    fn what_is_unpasted_is_awaited_by_nobody() {
        let mut w = Writes::default();
        let (id, stop) = w.begin(true);
        assert!(w.heard(id, 60.) && !w.awaited());
        w.stop_all();
        assert!(stop.stopped() && w.over(id).is_none());
    }
}
