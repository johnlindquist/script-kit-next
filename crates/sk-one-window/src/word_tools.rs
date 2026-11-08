//! Local, loss-conscious previews. Matching an action never changes the input text.
use unicode_segmentation::UnicodeSegmentation;

/// ASCII digit strings and dot-decimals, one per line. Preserve signs at token boundaries and
/// leading zeroes in identifiers. Do not guess a locale's thousands or decimal separator.
pub fn numbers(text: &str) -> String {
    let b = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let boundary = i == 0 || b[i - 1].is_ascii_whitespace() || b"([{:;=,".contains(&b[i - 1]);
        if matches!(b[i], b'+' | b'-') && boundary {
            i += 1;
        }
        let integer = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let digits = i > integer;
        if b.get(i) == Some(&b'.')
            && b.get(i + 1).is_some_and(u8::is_ascii_digit)
            && (digits || boundary)
        {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        } else if !digits {
            i = start + 1;
            continue;
        }
        found.push(&text[start..i]);
    }
    found.join("\n")
}

pub fn initials(text: &str) -> String {
    text.unicode_words()
        .filter_map(|w| w.graphemes(true).next())
        .filter(|first| first.chars().next().is_some_and(char::is_alphabetic))
        .map(str::to_uppercase)
        .collect()
}

pub const MAX_RADIO_CHARS: usize = 160;
/// ICAO spelling words for A–Z. Preserve digits, punctuation and other scripts literally.
pub fn radio(text: &str) -> Option<String> {
    if text.chars().nth(MAX_RADIO_CHARS).is_some() {
        return None;
    }
    const A: [&str; 26] = [
        "Alfa", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India",
        "Juliett", "Kilo", "Lima", "Mike", "November", "Oscar", "Papa", "Quebec", "Romeo",
        "Sierra", "Tango", "Uniform", "Victor", "Whiskey", "X-ray", "Yankee", "Zulu",
    ];
    Some(
        text.split_whitespace()
            .map(|word| {
                word.graphemes(true)
                    .map(|g| match g.as_bytes() {
                        [b] if b.is_ascii_alphabetic() => {
                            A[usize::from(b.to_ascii_uppercase() - b'A')]
                        }
                        _ => g,
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" / "),
    )
}

/// A written International Morse preview, never a timer, sound, or transmitter.
pub fn morse(text: &str) -> Result<String, &'static str> {
    if text.chars().nth(MAX_RADIO_CHARS).is_some() {
        return Err("Choose up to 160 characters for Morse code");
    }
    const CODE: [&str; 36] = [
        ".-", "-...", "-.-.", "-..", ".", "..-.", "--.", "....", "..", ".---", "-.-", ".-..", "--",
        "-.", "---", ".--.", "--.-", ".-.", "...", "-", "..-", "...-", ".--", "-..-", "-.--",
        "--..", "-----", ".----", "..---", "...--", "....-", ".....", "-....", "--...", "---..",
        "----.",
    ];
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let mut letters = Vec::new();
        for c in word.bytes() {
            let code = match c.to_ascii_uppercase() {
                b @ b'A'..=b'Z' => CODE[usize::from(b - b'A')],
                b @ b'0'..=b'9' => CODE[26 + usize::from(b - b'0')],
                b'.' => ".-.-.-",
                b',' => "--..--",
                b'?' => "..--..",
                b'/' => "-..-.",
                b'-' => "-....-",
                _ => return Err("Morse code accepts A–Z, digits, and . , ? / -"),
            };
            letters.push(code);
        }
        words.push(letters.join(" "));
    }
    Ok(words.join(" / "))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dots_and_dashes_preserve_word_boundaries() {
        assert_eq!(morse("SOS 2").unwrap(), "... --- ... / ..---");
        assert!(morse("café").is_err());
    }
    #[test]
    fn inventory_numbers_keep_their_written_identity() {
        assert_eq!(
            numbers("étage Α-007: -2.50 crates, +.5 spare (42)"),
            "007\n-2.50\n+.5\n42"
        );
        assert_eq!(numbers("no stock"), "");
    }
    #[test]
    fn initials_do_not_discard_combining_accents() {
        assert_eq!(initials("e\u{301}milie O’Neil"), "E\u{301}O");
    }
    #[test]
    fn radio_words_keep_word_breaks_and_refuse_oversized_inputs() {
        assert_eq!(radio("AJ X3!").as_deref(), Some("Alfa Juliett / X-ray 3 !"));
        assert_eq!(radio("é é").as_deref(), Some("é / é"));
        assert!(radio(&"x".repeat(161)).is_none());
    }
}
