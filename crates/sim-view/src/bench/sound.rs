//! Optional sound cues from locally bundled, original CC0-dedicated WAV files.
//!
//! Sound is cosmetic and off by default. A playback failure never affects a
//! simulation or shows an error that could be mistaken for a chemistry result.

/// Short cosmetic sound cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCue {
    /// Small glass/clink cue.
    Clink,
    /// Bubbly fizz cue.
    Fizz,
    /// Soft pouring hiss cue.
    Hiss,
}

impl SoundCue {
    #[cfg(not(target_arch = "wasm32"))]
    fn wav(self) -> &'static [u8] {
        match self {
            Self::Clink => include_bytes!("../../assets/sounds/clink.wav"),
            Self::Fizz => include_bytes!("../../assets/sounds/fizz.wav"),
            Self::Hiss => include_bytes!("../../assets/sounds/hiss.wav"),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn base64(self) -> &'static str {
        match self {
            Self::Clink => include_str!("../../assets/sounds/clink.wav.b64"),
            Self::Fizz => include_str!("../../assets/sounds/fizz.wav.b64"),
            Self::Hiss => include_str!("../../assets/sounds/hiss.wav.b64"),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn play_native(cue: SoundCue) {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let bytes = cue.wav();
    let name = match cue {
        SoundCue::Clink => "clink",
        SoundCue::Fizz => "fizz",
        SoundCue::Hiss => "hiss",
    };
    let path = std::env::temp_dir().join(format!("damalab-{name}.wav"));
    let needs_write =
        std::fs::metadata(&path).map_or(true, |meta| meta.len() != bytes.len() as u64);
    if needs_write {
        let Ok(mut file) = std::fs::File::create(&path) else {
            return;
        };
        if file.write_all(bytes).is_err() {
            return;
        }
    }
    // Try common native command-line players. Missing players simply mean no
    // sound; the optional toggle never blocks the bench or invents an error.
    let path_text = path.to_string_lossy().to_string();
    let attempts: [(&str, Vec<String>); 4] = [
        ("paplay", vec![path_text.clone()]),
        ("pw-play", vec![path_text.clone()]),
        ("aplay", vec!["-q".to_owned(), path_text.clone()]),
        (
            "ffplay",
            vec![
                "-nodisp".to_owned(),
                "-autoexit".to_owned(),
                "-loglevel".to_owned(),
                "quiet".to_owned(),
                path_text.clone(),
            ],
        ),
    ];
    for (program, args) in attempts {
        let Ok(status) = Command::new(program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        else {
            continue;
        };
        if status.success() {
            break;
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn play_web(cue: SoundCue) {
    use std::cell::RefCell;
    thread_local! {
        static KEEP_ALIVE: RefCell<Vec<web_sys::HtmlAudioElement>> = const { RefCell::new(Vec::new()) };
    }
    let source = format!("data:audio/wav;base64,{}", cue.base64());
    if let Ok(audio) = web_sys::HtmlAudioElement::new_with_src(&source) {
        let _ = audio.play();
        KEEP_ALIVE.with(|slot| {
            let mut list = slot.borrow_mut();
            list.push(audio);
            if list.len() > 8 {
                list.remove(0);
            }
        });
    }
}

/// Play a cue if sound is enabled. Playback runs off the UI path for native
/// targets via a short-lived process; failures are intentionally silent.
pub fn play(cue: SoundCue) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::spawn(move || play_native(cue));
    }
    #[cfg(target_arch = "wasm32")]
    {
        play_web(cue);
    }
}
