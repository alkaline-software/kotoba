//! A small CLI over the core: the dictation's models, a WAV file written
//! down, post-processing tried on words, and the newest release. It exists
//! so the core can be checked without a window and driven from a shell.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    match cmd {
        "clean" => {
            // kotoba-core clean <key> <words | file of lines>: the dictation's
            // clean-up, as the app runs it, on words given here or on a
            // file a dictation a line: what the model wrote, and whether
            // it was taken (`clean::accept`). The preferences, terms and
            // words to avoid are the files the settings use (`told`).
            use kotoba_core::clean;
            kotoba_core::told::settle();
            let app = kotoba_core::config::Config::load().app;
            let told = kotoba_core::told::load(&app);
            let m = clean::model(args.get(1).map(String::as_str).unwrap_or(clean::DEFAULT_MODEL)).expect("no such model");
            let given = args.get(2).expect("clean <key> <words | file>");
            let lines: Vec<String> = match std::fs::read_to_string(given) {
                Ok(text) => text.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect(),
                Err(_) => vec![given.clone()],
            };
            {
                for words in lines {
                    let at = std::time::Instant::now();
                    let words = kotoba_core::dictate::avoid(&kotoba_core::dictate::spell(&words, &told.terms), &told.avoid);
                    match clean::rewrite(m, &words, &told.preferences, &told.terms, &Default::default()) {
                        Ok(wrote) => {
                            let wrote = kotoba_core::dictate::avoid(&kotoba_core::dictate::spell(&wrote, &told.terms), &told.avoid);
                            let taken = clean::accept(&words, &wrote).is_some();
                            println!("SAID   {words}\nWROTE  {}\n       {} in {:.2} s\n", wrote.trim().replace('\n', "\n       "), if taken { "taken" } else { "REFUSED" }, at.elapsed().as_secs_f32());
                        }
                        Err(e) => println!("SAID   {words}\nFAILED {e}\n"),
                    }
                }
                clean::unload();
            }
        }
        "control" => {
            // kotoba-core control <key> <words | file of lines> [app in front]:
            // what was said turned into steps, as the app does: what the
            // model wrote and what was read from it. Nothing is carried out.
            use kotoba_core::{clean, control};
            let m = clean::model(args.get(1).map(String::as_str).unwrap_or(clean::DEFAULT_MODEL)).expect("no such model");
            let given = args.get(2).expect("control <key> <words | file> [app]");
            let front = args.get(3).map(String::as_str).unwrap_or("Finder");
            let lines: Vec<String> = match std::fs::read_to_string(given) {
                Ok(text) => text.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect(),
                Err(_) => vec![given.clone()],
            };
            for words in lines {
                let at = std::time::Instant::now();
                match control::write(m, &words, front, &Default::default()) {
                    Ok(wrote) => println!("SAID   {words}\nWROTE  {}\nSTEPS  {:?}\n       {:.2} s\n", wrote.trim().replace('\n', " | "), control::plan(&words, &wrote), at.elapsed().as_secs_f32()),
                    Err(e) => println!("SAID   {words}\nFAILED {e}\n"),
                }
            }
            clean::unload();
        }
        "dictate" => {
            // kotoba-core dictate models | download [key] | file <wav> [key] | mics:
            // the dictation's models and post-processing's, one downloaded
            // as the settings window does it (a post-processing model by
            // its key too), the words in a WAV file (16-bit), as the app
            // in front gets them, and the Mac's microphones by the ids
            // `app.dictate_mic` takes. Listening is the app's alone.
            use kotoba_core::{clean, dictate};
            let key = |at: usize| args.get(at).map(String::as_str).unwrap_or(dictate::DEFAULT_MODEL).to_string();
            match args.get(1).map(String::as_str) {
                Some("mics") => {
                    let system = dictate::system_microphone();
                    for m in dictate::microphones() {
                        println!("{}\t{}{}", m.id, m.name, if system.as_ref() == Some(&m.name) { "  (the system's input)" } else { "" });
                    }
                }
                Some("download") => {
                    let m = dictate::model(&key(2)).or_else(|| clean::model(&key(2))).expect("no such model");
                    let got = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                    let stop = std::sync::atomic::AtomicBool::new(false);
                    let seen = std::sync::Arc::clone(&got);
                    let ticker = std::thread::spawn(move || loop {
                        let n = seen.load(std::sync::atomic::Ordering::Relaxed);
                        eprint!("\r{} of {} MB", n / 1_000_000, m.bytes / 1_000_000);
                        if n >= m.bytes {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    });
                    let done = dictate::download(m, &got, &stop);
                    got.store(m.bytes, std::sync::atomic::Ordering::Relaxed);
                    let _ = ticker.join();
                    eprintln!();
                    println!("{}", done.map(|_| format!("{} is at {}", m.name, dictate::path_of(m).display())).unwrap_or_else(|e| format!("not downloaded: {e}")));
                }
                Some("file") => {
                    let path = args.get(2).expect("dictate file <wav> [key]");
                    let m = dictate::model(&key(3)).expect("no such model");
                    let bytes = std::fs::read(path).expect("could not read the file");
                    let (samples, channels, rate) = dictate::wav_samples(&bytes).expect("not a 16-bit WAV file");
                    let audio = dictate::to_whisper(&samples, channels, rate);
                    {
                        let at = std::time::Instant::now();
                        kotoba_core::told::settle();
                        let told = kotoba_core::told::load(&kotoba_core::config::Config::load().app);
                        let terms = told.terms;
                        match dictate::transcribe(m, &audio, &terms, &Default::default()).map(|w| dictate::avoid(&dictate::spell(&w, &terms), &told.avoid)) {
                            Ok(words) => println!("{words}\n({:.1} s of sound in {:.1} s)", audio.len() as f32 / dictate::RATE as f32, at.elapsed().as_secs_f32()),
                            Err(e) => println!("no words: {e}"),
                        }
                        dictate::unload();
                    }
                }
                Some("bench") => {
                    // kotoba-core dictate bench <key> <wav>...: the model
                    // loaded once, then each file written down as heard,
                    // with no terms and nothing avoided, a line of TSV a
                    // file: its path, its seconds of sound, the seconds
                    // taken, the words. `scripts/speech-bench.R` scores it.
                    let m = dictate::model(&key(2)).expect("no such model");
                    let at = std::time::Instant::now();
                    dictate::prepare(m).expect("the model would not load");
                    eprintln!("{} loaded in {:.2} s", m.name, at.elapsed().as_secs_f32());
                    for path in &args[3..] {
                        let bytes = std::fs::read(path).expect("could not read the file");
                        let (samples, channels, rate) = dictate::wav_samples(&bytes).expect("not a 16-bit WAV file");
                        let audio = dictate::to_whisper(&samples, channels, rate);
                        let at = std::time::Instant::now();
                        let words = dictate::transcribe(m, &audio, &[], &Default::default()).unwrap_or_else(|e| format!("[failed: {e}]"));
                        println!("{path}\t{:.2}\t{:.3}\t{}", audio.len() as f32 / dictate::RATE as f32, at.elapsed().as_secs_f32(), words.replace(['\t', '\n'], " "));
                    }
                    dictate::unload();
                }
                _ => {
                    for m in dictate::MODELS.iter().chain(clean::MODELS) {
                        println!("{}  {}  {} MB  {}", m.key, m.name, m.bytes / 1_000_000, if dictate::installed(m) { "downloaded" } else { "not downloaded" });
                    }
                }
            }
        }
        "update" => {
            // kotoba-core update: what the newest release is, against this
            // build. A probe of the check the app makes once a day.
            let current = kotoba_core::update::current_version();
            match kotoba_core::update::latest() {
                Ok(latest) if kotoba_core::update::is_newer(&latest, current) => println!("{latest} is available (this is {current}): {}", kotoba_core::update::release_page(&latest)),
                Ok(latest) => println!("{current} is the newest release (GitHub has {latest})"),
                Err(e) => println!("could not check: {e}"),
            }
        }
        _ => {
            eprintln!("usage: kotoba-core dictate [models | download [key] | file <wav> [key]] | clean <key> <words | file> | update");
        }
    }
}
