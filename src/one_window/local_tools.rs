//! Local macOS services offered from the launcher: the system spelling dictionary, the installed
//! reading voices and the Accessibility zoom lens. None of them sends text anywhere or plays sound.

/// Misspelled words in `text`, each with the dictionary's suggestions, in reading order.
#[cfg(target_os = "macos")]
pub(crate) fn misspellings(text: &str) -> Vec<(String, Vec<String>)> {
    use cocoa::base::{id, nil, NO};
    use cocoa::foundation::NSString as _;
    use objc::{class, msg_send, sel, sel_impl};
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRange {
        location: usize,
        length: usize,
    }
    const NOT_FOUND: usize = isize::MAX as usize;
    let mut out = Vec::new();
    if text.trim().is_empty() {
        return out;
    }
    unsafe {
        let checker: id = msg_send![class!(NSSpellChecker), sharedSpellChecker];
        if checker == nil {
            return out;
        }
        let s: id = cocoa::foundation::NSString::alloc(nil).init_str(text);
        let len: usize = msg_send![s, length];
        let mut start = 0usize;
        while start < len && out.len() < 20 {
            let r: NSRange = msg_send![checker,
                checkSpellingOfString: s
                startingAt: start as isize
                language: nil
                wrap: NO
                inSpellDocumentWithTag: 0isize
                wordCount: std::ptr::null_mut::<isize>()];
            if r.location == NOT_FOUND || r.length == 0 || r.location < start {
                break;
            }
            let word: id = msg_send![s, substringWithRange: r];
            let guesses: id = msg_send![checker,
                guessesForWordRange: r
                inString: s
                language: nil
                inSpellDocumentWithTag: 0isize];
            let mut suggestions = Vec::new();
            if guesses != nil {
                let n: usize = msg_send![guesses, count];
                for i in 0..n.min(4) {
                    let g: id = msg_send![guesses, objectAtIndex: i];
                    if let Some(g) = ns_string(g) {
                        suggestions.push(g);
                    }
                }
            }
            if let Some(word) = ns_string(word) {
                out.push((word, suggestions));
            }
            start = r.location + r.length;
        }
        let _: () = msg_send![s, release];
    }
    out
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn misspellings(_text: &str) -> Vec<(String, Vec<String>)> {
    Vec::new()
}

#[cfg(target_os = "macos")]
unsafe fn ns_string(value: cocoa::base::id) -> Option<String> {
    use objc::{msg_send, sel, sel_impl};
    if value.is_null() {
        return None;
    }
    let utf8: *const std::os::raw::c_char = msg_send![value, UTF8String];
    (!utf8.is_null()).then(|| {
        std::ffi::CStr::from_ptr(utf8)
            .to_string_lossy()
            .into_owned()
    })
}

/// The spelling report shown as an answer: one line per word with its suggestions.
pub(crate) fn spelling_report(text: &str) -> String {
    let found = misspellings(text);
    if found.is_empty() {
        return "No spelling mistakes found".into();
    }
    found
        .into_iter()
        .map(|(word, guesses)| {
            if guesses.is_empty() {
                format!("{word} → no suggestions")
            } else {
                format!("{word} → {}", guesses.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An installed text-to-speech voice: its `say -v` name and its language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Voice {
    pub name: String,
    pub locale: String,
}

impl Voice {
    pub(crate) fn language(&self) -> String {
        let (lang, region) = self
            .locale
            .split_once(['_', '-'])
            .unwrap_or((self.locale.as_str(), ""));
        let name = match lang {
            "en" => "English",
            "fr" => "French",
            "de" => "German",
            "es" => "Spanish",
            "it" => "Italian",
            "pt" => "Portuguese",
            "nl" => "Dutch",
            "sv" => "Swedish",
            "nb" | "no" => "Norwegian",
            "da" => "Danish",
            "fi" => "Finnish",
            "pl" => "Polish",
            "cs" => "Czech",
            "ru" => "Russian",
            "uk" => "Ukrainian",
            "tr" => "Turkish",
            "el" => "Greek",
            "he" => "Hebrew",
            "ar" => "Arabic",
            "hi" => "Hindi",
            "th" => "Thai",
            "id" => "Indonesian",
            "ja" => "Japanese",
            "ko" => "Korean",
            "zh" => "Chinese",
            _ => return self.locale.clone(),
        };
        if region.is_empty() {
            name.into()
        } else {
            format!("{name} ({region})")
        }
    }
}

/// The voices macOS has installed, read once from AppKit (no `say` process, no audio).
pub(crate) fn voices() -> &'static [Voice] {
    static VOICES: std::sync::OnceLock<Vec<Voice>> = std::sync::OnceLock::new();
    VOICES.get_or_init(read_voices)
}

#[cfg(target_os = "macos")]
fn read_voices() -> Vec<Voice> {
    use cocoa::base::{id, nil};
    use cocoa::foundation::NSString as _;
    use objc::{class, msg_send, sel, sel_impl};
    let mut out = Vec::new();
    unsafe {
        let ids: id = msg_send![class!(NSSpeechSynthesizer), availableVoices];
        if ids == nil {
            return out;
        }
        let n: usize = msg_send![ids, count];
        let name_key: id = cocoa::foundation::NSString::alloc(nil).init_str("VoiceName");
        let locale_key: id =
            cocoa::foundation::NSString::alloc(nil).init_str("VoiceLocaleIdentifier");
        for i in 0..n {
            let voice: id = msg_send![ids, objectAtIndex: i];
            let attrs: id = msg_send![class!(NSSpeechSynthesizer), attributesForVoice: voice];
            if attrs == nil {
                continue;
            }
            let name: id = msg_send![attrs, objectForKey: name_key];
            let locale: id = msg_send![attrs, objectForKey: locale_key];
            if let (Some(name), Some(locale)) = (ns_string(name), ns_string(locale)) {
                if !out.iter().any(|v: &Voice| v.name == name) {
                    out.push(Voice { name, locale });
                }
            }
        }
        let _: () = msg_send![name_key, release];
        let _: () = msg_send![locale_key, release];
    }
    out
}

#[cfg(not(target_os = "macos"))]
fn read_voices() -> Vec<Voice> {
    Vec::new()
}

/// Voices whose name or language matches every typed word.
pub(crate) fn matching_voices(filter: &str) -> Vec<&'static Voice> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    voices()
        .iter()
        .filter(|v| {
            let hay = format!("{} {} {}", v.name, v.language(), v.locale).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

fn voice_path() -> std::path::PathBuf {
    crate::setup::get_kit_path().join("db/reading-voice.json")
}

/// The voice text is read aloud with when a script doesn't name one.
pub(crate) fn saved_voice() -> Option<String> {
    let text = std::fs::read_to_string(voice_path()).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let name = value.get("voice")?.as_str()?.trim().to_string();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn save_voice(name: &str) -> anyhow::Result<()> {
    let path = voice_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = serde_json::to_vec_pretty(&serde_json::json!({ "voice": name }))?;
    sk_storage::write_atomic(&path, &body)?;
    Ok(())
}

/// The launcher words that ask for a reading voice: `voice`, `reading voice`, `voice french`.
pub(crate) fn voice_request(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    for prefix in [
        "choose a reading voice",
        "choose reading voice",
        "choose a voice",
        "reading voice",
        "speaking voice",
        "voices",
        "voice",
    ] {
        if lower == prefix {
            return Some(String::new());
        }
        if let Some(rest) = lower.strip_prefix(prefix).and_then(|r| r.strip_prefix(' ')) {
            return Some(rest.trim().to_string());
        }
    }
    None
}

pub(crate) const MAGNIFIER_WORDS: &[&str] = &[
    "magnifier",
    "screen magnifier",
    "magnifying glass",
    "magnify",
    "magnify screen",
    "zoom lens",
    "screen zoom",
    "zoom screen",
    "zoom in on screen",
];
pub(crate) const SPELL_WORDS: &[&str] = &[
    "spelling",
    "spell check",
    "spellcheck",
    "check spelling",
    "spell",
];

/// The words after `spell`/`check spelling`, when some follow.
pub(crate) fn spell_words(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    [
        "check spelling of ",
        "check spelling ",
        "spelling of ",
        "spelling ",
        "spell ",
    ]
    .iter()
    .find_map(|p| {
        lower.starts_with(p).then(|| {
            text.trim()
                .get(p.len()..)
                .unwrap_or_default()
                .trim()
                .to_string()
        })
    })
    .filter(|w| !w.is_empty())
}

/// Whether the words name one of these tools, so they need no reading from Jev.
pub(crate) fn names_tool(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    MAGNIFIER_WORDS.contains(&lower.as_str())
        || SPELL_WORDS.contains(&lower.as_str())
        || spell_words(text).is_some()
        || voice_request(text).is_some()
}

/// Opens Accessibility › Zoom, where the zoom lens is turned on (Option-Command-8 toggles it).
pub(crate) fn open_zoom_settings() -> anyhow::Result<()> {
    crate::runtime_policy::check(crate::runtime_policy::ExternalEffect::OpenExternal)?;
    let status = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.Accessibility-Settings.extension?Zoom")
        .status()?;
    anyhow::ensure!(status.success(), "System Settings did not open");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_words_and_languages() {
        assert_eq!(voice_request("voice").as_deref(), Some(""));
        assert_eq!(voice_request("Voice French").as_deref(), Some("french"));
        assert_eq!(voice_request("reading voice").as_deref(), Some(""));
        assert!(voice_request("voicemail").is_none());
        let v = Voice {
            name: "Amélie".into(),
            locale: "fr_CA".into(),
        };
        assert_eq!(v.language(), "French (CA)");
    }
}
