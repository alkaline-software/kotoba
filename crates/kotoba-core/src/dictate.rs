//! Speech to text on this machine: Kotoba's dictation.
//!
//! A model is a file downloaded once into `~/.alkaline/kotoba/models`,
//! checked against its SHA-256, and run here by transcribe.cpp
//! (`transcribe-cpp`, ggml's runtime, on the GPU through Metal), which
//! runs Qwen's and Cohere's alike from their files. Nothing said is sent
//! anywhere. What the microphone hears is kept in memory while the person
//! speaks and handed to the model when they stop; the words come back in
//! one piece. The history keeps them, and beside them the recording
//! (`sound`), for as long as the person says.

use std::fs;
use std::io::{Read, Seek as _, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::paths;
use crate::sound::Sound;

/// The sample rate every model offered takes.
pub const RATE: u32 = 16_000;

/// A dictation's way out: set from anywhere, it stops the speech model
/// where the model can be stopped (between Cohere Transcribe's steps,
/// between Qwen3-ASR's runs alone) and between pieces of the speech, and the
/// clean-up's model between its tokens. Clones share one state.
#[derive(Clone, Default)]
pub struct Stop {
    token: transcribe_cpp::CancelToken,
    flag: Arc<AtomicBool>,
}

impl Stop {
    pub fn stop(&self) {
        self.token.cancel();
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn stopped(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// For the speech model's session.
    pub(crate) fn token(&self) -> &transcribe_cpp::CancelToken {
        &self.token
    }

    /// For the clean-up's native loop, which reads it between tokens. The
    /// caller holds `self` for as long as the pointer is used.
    pub(crate) fn flag_ptr(&self) -> *const bool {
        self.flag.as_ptr() as *const bool
    }
}

/// A model that can be downloaded and spoken to.
pub struct Model {
    /// Its key in `config.json` (`app.dictate_model`).
    pub key: &'static str,
    pub name: &'static str,
    /// Who made it, as its row names them; the window draws their mark.
    pub maker: &'static str,
    /// What sets it apart from the others, in a few words: with the
    /// languages, one line under the name.
    pub about: &'static str,
    /// The languages it hears, as said on its row.
    pub languages: &'static str,
    pub license: &'static str,
    /// The file it is kept as in `models_dir`.
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

/// The models offered, the heaviest first. **Each hears many languages,
/// tells by itself which is spoken, and writes two mixed in one sentence**
/// (Chinese with English words in it, as the person talks about code). A
/// model that must be told the language (Cohere Transcribe of March 2026)
/// or that garbles a mixed sentence (Nemotron 3.5) or hears no Chinese
/// (Parakeet) is not offered. Cohere Transcribe 2 tells the language by
/// itself, but in a clip under about three seconds that opens with a
/// Chinese word it may take the whole clip for English and write it in
/// English: it is the most exact in one language and on longer speech,
/// Qwen3-ASR on short mixed speech (`scripts/speech-bench.R`). Each is the
/// GGUF build transcribe.cpp's makers publish and test against the
/// original, at the smallest quantization that writes as well as the full
/// one. Whisper's two went in v0.2.0 (`RETIRED`): Cohere Transcribe 2
/// Nano was more exact and many times faster than either.
/// Each is fetched at a fixed commit, so the hash cannot be moved under it.
pub const MODELS: &[Model] = &[
    Model {
        key: "qwen3-asr-1.7b",
        name: "Qwen3-ASR 1.7B",
        maker: "Qwen",
        about: "Best with mixed speech",
        languages: "30 languages",
        license: "Apache 2.0",
        file: "Qwen3-ASR-1.7B-Q5_K_M.gguf",
        url: "https://huggingface.co/handy-computer/Qwen3-ASR-1.7B-gguf/resolve/3555bd238a8572bbace3ebf60d23b036dc0a5dbe/Qwen3-ASR-1.7B-Q5_K_M.gguf",
        sha256: "034c557fe92ff8fcd9a9c041cbdaad347be0a86a58d3a348f63cf3f0180879d0",
        bytes: 1_517_290_464,
    },
    Model {
        key: "cohere-transcribe-2",
        name: "Cohere Transcribe 2",
        maker: "Cohere",
        about: "Most exact in one language",
        languages: "14 languages",
        license: "Apache 2.0",
        file: "cohere-transcribe-2.0-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q4_K_M.gguf",
        sha256: "27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890",
        bytes: 1_404_711_296,
    },
    Model {
        key: "qwen3-asr-0.6b",
        name: "Qwen3-ASR 0.6B",
        maker: "Qwen",
        about: "Nearly as good, faster",
        languages: "30 languages",
        license: "Apache 2.0",
        file: "Qwen3-ASR-0.6B-Q6_K.gguf",
        url: "https://huggingface.co/handy-computer/Qwen3-ASR-0.6B-gguf/resolve/28c66fba077f1359a42b52c55b618a24cdb6e0e7/Qwen3-ASR-0.6B-Q6_K.gguf",
        sha256: "3b051f108f03c0c91bbe1a3b2c1ee15e3ed51e4caec2a48751b01f2a21441cc3",
        bytes: 690_417_824,
    },
    Model {
        key: "cohere-transcribe-2-nano",
        name: "Cohere Transcribe 2 Nano",
        maker: "Cohere",
        about: "Fastest",
        languages: "14 languages",
        license: "Apache 2.0",
        file: "cohere-transcribe-2.0-nano-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q4_K_M.gguf",
        sha256: "96685bb54510d43e6cd7c729d02931a232466721cc4de3cec5d5d4f3438bcf81",
        bytes: 334_728_224,
    },
];

/// The model a new install starts with: the fastest, and the smallest to
/// download.
pub const DEFAULT_MODEL: &str = "cohere-transcribe-2-nano";

/// Models once offered and taken out: their key, name and file. A setting
/// that names one is moved to a model offered and its file deleted
/// (`retire`); the history keeps its name (`name_of`).
pub const RETIRED: &[(&str, &str, &str)] = &[
    ("whisper-large-v3-turbo", "Whisper Large v3 Turbo", "ggml-large-v3-turbo-q5_0.bin"),
    ("whisper-small", "Whisper Small", "whisper-small-Q6_K.gguf"),
];

/// A speech model's name by its key, a retired one's too.
pub fn name_of(key: &str) -> Option<&'static str> {
    model(key).map(|m| m.name).or_else(|| RETIRED.iter().find(|r| r.0 == key).map(|r| r.1))
}

/// The retired models let go, at launch: each one's file deleted with its
/// part, nothing being able to remove them from the window, and a setting
/// that names one moved to the default when it is here, else to the first
/// model here, else to the default, for its row to be downloaded.
pub fn retire() {
    for (_, _, file) in RETIRED {
        let path = models_dir().join(file);
        let _ = fs::remove_file(path.with_extension("part"));
        let _ = fs::remove_file(path);
    }
    let key = crate::config::Config::load().app.dictate_model;
    if RETIRED.iter().any(|r| r.0 == key) {
        let to = model(DEFAULT_MODEL).filter(|m| installed(m)).or_else(|| MODELS.iter().find(|m| installed(m))).map_or(DEFAULT_MODEL, |m| m.key);
        let _ = crate::config::Config::edit(|c| c.app.dictate_model = to.to_string());
    }
}

pub fn model(key: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.key == key)
}

/// How long what dictation wrote is kept (`app.dictate_keep`): the key,
/// its name in Settings, and the days, `None` for always. "off" keeps
/// nothing and lets go of what was kept.
pub const KEEPS: &[(&str, &str, Option<i64>)] = &[
    ("off", "Don't save", Some(0)),
    ("day", "Keep 1 day", Some(1)),
    ("week", "Keep 1 week", Some(7)),
    ("month", "Keep 1 month", Some(30)),
    ("year", "Keep 1 year", Some(365)),
    ("forever", "Keep forever", None),
];

/// What a new install keeps.
pub const DEFAULT_KEEP: &str = "week";

/// A setting's entry in `KEEPS`; one not known is the default's.
pub fn keep(key: &str) -> &'static (&'static str, &'static str, Option<i64>) {
    KEEPS.iter().find(|k| k.0 == key).or_else(|| KEEPS.iter().find(|k| k.0 == DEFAULT_KEEP)).expect("the default is listed")
}

/// One dictation as it was written down, kept on this machine alone.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Said {
    /// When it was written, in seconds since the epoch.
    pub at: i64,
    /// As they were pasted. Empty for a long one no words came of, which has
    /// its recording alone.
    pub words: String,
    /// How long the recording was, in seconds.
    pub secs: f32,
    /// The model that wrote it, by its key.
    pub model: String,
    /// The words as the speech model wrote them, when the clean-up
    /// changed them (`clean`): `words` is what went in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// The recording it was written from. None where there is none: an
    /// entry from before v0.2.1, or one whose file is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound>,
}

/// How a run's failure begins when it is the model that would not load.
pub const NOT_LOADED: &str = "the model would not load";

/// Held for as long as the history's file is read to be written: one is
/// added from the thread that wrote the words down while another is deleted
/// from the window's.
static HISTORY: Mutex<()> = Mutex::new(());

/// The history: a line of JSON a dictation, the oldest first.
pub fn history_file() -> PathBuf {
    paths::dictation_dir().join("history.jsonl")
}

/// The recordings, a file a dictation, each named for its entry
/// (`Sound::id`): `.m4a`, or `GONE` while its entry is deleted and can be
/// put back.
pub fn recordings_dir() -> PathBuf {
    paths::dictation_dir().join("recordings")
}

const GONE: &str = "gone";

/// A recording's file by its name alone.
fn file_name(sound: &Sound, ending: &str) -> Option<String> {
    // The name is read from a file, and is never a way out of the folder.
    let plain = !sound.id.is_empty() && sound.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    plain.then(|| format!("{}.{ending}", sound.id))
}

fn recording(sound: &Sound, ending: &str) -> Option<PathBuf> {
    file_name(sound, ending).map(|name| recordings_dir().join(name))
}

/// The names of all in the recordings' folder, asked of it once.
fn recordings_there() -> std::collections::HashSet<String> {
    fs::read_dir(recordings_dir()).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect()
}

impl Said {
    /// Its recording's file.
    pub fn recording(&self) -> Option<PathBuf> {
        recording(self.sound.as_ref()?, "m4a")
    }
}

/// A recording written for the entry about to be made (`remember`), on the
/// thread that asks. None where nobody speaks in it, or it could not be
/// written: the words are kept without it.
pub fn keep_sound(audio: &[f32]) -> Option<Sound> {
    speech_span(audio)?;
    let sound = Sound { id: chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string(), levels: crate::sound::levels(audio) };
    let path = recording(&sound, "m4a")?;
    match crate::sound::write(&path, audio) {
        Ok(()) => Some(sound),
        Err(e) => {
            eprintln!("kotoba: the recording: {e}");
            None
        }
    }
}

/// A recording whose entry was never made, let go of.
pub fn drop_sound(sound: &Sound) {
    for ending in ["m4a", GONE] {
        if let Some(path) = recording(sound, ending) {
            let _ = fs::remove_file(path);
        }
    }
}

/// The deleted recordings that could still be put back, let go of for good:
/// as the history is closed, and with it the way back.
pub fn drop_deleted() {
    let _one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    for file in fs::read_dir(recordings_dir()).into_iter().flatten().flatten() {
        if file.path().extension().is_some_and(|e| e == GONE) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// At launch: every recording with no entry in the history let go of, but
/// one written since `before`, whose entry is on its way. The history is
/// read a line at a time and nothing kept of a line but the names no file
/// has answered to yet, since what a launch reads whole stays with the
/// process all day; a file is looked at only when no entry names it.
pub fn sweep_recordings(before: std::time::SystemTime) {
    use std::io::BufRead as _;
    #[derive(serde::Deserialize)]
    struct Named {
        sound: Option<Id>,
    }
    #[derive(serde::Deserialize)]
    struct Id {
        id: String,
    }
    let _one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let mut unnamed = recordings_there();
    if unnamed.is_empty() {
        return;
    }
    if let Ok(file) = fs::File::open(history_file()) {
        let (mut lines, mut line) = (std::io::BufReader::new(file), Vec::new());
        loop {
            line.clear();
            match lines.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {}
                // What cannot be read may name any of them.
                Err(_) => return,
            }
            if let Ok(Named { sound: Some(sound) }) = serde_json::from_slice(&line) {
                unnamed.remove(&format!("{}.m4a", sound.id));
            }
        }
    }
    for name in unnamed {
        let path = recordings_dir().join(name);
        if !fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|at| at >= before) {
            let _ = fs::remove_file(path);
        }
    }
}

/// What is kept and still young enough for `keep`, the newest first. One
/// whose recording is not there has none to play.
pub fn history(keep_key: &str) -> Vec<Said> {
    let mut all = read_history();
    let oldest = oldest_kept(keep_key);
    all.retain(|s| s.at >= oldest);
    if all.iter().any(|s| s.sound.is_some()) {
        let there = recordings_there();
        for said in &mut all {
            said.sound = said.sound.take().filter(|s| file_name(s, "m4a").is_some_and(|name| there.contains(&name)));
        }
    }
    all.reverse();
    all
}

/// How many of what is kept now `keep` would let go of.
pub fn would_go(keep_key: &str) -> usize {
    let oldest = oldest_kept(keep_key);
    read_history().iter().filter(|s| s.at < oldest || keep(keep_key).2 == Some(0)).count()
}

/// All of the history deleted, the recordings with it.
pub fn forget_all() -> std::io::Result<()> {
    prune("off")
}

/// How much of the history's end is read for its newest line, in bytes: far
/// more than one dictation.
const LAST_IN: u64 = 128 * 1024;

/// The newest dictation kept with words, from the end of the file alone:
/// what a year has added to it is read only as its sheet opens.
pub fn last(keep_key: &str) -> Option<Said> {
    let oldest = oldest_kept(keep_key);
    let mut f = fs::File::open(history_file()).ok()?;
    let from = f.metadata().ok()?.len().saturating_sub(LAST_IN);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut end = Vec::new();
    f.read_to_end(&mut end).ok()?;
    let end = String::from_utf8_lossy(&end);
    // The first line of a part is the end of one.
    let found = end.lines().skip(usize::from(from > 0)).filter_map(|l| serde_json::from_str::<Said>(l).ok()).filter(|s| s.at >= oldest && !s.words.is_empty()).last();
    // None in the part of it read: a clock set back, or one very long.
    if found.is_none() && from > 0 { history(keep_key).into_iter().find(|s| !s.words.is_empty()) } else { found }
}

/// A dictation added to the history, unless it is kept for no time;
/// what has grown too old goes as it is.
pub fn remember(said: &Said, keep_key: &str) -> std::io::Result<()> {
    if keep(keep_key).2 == Some(0) {
        if let Some(sound) = &said.sound {
            drop_sound(sound);
        }
        return prune(keep_key);
    }
    let one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let path = history_file();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(f, "{}", serde_json::to_string(said).map_err(std::io::Error::other)?)?;
    drop(one);
    prune(keep_key)
}

/// One dictation taken out of the history, and no other line touched. Its
/// recording is set aside for `put_back`, until `drop_deleted`.
pub fn forget(said: &Said) -> std::io::Result<()> {
    let _one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let text = fs::read_to_string(history_file())?;
    let mut lines: Vec<&str> = text.lines().collect();
    if let Some(ix) = lines.iter().position(|l| serde_json::from_str::<Said>(l).is_ok_and(|s| s.at == said.at && s.words == said.words)) {
        lines.remove(ix);
        write_history(&lines)?;
        if let Some((here, gone)) = said.sound.as_ref().and_then(|s| Some((recording(s, "m4a")?, recording(s, GONE)?))) {
            let _ = fs::rename(here, gone);
        }
    }
    Ok(())
}

/// One taken out put back where it was, by its time, its recording with it.
pub fn put_back(said: &Said) -> std::io::Result<()> {
    let _one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let line = serde_json::to_string(said).map_err(std::io::Error::other)?;
    let text = fs::read_to_string(history_file()).unwrap_or_default();
    let mut lines: Vec<&str> = text.lines().collect();
    let ix = lines.iter().position(|l| serde_json::from_str::<Said>(l).is_ok_and(|s| s.at > said.at)).unwrap_or(lines.len());
    lines.insert(ix, &line);
    write_history(&lines)?;
    if let Some((here, gone)) = said.sound.as_ref().and_then(|s| Some((recording(s, "m4a")?, recording(s, GONE)?))) {
        let _ = fs::rename(gone, here);
    }
    Ok(())
}

/// The words a search is made of, in small letters.
pub fn sought(typed: &str) -> Vec<String> {
    typed.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether a dictation has every word sought, in what was written or in
/// what was heard.
pub fn has(said: &Said, sought: &[String]) -> bool {
    let (words, raw) = (said.words.to_lowercase(), said.raw.as_deref().unwrap_or_default().to_lowercase());
    sought.iter().all(|w| words.contains(w.as_str()) || raw.contains(w.as_str()))
}

/// Whether what was written has every word sought, whatever was heard.
pub fn has_words(words: &str, sought: &[String]) -> bool {
    let words = words.to_lowercase();
    sought.iter().all(|w| words.contains(w.as_str()))
}

/// Where the words sought stand in `text`, in its bytes, in order and none
/// over another. A letter whose small form is longer than itself is
/// counted as itself.
pub fn places(text: &str, sought: &[String]) -> Vec<std::ops::Range<usize>> {
    // Asked of every row in sight at every frame, mostly with no search.
    if sought.is_empty() {
        return Vec::new();
    }
    let mut small = String::with_capacity(text.len());
    // For each byte of `small`, where the letter it is of begins in `text`.
    let mut from = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        for l in c.to_lowercase() {
            small.push(l);
            from.resize(small.len(), at);
        }
    }
    from.push(text.len());
    let ends = |at: usize| text[at..].chars().next().map_or(at, |c| at + c.len_utf8());
    let mut found: Vec<std::ops::Range<usize>> = sought.iter().filter(|w| !w.is_empty()).flat_map(|w| small.match_indices(w.as_str()).map(|(at, _)| from[at]..ends(from[at + w.len() - 1]))).collect();
    found.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for r in found {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// What was heard that is not in what was written after it: the parts of
/// `raw` post-processing took out or wrote another way, in its bytes. Words
/// are compared whole, in any capitals, and Chinese and Japanese by the
/// letter.
pub fn changed(raw: &str, words: &str) -> Vec<std::ops::Range<usize>> {
    fn cut(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
        let mut out: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        let mut open = false;
        for (at, c) in text.char_indices() {
            let end = at + c.len_utf8();
            let joins = (c.is_alphanumeric() || c == '\'' || c == '’') && !unspaced(c);
            match out.last_mut() {
                Some(last) if joins && open => {
                    last.0.end = end;
                    last.1.extend(c.to_lowercase());
                }
                _ if c.is_whitespace() => {}
                _ => out.push((at..end, c.to_lowercase().collect())),
            }
            open = joins;
        }
        out
    }
    let (raw, words) = (cut(raw), cut(words));
    let of = |all: &[(std::ops::Range<usize>, String)]| all.iter().map(|w| w.1.clone()).collect::<Vec<_>>();
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &of(&raw), &of(&words)) {
        if op.tag() == similar::DiffTag::Equal || op.old_range().is_empty() {
            continue;
        }
        let old = op.old_range();
        out.push(raw[old.start].0.start..raw[old.end - 1].0.end);
    }
    out
}

/// Whether a letter is of a writing with no spaces in it: Chinese, Japanese,
/// and the wide marks of both.
pub fn unspaced(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{312f}' | '\u{3190}'..='\u{a4cf}' | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff01}'..='\u{ff9f}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether a space goes before `words`, put after `before`: two dictations
/// in a row are two sentences, and a writing with spaces has one between
/// them. None after a line's start, a space or an opening bracket, none
/// beside Chinese or Japanese, none before a mark that closes, and none
/// after a sign that may be part of what comes next (a slash, an at sign).
pub fn spaced(before: &str, words: &str) -> bool {
    let Some(first) = words.chars().next() else { return false };
    let mut back = before.chars().rev();
    let Some(last) = back.next() else { return false };
    if unspaced(first) || unspaced(last) || first.is_whitespace() || matches!(first, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '…' | '%' | '’' | '”' | '»') {
        return false;
    }
    match last {
        // One sign for both ends: it closes after a letter or a mark.
        '"' | '\'' | '*' | '_' | '`' => back.next().is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '[' | '{')),
        '.' | ',' | '!' | '?' | ';' | ':' | '…' | ')' | ']' | '}' | '%' | '°' | '’' | '”' | '»' => true,
        c => c.is_alphanumeric(),
    }
}

fn write_history(lines: &[&str]) -> std::io::Result<()> {
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    paths::write_atomic(&history_file(), out.as_bytes())
}

/// Lets go of what `keep` no longer keeps, words and recordings: all of it
/// for "off".
pub fn prune(keep_key: &str) -> std::io::Result<()> {
    let _one = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let path = history_file();
    if keep(keep_key).2 == Some(0) {
        match fs::remove_dir_all(recordings_dir()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    // Kept for good, nothing is ever too old.
    if keep(keep_key).2.is_none() {
        return Ok(());
    }
    let oldest = oldest_kept(keep_key);
    // Every line's time, and nothing else of it: asked after each dictation,
    // when nothing is too old but once in a while. Not the first alone, since
    // a clock may have been set back.
    #[derive(serde::Deserialize)]
    struct At {
        at: i64,
    }
    let text = fs::read_to_string(&path).unwrap_or_default();
    if text.lines().filter_map(|l| serde_json::from_str::<At>(l).ok()).all(|s| s.at >= oldest) {
        return Ok(());
    }
    drop(text);
    let all = read_history();
    let kept = all.iter().filter(|s| s.at >= oldest).map(|s| serde_json::to_string(s).map_err(std::io::Error::other)).collect::<Result<Vec<_>, _>>()?;
    write_history(&kept.iter().map(String::as_str).collect::<Vec<_>>())?;
    all.iter().filter(|s| s.at < oldest).filter_map(|s| s.sound.as_ref()).for_each(drop_sound);
    Ok(())
}

fn read_history() -> Vec<Said> {
    fs::read_to_string(history_file()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn oldest_kept(keep_key: &str) -> i64 {
    match keep(keep_key).2 {
        Some(days) => chrono::Utc::now().timestamp() - days * 86_400,
        None => i64::MIN,
    }
}

pub fn models_dir() -> PathBuf {
    paths::models_dir()
}

pub fn path_of(m: &Model) -> PathBuf {
    models_dir().join(m.file)
}

/// Whether the model is here, whole: a download still under way is a
/// `.part` beside it.
pub fn installed(m: &Model) -> bool {
    fs::metadata(path_of(m)).is_ok_and(|st| st.len() == m.bytes)
}

/// The model to use: the one chosen when it is here, else the first one
/// that is. None when no model has been downloaded.
pub fn chosen(key: &str) -> Option<&'static Model> {
    model(key).filter(|m| installed(m)).or_else(|| MODELS.iter().find(|m| installed(m)))
}

/// Take the model off the disk, and out of memory.
pub fn remove(m: &Model) -> Result<(), String> {
    engine::let_go();
    let _ = fs::remove_file(path_of(m).with_extension("part"));
    match fs::remove_file(path_of(m)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Download the model, `got` counting the bytes as they come. A download
/// stopped (`stop`) or cut off goes on from where it was the next time.
/// The file takes its name only once its SHA-256 is the one expected.
pub fn download(m: &Model, got: &AtomicU64, stop: &AtomicBool) -> Result<(), String> {
    if installed(m) {
        return Ok(());
    }
    fs::create_dir_all(models_dir()).map_err(|e| e.to_string())?;
    let part = path_of(m).with_extension("part");
    let mut hash = Sha256::new();
    let mut have = 0u64;
    // What a download cut off left is hashed again first: the hash is of
    // the whole file.
    if let Ok(mut f) = fs::File::open(&part) {
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            have += n as u64;
        }
    }
    if have > m.bytes {
        let _ = fs::remove_file(&part);
        return download(m, got, stop);
    }
    got.store(have, Ordering::Relaxed);
    if have < m.bytes {
        let agent = ureq::AgentBuilder::new().redirects(8).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).user_agent(&format!("kotoba/{}", env!("CARGO_PKG_VERSION"))).build();
        let mut req = agent.get(m.url);
        if have > 0 {
            req = req.set("Range", &format!("bytes={have}-"));
        }
        let response = req.call().map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("the server answered {code}"),
            ureq::Error::Transport(t) => match t.kind() {
                ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io => "no network".to_string(),
                _ => t.to_string(),
            },
        })?;
        // A server that sends the whole file again is taken from the start.
        if have > 0 && response.status() != 206 {
            hash = Sha256::new();
            have = 0;
            got.store(0, Ordering::Relaxed);
            let _ = fs::remove_file(&part);
        }
        let mut out = fs::OpenOptions::new().create(true).append(true).open(&part).map_err(|e| e.to_string())?;
        let mut body = response.into_reader();
        let mut buf = vec![0u8; 1 << 18];
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("stopped".into());
            }
            let n = body.read(&mut buf).map_err(|_| "the download was cut off".to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            hash.update(&buf[..n]);
            have += n as u64;
            got.store(have, Ordering::Relaxed);
        }
        out.sync_all().map_err(|e| e.to_string())?;
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if have != m.bytes || digest != m.sha256 {
        let _ = fs::remove_file(&part);
        return Err("the file that came was not the model".into());
    }
    fs::rename(&part, path_of(m)).map_err(|e| e.to_string())
}

/// Interleaved samples at any rate, as one channel at `RATE`: the
/// channels that carry sound averaged, then taken at the new rate by
/// straight lines between the old samples. Speech has nothing above
/// 8 kHz worth the cost of a better filter.
///
/// A channel twenty decibels or more under the loudest is left out: an
/// audio interface gives its microphone on one input and next to nothing
/// on the others, and averaged with them the voice came in at a half or
/// a quarter of its loudness, too quiet to be taken for one.
pub fn to_whisper(samples: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let channels = channels.max(1);
    let power: Vec<f32> = (0..channels).map(|c| samples.iter().skip(c).step_by(channels).map(|s| s * s).sum()).collect();
    let most = power.iter().copied().fold(0.0, f32::max);
    let live: Vec<usize> = (0..channels).filter(|c| power[*c] >= most * 0.01).collect();
    let mono: Vec<f32> = samples.chunks(channels).map(|c| live.iter().filter_map(|i| c.get(*i)).sum::<f32>() / live.len() as f32).collect();
    if rate == RATE || mono.is_empty() {
        return mono;
    }
    let step = rate as f64 / RATE as f64;
    let n = (mono.len() as f64 / step).floor() as usize;
    (0..n)
        .map(|i| {
            let at = i as f64 * step;
            let (j, t) = (at.floor() as usize, (at - at.floor()) as f32);
            let a = mono[j];
            let b = *mono.get(j + 1).unwrap_or(&a);
            a + (b - a) * t
        })
        .collect()
}

/// A WAV file's samples (PCM, 16 bits), its channels and its rate: for
/// a recording handed in in place of the microphone (`kotoba-core dictate
/// file`, the probe's `dictate:file:`).
pub fn wav_samples(bytes: &[u8]) -> Option<(Vec<f32>, usize, u32)> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..(at + 8 + len).min(bytes.len()))?;
        if id == b"fmt " && body.len() >= 16 {
            let channels = u16::from_le_bytes([body[2], body[3]]) as usize;
            let rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            format = (bits == 16).then_some((channels, rate));
        } else if id == b"data" {
            let (channels, rate) = format?;
            let samples = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / i16::MAX as f32).collect();
            return Some((samples, channels, rate));
        }
        at += 8 + len + (len & 1);
    }
    None
}

/// How loud a stretch is: its root mean square, about 0.01 for a quiet
/// room and 0.1 for speech close by.
pub fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Where in a recording someone speaks: the stretch from the first
/// moment loud enough to be a voice to the last, with a little room each
/// side, or None when there is none. A model must never be handed a
/// recording without a voice: a model may write words for silence or a
/// room's hum, as Whisper, taught on videos' subtitles, wrote the line
/// such a video ends on ("Thank you.", "ご視聴ありがとうございました").
///
/// A voice is a stretch well above the room's own level (the quietest
/// tenth of the recording) and above `QUIET` whatever the room, lasting
/// `SPOKEN` in all: a key pressed or a cough is shorter. Well above is
/// two and a half times a room's level, and in a quiet room four times,
/// up to `CLEAR`: a quiet room's hiss rising and falling threefold was
/// taken for a voice.
pub fn speech_span(audio: &[f32]) -> Option<std::ops::Range<usize>> {
    let frame = RATE as usize * 3 / 100;
    let levels: Vec<f32> = audio.chunks(frame).map(loudness).collect();
    if levels.is_empty() {
        return None;
    }
    let mut sorted = levels.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let room = sorted[sorted.len() / 10];
    let over = (room * 2.5).max((room * 4.0).min(CLEAR)).max(QUIET);
    let loud: Vec<usize> = levels.iter().enumerate().filter(|(_, l)| **l > over).map(|(i, _)| i).collect();
    if (loud.len() * frame) < (SPOKEN * RATE as f32) as usize {
        return None;
    }
    let pad = RATE as usize * 3 / 10;
    let start = (loud[0] * frame).saturating_sub(pad);
    let end = ((loud[loud.len() - 1] + 1) * frame + pad).min(audio.len());
    Some(start..end)
}

/// Under this no moment is a voice, however quiet the room. Above it, a
/// voice is told by how far it stands over its room: at 0.008 a quiet
/// microphone's voice, ten times its room, was not one, and its softer
/// words at the end were cut off.
pub const QUIET: f32 = 0.003;
/// Loud enough to be a voice over any quiet room.
pub const CLEAR: f32 = 0.008;
/// How long a voice is loud, in seconds, before it is taken for one.
pub const SPOKEN: f32 = 0.25;


/// A microphone the Mac has: the system's id for it, which outlives
/// unplugging it and a restart, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

pub use engine::{microphones, prepare, release_idle, system_microphone, transcribe, unload, Recorder};

/// Elsewhere dictation has no microphone yet.




mod engine {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::{loudness, path_of, pieces, speech_span, to_whisper, Microphone, Model, RATE};

    /// Every microphone the Mac has now, as the system lists them.
    pub fn microphones() -> Vec<Microphone> {
        let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
        devices.filter_map(|d| Some(Microphone { id: d.id().ok()?.to_string(), name: d.to_string() })).collect()
    }

    /// The name of the microphone the system has for input (System
    /// Settings, Sound, Input), when it has one.
    pub fn system_microphone() -> Option<String> {
        cpal::default_host().default_input_device().map(|d| d.to_string())
    }

    /// The microphone by its id (`Microphone::id`), or the system's when
    /// it names none or that one is not connected.
    fn microphone(id: &str) -> Option<cpal::Device> {
        let host = cpal::default_host();
        let chosen = (!id.is_empty()).then(|| host.input_devices().ok()?.find(|d| d.id().is_ok_and(|i| i.to_string() == id))).flatten();
        chosen.or_else(|| host.default_input_device())
    }

    /// The microphone, listened to until `finish`. The stream lives on a
    /// thread of its own, as the system's audio object must stay on the
    /// thread that made it.
    pub struct Recorder {
        stop: mpsc::Sender<()>,
        done: mpsc::Receiver<(Vec<f32>, usize, u32)>,
        level: Arc<AtomicU32>,
    }

    impl Recorder {
        /// Start listening, on the microphone `mic` names (`microphone`).
        /// The first time, the system asks the person whether Kotoba may
        /// use the microphone.
        pub fn start(mic: &str) -> Result<Recorder, String> {
            let mic = mic.to_string();
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let (done_tx, done_rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            let level = Arc::new(AtomicU32::new(0));
            let meter = Arc::clone(&level);
            thread::Builder::new()
                .name("kotoba-mic".into())
                .spawn(move || {
                    let heard: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
                    let open = || -> Result<(cpal::Stream, usize, u32), String> {
                        let device = microphone(&mic).ok_or("no microphone")?;
                        let config = device.default_input_config().map_err(|e| e.to_string())?;
                        let (channels, rate) = (config.channels() as usize, config.sample_rate());
                        // Which one, for whoever asks why it heard nothing.
                        eprintln!("kotoba: listening to {device} ({channels} channels at {rate} Hz)");
                        let into = Arc::clone(&heard);
                        let meter = Arc::clone(&meter);
                        let take = move |data: &[f32]| {
                            meter.store(loudness(data).to_bits(), Ordering::Relaxed);
                            into.lock().unwrap().extend_from_slice(data);
                        };
                        let err = |e: cpal::Error| eprintln!("kotoba: the microphone: {e}");
                        let stream = match config.sample_format() {
                            cpal::SampleFormat::F32 => device.build_input_stream(config.config(), move |d: &[f32], _: &_| take(d), err, None),
                            cpal::SampleFormat::I16 => device.build_input_stream(config.config(), move |d: &[i16], _: &_| take(&d.iter().map(|s| *s as f32 / i16::MAX as f32).collect::<Vec<_>>()), err, None),
                            cpal::SampleFormat::I32 => device.build_input_stream(config.config(), move |d: &[i32], _: &_| take(&d.iter().map(|s| *s as f32 / i32::MAX as f32).collect::<Vec<_>>()), err, None),
                            other => return Err(format!("the microphone gives {other} samples")),
                        }
                        .map_err(|e| e.to_string())?;
                        stream.play().map_err(|e| e.to_string())?;
                        Ok((stream, channels, rate))
                    };
                    match open() {
                        Ok((stream, channels, rate)) => {
                            let _ = ready_tx.send(Ok(()));
                            let _ = stop_rx.recv();
                            drop(stream);
                            let samples = std::mem::take(&mut *heard.lock().unwrap());
                            let _ = done_tx.send((samples, channels, rate));
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
            ready_rx.recv().map_err(|_| "the microphone did not start".to_string())??;
            Ok(Recorder { stop: stop_tx, done: done_rx, level })
        }

        /// A recorder with no microphone behind it, for a probe of the
        /// window: its loudness rises and falls as a voice's does, and what
        /// it heard is `audio`.
        pub fn pretend(audio: Vec<f32>) -> Recorder {
            let (stop, stop_rx) = mpsc::channel::<()>();
            let (done_tx, done) = mpsc::channel();
            let level = Arc::new(AtomicU32::new(0));
            let meter = Arc::clone(&level);
            thread::spawn(move || {
                let at = Instant::now();
                while stop_rx.recv_timeout(Duration::from_millis(40)).is_err() {
                    let t = at.elapsed().as_secs_f32();
                    meter.store((0.045 * ((t * 7.0).sin().abs() * (t * 1.3).sin().abs())).to_bits(), Ordering::Relaxed);
                }
                let _ = done_tx.send((audio, 1, RATE));
            });
            Recorder { stop, done, level }
        }

        /// How loud the last moment was (`loudness`).
        pub fn level(&self) -> f32 {
            f32::from_bits(self.level.load(Ordering::Relaxed))
        }

        /// Stop listening: what was heard, as the models take it.
        pub fn finish(self) -> Vec<f32> {
            let _ = self.stop.send(());
            self.done.recv_timeout(Duration::from_secs(5)).map(|(s, c, r)| to_whisper(&s, c, r)).unwrap_or_default()
        }
    }

    /// The model loaded, by its file, and when it was last used. Loading
    /// takes a second or two, so it stays in memory between dictations
    /// and is let go after a while unused (`release_idle`).
    static LOADED: Mutex<Option<(String, transcribe_cpp::Model, Instant)>> = Mutex::new(None);

    /// Held for as long as a model writes. A run's session holds the model
    /// too, and some models can only be stopped between runs (Qwen3-ASR),
    /// so `unload` waits here for it, or the process exits holding the
    /// GPU's memory; and a dictation stopped by Escape is over before the
    /// next one starts.
    static RUN: Mutex<()> = Mutex::new(());

    /// Set by `unload`: no model is loaded after it. A model loaded ahead
    /// (`prepare`) could otherwise begin after the quit let the models go.
    static CLOSED: AtomicBool = AtomicBool::new(false);

    /// Let the model go for good. Before the process exits, always: Metal's
    /// device is torn down at exit, and ggml aborts the process if a model
    /// still holds its memory then. Nothing loads after it.
    pub fn unload() {
        CLOSED.store(true, Ordering::SeqCst);
        let_go();
    }

    /// Let the model go now, to be loaded again when next used (a model
    /// removed).
    pub(crate) fn let_go() {
        let _run = RUN.lock().unwrap_or_else(|e| e.into_inner());
        *LOADED.lock().unwrap() = None;
    }

    /// Let the model go when it has not been used for `after`.
    pub fn release_idle(after: Duration) {
        let mut g = LOADED.lock().unwrap();
        if g.as_ref().is_some_and(|(_, _, at)| at.elapsed() > after) {
            *g = None;
        }
    }

    /// The model loaded ahead of `transcribe`: called as dictation starts
    /// listening, so the words are written down as soon as it stops.
    /// Blocking: a second or two the first time, nothing once it is done.
    pub fn prepare(m: &Model) -> Result<(), String> {
        loaded(m).map(drop)
    }

    fn loaded(m: &Model) -> Result<transcribe_cpp::Model, String> {
        let mut g = LOADED.lock().unwrap();
        if CLOSED.load(Ordering::SeqCst) {
            return Err("Kotoba is quitting".into());
        }
        if let Some((file, model, at)) = g.as_mut() {
            if file == m.file {
                *at = Instant::now();
                return Ok(model.clone());
            }
        }
        // The library says a great deal on stderr; this sends it nowhere.
        transcribe_cpp::disable_logging();
        *g = None;
        let model = transcribe_cpp::Model::load(path_of(m)).map_err(|e| format!("{}: {e}", super::NOT_LOADED))?;
        *g = Some((m.file.to_string(), model.clone(), Instant::now()));
        Ok(model)
    }

    /// The words in `audio` (one channel at `RATE`), in the languages they
    /// were spoken in, told apart by the model. Empty when nothing was
    /// said. Blocking: a second or two for a minute of speech on Apple
    /// silicon.
    pub fn transcribe(m: &Model, audio: &[f32], terms: &[String], stop: &super::Stop) -> Result<String, String> {
        let _run = RUN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(span) = speech_span(audio) else {
            return Ok(String::new());
        };
        // Only where someone spoke, and no less than a second, which is
        // the least some models take.
        let mut audio = audio[span].to_vec();
        if audio.len() < RATE as usize + RATE as usize / 10 {
            audio.resize(RATE as usize + RATE as usize / 10, 0.0);
        }
        let model = loaded(m)?;
        let longest = model.capabilities().map(|c| c.max_audio_ms).unwrap_or(0);
        let mut session = model.session().map_err(|e| e.to_string())?;
        session.set_cancel_token(stop.token());
        // The person's terms, for the model to hear them as they are
        // spelled (`spell` makes sure of it after).
        let options = transcribe_cpp::RunOptions { vocabulary: terms.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(), ..Default::default() };
        // A model that takes no more than so long at a time is handed the
        // speech in pieces cut where it is quietest.
        let mut words = String::new();
        for piece in pieces(&audio, longest) {
            if stop.stopped() {
                break;
            }
            let text = session.run(piece, &options).map_err(|e| e.to_string())?.text;
            let text = text.trim();
            if !text.is_empty() {
                if !words.is_empty() && !text.starts_with(|c: char| c > '\u{2fff}') {
                    words.push(' ');
                }
                words.push_str(text);
            }
        }
        Ok(super::wide_punctuation(&words))
    }
}

/// The terms typed in one go: apart where there is a comma or a space,
/// and a term of two words or more in quotes ("Acme Cloud").
pub fn terms_in(typed: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut term = String::new();
    let mut quoted: Option<char> = None;
    for c in typed.chars().chain(std::iter::once(',')) {
        match (quoted, c) {
            (Some(close), c) if c == close => quoted = None,
            (Some(_), c) => term.push(c),
            (None, '"') => quoted = Some('"'),
            (None, '“') => quoted = Some('”'),
            (None, c) if c == ',' || c == '，' || c == '、' || c == ';' || c == '；' || c.is_whitespace() => {
                let t = term.split_whitespace().collect::<Vec<_>>().join(" ");
                if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
                    out.push(t);
                }
                term.clear();
            }
            (None, c) => term.push(c),
        }
    }
    // A quote never closed holds the rest.
    let t = term.split_whitespace().collect::<Vec<_>>().join(" ");
    if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
        out.push(t);
    }
    out
}

/// Punctuation after a Chinese or Japanese character in the wide form the
/// language writes it in (`，` `？` `！` `：` `；` `。`, and `、` for a comma
/// in Japanese), with no space after it. Cohere Transcribe writes Chinese
/// with ASCII commas and question marks in half of what it hears. A full
/// stop is only taken where a sentence ends, not in an ellipsis; a mark
/// after a Latin letter or a digit is left alone ("用Python, 很快" keeps
/// its comma).
pub fn wide_punctuation(words: &str) -> String {
    fn cjk(c: char) -> bool {
        matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2ffff}')
    }
    let japanese = words.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
    let chars: Vec<char> = words.chars().collect();
    let mut out = String::with_capacity(words.len());
    let mut last = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let wide = if last.is_some_and(cjk) {
            match c {
                ',' if japanese => Some('、'),
                ',' => Some('，'),
                '?' => Some('？'),
                '!' => Some('！'),
                ':' => Some('：'),
                ';' => Some('；'),
                '.' if next.is_none_or(|n| n.is_whitespace() || cjk(n)) => Some('。'),
                _ => None,
            }
        } else {
            None
        };
        match wide {
            Some(w) => {
                out.push(w);
                last = Some(w);
                i += 1;
                while chars.get(i).is_some_and(|c| *c == ' ') {
                    i += 1;
                }
            }
            None => {
                out.push(c);
                last = Some(c);
                i += 1;
            }
        }
    }
    out
}

/// The person's terms written as they saved them, wherever the words have
/// one in other capitals, or split by a space or a hyphen ("Data down"
/// is "datadown", "kes-trel" "Kestrel"). A term is a whole word or
/// words, Chinese around it or not; one in Chinese or Japanese may sit
/// inside others. The longest
/// term is tried first.
pub fn spell(words: &str, terms: &[String]) -> String {
    found(words, terms).into_iter().map(|(said, term)| term.unwrap_or(said)).collect()
}

/// The words the person never wants written left out of `words`, found
/// as `spell` finds a term: whole words, in any capitals. What a word
/// leaves behind goes with it: the comma after one that began a sentence
/// or a clause, the space before the next word; and a sentence whose
/// first word went begins with a capital again when it had one.
pub fn avoid(words: &str, avoided: &[String]) -> String {
    let ends_sentence = |s: &str| s.trim_end().chars().last().is_none_or(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？'));
    let ends_clause = |s: &str| ends_sentence(s) || s.trim_end().chars().last().is_some_and(|c| matches!(c, ',' | ';' | ':' | '，' | '、' | '；' | '：'));
    let mut out = String::with_capacity(words.len());
    // After a word left out: whether its comma goes too, and whether the
    // next letter is made a capital.
    let mut cut: Option<(bool, bool)> = None;
    for (said, hit) in found(words, avoided) {
        if hit.is_some() {
            let capital = ends_sentence(&out) && said.chars().next().is_some_and(char::is_uppercase);
            let comma = ends_clause(&out);
            cut = Some(match cut {
                Some((c, cap)) => (c || comma, cap || capital),
                None => (comma, capital),
            });
            continue;
        }
        let mut text = said.as_str();
        // A clause that lost its last word loses its comma: "works, you
        // know." is "works."
        let comma_left = |out: &mut String| {
            let kept = out.trim_end().len();
            if out[..kept].ends_with([',', '，', '、']) {
                out.truncate(kept);
                out.pop();
            }
        };
        if cut.is_some() && text.trim_start().starts_with(['.', '!', '?', '。', '！', '？']) {
            comma_left(&mut out);
        }
        if let Some((comma, capital)) = cut.take() {
            if comma {
                let rest = text.trim_start();
                if let Some(c) = rest.chars().next().filter(|c| matches!(c, ',' | '，' | '、')) {
                    text = rest[c.len_utf8()..].trim_start();
                }
            }
            if capital {
                if let Some((at, c)) = text.char_indices().find(|(_, c)| !c.is_whitespace()) {
                    if c.is_lowercase() {
                        out.push_str(&text[..at]);
                        out.extend(c.to_uppercase());
                        text = &text[at + c.len_utf8()..];
                    }
                }
            }
        }
        out.push_str(text);
    }
    if cut.is_some() {
        let kept = out.trim_end().len();
        out.truncate(kept);
        if out.ends_with([',', '，', '、']) {
            out.pop();
        }
    }
    // The spaces a word left: one between words, none before a mark.
    let mut tidy = String::with_capacity(out.len());
    for c in out.chars() {
        if c == ' ' && (tidy.is_empty() || tidy.ends_with(' ')) {
            continue;
        }
        if matches!(c, ',' | '.' | '!' | '?' | ';' | ':' | '，' | '。' | '！' | '？' | '、') && tidy.ends_with(' ') {
            tidy.pop();
        }
        tidy.push(c);
    }
    tidy.trim_end().to_string()
}

/// `words` cut into what was said and where a term is: each piece as it
/// was said, with the term it is when it is one.
fn found(words: &str, terms: &[String]) -> Vec<(String, Option<String>)> {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let gap = |c: char| c == ' ' || c == '-' || c == '\u{a0}';
    let wide = |c: char| ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ac00}'..='\u{d7af}').contains(&c) || ('\u{f900}'..='\u{faff}').contains(&c);
    let mut keys: Vec<(Vec<char>, &str, bool)> = terms.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).map(|t| (t.chars().filter(|c| !gap(*c)).map(lower).collect::<Vec<_>>(), t, t.chars().any(wide))).collect();
    keys.sort_by_key(|(k, _, _)| std::cmp::Reverse(k.len()));
    let chars: Vec<char> = words.chars().collect();
    // Where the key ends when the words from `at` are it, a space or a
    // hyphen allowed between two of its letters.
    let ends = |at: usize, key: &[char]| -> Option<usize> {
        let mut j = at;
        for (n, k) in key.iter().enumerate() {
            if n > 0 && chars.get(j).is_some_and(|c| gap(*c)) && chars.get(j + 1).is_some_and(|c| lower(*c) == *k) {
                j += 1;
            }
            if lower(*chars.get(j)?) != *k {
                return None;
            }
            j += 1;
        }
        Some(j)
    };
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    while i < chars.len() {
        // Chinese beside a Latin term is no part of it: "在kotoba里".
        let letter = |c: &char| c.is_alphanumeric() && !wide(*c);
        let joined = i > 0 && letter(&chars[i - 1]);
        let hit = keys.iter().find_map(|(key, term, wide)| {
            if joined && !wide {
                return None;
            }
            let end = ends(i, key)?;
            (*wide || !chars.get(end).is_some_and(letter)).then_some((end, *term))
        });
        match hit {
            Some((end, term)) => {
                if !plain.is_empty() {
                    out.push((std::mem::take(&mut plain), None));
                }
                out.push((chars[i..end].iter().collect(), Some(term.to_string())));
                i = end;
            }
            None => {
                plain.push(chars[i]);
                i += 1;
            }
        }
    }
    if !plain.is_empty() {
        out.push((plain, None));
    }
    out
}

/// The speech cut into pieces no longer than `longest_ms` (none when it is
/// 0), each cut at the quietest moment of the last few seconds before the
/// limit, so no word is split.
pub fn pieces(audio: &[f32], longest_ms: i64) -> Vec<&[f32]> {
    let most = if longest_ms > 0 { (longest_ms as usize * RATE as usize / 1000).saturating_sub(RATE as usize / 2) } else { usize::MAX };
    let mut out = Vec::new();
    let mut at = 0;
    while audio.len() - at > most {
        let window = RATE as usize * 4;
        let frame = RATE as usize / 50;
        let from = at + most.saturating_sub(window);
        let cut = (from..at + most - frame).step_by(frame).min_by(|a, b| loudness(&audio[*a..*a + frame]).total_cmp(&loudness(&audio[*b..*b + frame]))).unwrap_or(at + most);
        out.push(&audio[at..cut]);
        at = cut;
    }
    out.push(&audio[at..]);
    out
}

/// What a dictation key that is modifiers alone is kept as in the
/// config, before the tap's key: `tap:right-cmd`. Any other key is a
/// binding gpui takes (`secondary-shift-d`).
pub const TAP_PREFIX: &str = "tap:";

/// A modifier key tapped alone as dictation's key: one of the right
/// side's (the left ones are in every shortcut), Fn, or two together.
/// gpui binds a key with modifiers, never modifiers alone, so these are
/// chosen from a list and watched for by `TapWatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tap {
    /// As kept in the config, after `TAP_PREFIX`.
    pub key: &'static str,
    /// As the window writes it, in the Mac's signs (🌐 is Fn's), a pair
    /// with a "+" between.
    pub signs: &'static str,
    /// What has to have been held, and nothing else.
    want: Want,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// These keys, on this side.
    Keys(u16),
    /// These kinds of key, on either side.
    Kinds(u8),
}

/// The modifiers held, a bit a key: `held_from_mac` reads them.
pub const L_CTRL: u16 = 1;
pub const R_CTRL: u16 = 1 << 1;
pub const L_ALT: u16 = 1 << 2;
pub const R_ALT: u16 = 1 << 3;
pub const L_SHIFT: u16 = 1 << 4;
pub const R_SHIFT: u16 = 1 << 5;
pub const L_CMD: u16 = 1 << 6;
pub const R_CMD: u16 = 1 << 7;
pub const FN: u16 = 1 << 8;

const CTRL: u8 = 1;
const ALT: u8 = 1 << 1;
const SHIFT: u8 = 1 << 2;
const CMD: u8 = 1 << 3;
const FN_KIND: u8 = 1 << 4;

/// The taps offered, as the Mac orders its signs (⌃⌥⇧⌘): the keys
/// alone, then the pairs.
pub const TAPS: &[Tap] = &[
    Tap { key: "right-cmd", signs: "Right ⌘", want: Want::Keys(R_CMD) },
    Tap { key: "right-alt", signs: "Right ⌥", want: Want::Keys(R_ALT) },
    Tap { key: "right-shift", signs: "Right ⇧", want: Want::Keys(R_SHIFT) },
    Tap { key: "right-ctrl", signs: "Right ⌃", want: Want::Keys(R_CTRL) },
    Tap { key: "fn", signs: "Fn 🌐", want: Want::Keys(FN) },
    Tap { key: "alt-cmd", signs: "⌥ + ⌘", want: Want::Kinds(ALT | CMD) },
    Tap { key: "ctrl-cmd", signs: "⌃ + ⌘", want: Want::Kinds(CTRL | CMD) },
    Tap { key: "ctrl-alt", signs: "⌃ + ⌥", want: Want::Kinds(CTRL | ALT) },
    Tap { key: "shift-cmd", signs: "⇧ + ⌘", want: Want::Kinds(SHIFT | CMD) },
    Tap { key: "alt-shift", signs: "⌥ + ⇧", want: Want::Kinds(ALT | SHIFT) },
    Tap { key: "ctrl-shift", signs: "⌃ + ⇧", want: Want::Kinds(CTRL | SHIFT) },
];

impl Tap {
    /// Whether these keys, held together at most, are this tap.
    pub fn is(&self, held: u16) -> bool {
        match self.want {
            Want::Keys(keys) => held == keys,
            Want::Kinds(kinds) => kinds_of(held) == kinds,
        }
    }

    /// Two keys together, not one alone.
    pub fn pair(&self) -> bool {
        matches!(self.want, Want::Kinds(_))
    }
}

/// The tap a dictation key names, when it names one.
pub fn tap(key: &str) -> Option<&'static Tap> {
    let key = key.strip_prefix(TAP_PREFIX)?;
    TAPS.iter().find(|t| t.key == key)
}

/// The F keys a dictation key can be pressed alone: as many as the Mac
/// has codes for. A binding of one of them alone is `f1` to `f20`.
pub const F_KEYS: u8 = 20;

/// The F key a dictation key is alone (`f13` is 13), when it is one.
pub fn f_key(key: &str) -> Option<u8> {
    let n = key.strip_prefix('f')?;
    if n.starts_with('0') {
        return None;
    }
    n.parse().ok().filter(|n| (1..=F_KEYS).contains(n))
}

fn kinds_of(held: u16) -> u8 {
    let mut kinds = 0;
    for (keys, kind) in [(L_CTRL | R_CTRL, CTRL), (L_ALT | R_ALT, ALT), (L_SHIFT | R_SHIFT, SHIFT), (L_CMD | R_CMD, CMD), (FN, FN_KIND)] {
        if held & keys != 0 {
            kinds |= kind;
        }
    }
    kinds
}

/// The modifiers held, from the flags of a Mac's key event
/// (`NSEvent.modifierFlags`). The flags for a kind of key say it is
/// held and the device's bits say on which side; a keyboard that gives
/// no side has it count as the left, so it never makes a right-hand tap.
/// Caps Lock is not a modifier here.
pub fn held_from_mac(flags: u64) -> u16 {
    // NSEventModifierFlag* and the NX_DEVICE*KEYMASK bits.
    const SIDES: [(u64, u64, u64, u16, u16); 4] = [
        (1 << 18, 0x0001, 0x2000, L_CTRL, R_CTRL),
        (1 << 19, 0x0020, 0x0040, L_ALT, R_ALT),
        (1 << 17, 0x0002, 0x0004, L_SHIFT, R_SHIFT),
        (1 << 20, 0x0008, 0x0010, L_CMD, R_CMD),
    ];
    let mut held = 0;
    for (kind, left, right, l, r) in SIDES {
        if flags & kind == 0 {
            continue;
        }
        if flags & right != 0 {
            held |= r;
        }
        if flags & left != 0 || flags & right == 0 {
            held |= l;
        }
    }
    if flags & (1 << 23) != 0 {
        held |= FN;
    }
    held
}

/// How long a tap may last, from the first key down to the last one let go.
pub const TAP_WITHIN: std::time::Duration = std::time::Duration::from_millis(600);

/// Watches the modifiers for a tap: keys pressed with nothing held and
/// let go with no other key or click among them. It goes on the keys
/// held at most, so ⌥ then ⌘, let go in any order, is ⌥⌘, and ⌘ that was
/// part of ⌘C is no tap. Nor is one held past `TAP_WITHIN`: a hand that rests
/// on ⌘ over a shortcut it then lets be is not asking for anything.
#[derive(Debug, Default, Clone)]
pub struct TapWatch {
    since: Option<std::time::Instant>,
    held: u16,
    most: u16,
    spoiled: bool,
    /// The Mac's count of presses as the first modifier went down.
    presses: u32,
}

impl TapWatch {
    /// The modifiers held now. True when this lets go of a tap of `tap`.
    pub fn flags(&mut self, held: u16, tap: &Tap) -> bool {
        self.flags_at(held, tap, std::time::Instant::now())
    }

    pub fn flags_at(&mut self, held: u16, tap: &Tap, now: std::time::Instant) -> bool {
        if held != 0 {
            self.since.get_or_insert(now);
            self.held = held;
            self.most |= held;
            return false;
        }
        let hit = !self.spoiled && tap.is(self.most) && self.since.is_some_and(|s| now.saturating_duration_since(s) <= TAP_WITHIN);
        *self = Self::default();
        hit
    }

    /// The Mac's own count of keys and clicks, told before each change of
    /// the modifiers (`flags`): with one more since the first went down it
    /// was a shortcut, though nobody told this watch of it, as where another
    /// app keeps the key for itself (a window switcher's ⌘Tab).
    pub fn counted(&mut self, presses: u32) {
        if self.held == 0 {
            self.presses = presses;
        } else if self.presses != presses {
            self.spoiled = true;
        }
    }

    /// A key or a click: with modifiers held it was a shortcut, not a tap.
    pub fn other(&mut self) {
        if self.held != 0 {
            self.spoiled = true;
        }
    }

    /// Forget what is held: the app was left, and a key let go elsewhere
    /// is never seen.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
