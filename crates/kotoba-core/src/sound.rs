//! What was said, kept as it sounded: each dictation's recording beside its
//! words in the history, a file of AAC (`.m4a`) made by the system's own
//! encoder, one channel at the models' rate, about a quarter of a megabyte
//! a minute. The history (`dictate`) says when one is made and when it goes.
//!
//! With the entry go the voice's levels (`Sound::levels`), for its wave to
//! be drawn without the file being opened.

use std::ffi::c_void;
use std::io;
use std::path::Path;

use crate::dictate::{loudness, RATE};

/// How many levels an entry keeps of its recording: about as many bars as
/// its wave is drawn with.
pub const LEVELS: usize = 130;
/// A level is one of these, the quietest first.
const DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_";
/// The encoder's bits a second: speech at 16 kHz is as clear with no more.
const BITS: u32 = 32_000;
/// A recording whose loudest moment is under this is made louder, up to
/// `MOST` times: a quiet microphone's is written down as well as any, and
/// played as it came nobody would hear it.
const HEARD: f32 = 0.2;
const MOST: f32 = 8.0;

/// A dictation's recording, as its entry in the history has it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sound {
    /// The file's name with no ending (`dictate::recordings_dir`).
    pub id: String,
    /// The voice's loudness from its beginning to its end, a letter a
    /// moment (`DIGITS`).
    #[serde(default)]
    pub levels: String,
}

impl Sound {
    /// The levels as `n` bars, each from 0 to 1.
    pub fn bars(&self, n: usize) -> Vec<f32> {
        let all: Vec<f32> = self.levels.bytes().filter_map(|b| DIGITS.iter().position(|d| *d == b)).map(|v| v as f32 / 63.0).collect();
        if all.is_empty() {
            return vec![0.0; n];
        }
        (0..n)
            .map(|i| {
                let from = i * all.len() / n;
                let to = ((i + 1) * all.len()).div_ceil(n).clamp(from + 1, all.len());
                all[from..to].iter().copied().fold(0.0, f32::max)
            })
            .collect()
    }
}

/// How loud each of the recording's `LEVELS` parts is: the mean of its
/// moments, so a part with a pause in it stands lower than one without, and
/// the wave shows how it was said. The few loudest are all whole, or one key
/// pressed by the microphone would leave the voice a flat line.
pub fn levels(audio: &[f32]) -> String {
    let frame = RATE as usize / 50;
    let loud: Vec<f32> = (0..LEVELS)
        .map(|i| {
            let all: Vec<f32> = audio[i * audio.len() / LEVELS..(i + 1) * audio.len() / LEVELS].chunks(frame).map(loudness).collect();
            all.iter().sum::<f32>() / all.len().max(1) as f32
        })
        .collect();
    let mut sorted = loud.clone();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let most = if sorted[3] > sorted[0] * 0.1 { sorted[3] } else { sorted[0] };
    if most <= 0.0 {
        return String::new();
    }
    loud.iter().map(|l| DIGITS[((l / most).min(1.0) * 63.0).round() as usize] as char).collect()
}

/// How much louder a recording is written than it came.
fn gain(audio: &[f32]) -> f32 {
    let loudest = audio.chunks(RATE as usize * 3 / 100).map(loudness).fold(0.0, f32::max);
    if loudest <= 0.0 { 1.0 } else { (HEARD / loudest).clamp(1.0, MOST) }
}

/// One channel at `RATE` written as an AAC file at `path`, whole or not at
/// all: made beside it and given its name at the end. Slow on a long
/// recording (some milliseconds a minute), so off the main thread.
pub fn write(path: &Path, audio: &[f32]) -> io::Result<()> {
    let part = path.with_extension("part");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let done = encode(&part, audio).and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

fn encode(path: &Path, audio: &[f32]) -> io::Result<()> {
    let to = Format { rate: f64::from(RATE), id: four(b"aac "), per_packet: 1024, channels: 1, ..Format::default() };
    let file = File::make(path, &to)?;
    file.takes_plain()?;
    // The bits a second, asked of the encoder and then of the file.
    let (mut encoder, mut size, bits) = (std::ptr::null_mut::<c_void>(), size_of::<Ref>() as u32, BITS);
    unsafe {
        if ExtAudioFileGetProperty(file.0, four(b"acnv"), &mut size, (&raw mut encoder).cast()) == 0 && !encoder.is_null() && AudioConverterSetProperty(encoder, four(b"brat"), 4, (&raw const bits).cast()) == 0 {
            let none: Ref = std::ptr::null_mut();
            said(ExtAudioFileSetProperty(file.0, four(b"accf"), size_of::<Ref>() as u32, (&raw const none).cast()))?;
        }
    }
    // The room for its head, by its length: 22 KB are kept in each otherwise,
    // as much as five seconds of speech, and most dictations are no longer.
    // Refused, the file is a file all the same.
    let (mut under, mut size) = (std::ptr::null_mut::<c_void>(), size_of::<Ref>() as u32);
    unsafe {
        let secs = audio.len() as f64 / f64::from(RATE);
        if ExtAudioFileGetProperty(file.0, four(b"afil"), &mut size, (&raw mut under).cast()) == 0 {
            AudioFileSetProperty(under, four(b"rsrv"), size_of::<f64>() as u32, (&raw const secs).cast());
        }
    }
    let gain = gain(audio);
    for piece in audio.chunks(RATE as usize) {
        let mut piece: Vec<f32> = piece.iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect();
        let list = Buffers::of(&mut piece);
        said(unsafe { ExtAudioFileWrite(file.0, piece.len() as u32, &list) })?;
    }
    file.close()
}

/// A recording's samples again, one channel at `RATE`.
pub fn read(path: &Path) -> io::Result<Vec<f32>> {
    let file = File::open(path)?;
    file.takes_plain()?;
    let mut all = Vec::new();
    let mut piece = vec![0f32; RATE as usize];
    loop {
        let mut n = piece.len() as u32;
        let mut list = Buffers::of(&mut piece);
        said(unsafe { ExtAudioFileRead(file.0, &mut n, &mut list) })?;
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&piece[..n as usize]);
    }
}

type Ref = *mut c_void;

const fn four(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

fn said(status: i32) -> io::Result<()> {
    if status == 0 { Ok(()) } else { Err(io::Error::other(format!("the system's encoder answered {status}"))) }
}

/// `AudioStreamBasicDescription`.
#[repr(C)]
#[derive(Default)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

/// `AudioBufferList`, of one buffer, which begins where a pointer may.
#[repr(C)]
struct Buffers {
    count: u32,
    pad: u32,
    channels: u32,
    bytes: u32,
    data: *mut f32,
}

impl Buffers {
    fn of(samples: &mut [f32]) -> Self {
        Self { count: 1, pad: 0, channels: 1, bytes: size_of_val(samples) as u32, data: samples.as_mut_ptr() }
    }
}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn ExtAudioFileCreateWithURL(url: Ref, kind: u32, format: *const Format, layout: *const c_void, flags: u32, out: *mut Ref) -> i32;
    fn ExtAudioFileOpenURL(url: Ref, out: *mut Ref) -> i32;
    fn ExtAudioFileGetProperty(file: Ref, what: u32, size: *mut u32, out: *mut c_void) -> i32;
    fn ExtAudioFileSetProperty(file: Ref, what: u32, size: u32, value: *const c_void) -> i32;
    fn ExtAudioFileWrite(file: Ref, frames: u32, from: *const Buffers) -> i32;
    fn ExtAudioFileRead(file: Ref, frames: *mut u32, into: *mut Buffers) -> i32;
    fn ExtAudioFileDispose(file: Ref) -> i32;
    fn AudioFileSetProperty(file: Ref, what: u32, size: u32, value: *const c_void) -> i32;
    fn AudioConverterSetProperty(converter: Ref, what: u32, size: u32, value: *const c_void) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(alloc: Ref, path: *const u8, len: isize, folder: bool) -> Ref;
    fn CFRelease(r: Ref);
}

/// A sound file of the system's (`ExtAudioFile`), closed when dropped.
struct File(Ref);

impl File {
    fn at(path: &Path, open: impl FnOnce(Ref, *mut Ref) -> i32) -> io::Result<Self> {
        use std::os::unix::ffi::OsStrExt as _;
        let bytes = path.as_os_str().as_bytes();
        let url = unsafe { CFURLCreateFromFileSystemRepresentation(std::ptr::null_mut(), bytes.as_ptr(), bytes.len() as isize, false) };
        if url.is_null() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut file = std::ptr::null_mut();
        let status = open(url, &mut file);
        unsafe { CFRelease(url) };
        said(status).map(|()| Self(file))
    }

    fn make(path: &Path, format: &Format) -> io::Result<Self> {
        const ERASE: u32 = 1;
        Self::at(path, |url, out| unsafe { ExtAudioFileCreateWithURL(url, four(b"m4af"), format, std::ptr::null(), ERASE, out) })
    }

    fn open(path: &Path) -> io::Result<Self> {
        Self::at(path, |url, out| unsafe { ExtAudioFileOpenURL(url, out) })
    }

    /// Hands over and is handed plain samples, one channel at `RATE`.
    fn takes_plain(&self) -> io::Result<()> {
        const FLOAT_PACKED: u32 = 1 | 8;
        let plain = Format { rate: f64::from(RATE), id: four(b"lpcm"), flags: FLOAT_PACKED, bytes_per_packet: 4, per_packet: 1, bytes_per_frame: 4, channels: 1, bits: 32, reserved: 0 };
        said(unsafe { ExtAudioFileSetProperty(self.0, four(b"cfmt"), size_of::<Format>() as u32, (&raw const plain).cast()) })
    }

    /// Closed now, and said if what was left could not be written.
    fn close(self) -> io::Result<()> {
        let file = std::mem::ManuallyDrop::new(self);
        said(unsafe { ExtAudioFileDispose(file.0) })
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe { ExtAudioFileDispose(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Speech as code makes it: a tone rising and falling twice a second.
    fn hum(secs: f32, loud: f32) -> Vec<f32> {
        (0..(secs * RATE as f32) as usize).map(|i| i as f32 / RATE as f32).map(|t| loud * (t * 220.0 * std::f32::consts::TAU).sin() * (t * std::f32::consts::TAU).sin().abs()).collect()
    }

    /// A recording comes back as long and as loud as it went, a small file.
    #[test]
    fn a_recording_is_kept_small_and_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep").join("one.m4a");
        let audio = hum(20.0, 0.5);
        write(&path, &audio).unwrap();
        let bytes = std::fs::metadata(&path).unwrap().len();
        assert!(bytes < 20 * BITS as u64 / 8 + 8 * 1024, "{bytes} bytes for 20 seconds, with next to no room to spare in it");
        let back = read(&path).unwrap();
        assert!((back.len() as f32 / audio.len() as f32 - 1.0).abs() < 0.02, "{} of {}", back.len(), audio.len());
        assert!((loudness(&back) / loudness(&audio) - 1.0).abs() < 0.1);
        assert!(!path.with_extension("part").exists());
    }

    /// One too quiet to be heard is made louder, and never past eight times.
    #[test]
    fn a_quiet_recording_can_be_heard() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quiet.m4a");
        write(&path, &hum(3.0, 0.02)).unwrap();
        assert!((loudness(&read(&path).unwrap()) / loudness(&hum(3.0, 0.16)) - 1.0).abs() < 0.1);
        assert_eq!((gain(&hum(1.0, 0.9)), gain(&hum(1.0, 0.001)), gain(&[0.0; 800])), (1.0, MOST, 1.0));
    }

    /// Nothing is left where it could not be written.
    #[test]
    fn a_recording_not_written_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("taken.m4a");
        std::fs::create_dir(&at).unwrap();
        std::fs::write(at.join("in it"), "").unwrap();
        assert!(write(&at, &hum(1.0, 0.5)).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// The levels follow the voice, and any number of bars are drawn of them.
    #[test]
    fn the_levels_follow_the_voice() {
        let mut audio = vec![0.0; RATE as usize * 2];
        audio.extend(hum(2.0, 0.5));
        let sound = Sound { id: String::new(), levels: levels(&audio) };
        assert_eq!(sound.levels.len(), LEVELS);
        for n in [1, 40, LEVELS, 300] {
            let bars = sound.bars(n);
            assert_eq!(bars.len(), n);
            assert!(bars.iter().all(|b| (0.0..=1.0).contains(b)) && bars.contains(&1.0));
        }
        let bars = sound.bars(64);
        assert!(bars[..30].iter().all(|b| *b == 0.0) && bars[34..].iter().sum::<f32>() > 10.0);
        // A word is as many levels as a speech, silence none, and an entry
        // with none a flat line.
        assert_eq!((levels(&hum(0.3, 0.4)).len(), levels(&[0.0; 9000]).as_str(), levels(&[]).as_str()), (LEVELS, "", ""));
        assert_eq!(Sound { id: String::new(), levels: String::new() }.bars(3), [0.0; 3]);
    }
}
