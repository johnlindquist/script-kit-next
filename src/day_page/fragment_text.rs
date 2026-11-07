//! Editing an exact day-book reference without following a title match in other prose.
use super::sediment::{
    fragment_reference_offset, parse_day_page_segments, resolve_fragment_path, DayPageSegment,
};
use std::{ops::Range, path::Path};
use unicode_segmentation::UnicodeSegmentation as _;

#[derive(Debug, PartialEq, Eq)]
pub struct FragmentPassage {
    pub bytes: Range<usize>,
    pub timestamp: String,
    pub caption: String,
    pub link: String,
}

/// The ordinal is only for a caller that has verified its original day revision.
/// Unanchored duplicates are never edited. Leave the parent's original line endings outside the span.
pub fn fragment_passage(
    day_text: &str,
    day: &Path,
    fragment: &Path,
    ordinal: Option<usize>,
) -> Option<FragmentPassage> {
    let at = fragment_reference_offset(day_text, day, fragment, ordinal)?;
    let row = day_text[..at].bytes().filter(|&b| b == b'\n').count();
    for s in parse_day_page_segments(day_text) {
        if let DayPageSegment::FragmentRef {
            timestamp,
            excerpt,
            relative_link,
            start_line,
            line_count,
            ..
        } = s
        {
            if start_line != row
                || resolve_fragment_path(day, &relative_link).as_deref() != Some(fragment)
            {
                continue;
            }
            let tail = &day_text[at..];
            let len = tail
                .split_inclusive('\n')
                .take(line_count)
                .map(str::len)
                .sum::<usize>();
            let span = &tail[..len];
            let clean = span.strip_suffix('\n').unwrap_or(span);
            let clean = clean.strip_suffix('\r').unwrap_or(clean);
            return Some(FragmentPassage {
                bytes: at..at + clean.len(),
                timestamp,
                caption: excerpt,
                link: relative_link,
            });
        }
    }
    None
}

/// A real Markdown link. Preserve Unicode and spaces in the caption; quote only Markdown syntax.
pub fn fragment_markdown_link(title: &str, link: &str) -> String {
    let label = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut safe = String::new();
    for ch in label.chars() {
        if matches!(ch, '\\' | '[' | ']' | '(' | ')') {
            safe.push('\\');
        }
        safe.push(ch);
    }
    format!(
        "[{}]({link})",
        if safe.is_empty() { "Fragment" } else { &safe }
    )
}

pub fn fragment_body(raw: &str) -> &str {
    // A pasted horizontal rule is not a YAML header. Only strip an actual app document header.
    if raw.starts_with("---") && crate::brain::substrate::BrainFrontmatter::parse(raw).is_ok() {
        crate::notes::metadata::strip_frontmatter(raw)
    } else {
        raw
    }
}

/// Source bytes naming the first actual H1 in the body, excluding the ATX marker and fences.
pub fn fragment_heading_range(raw: &str) -> Option<Range<usize>> {
    let body = fragment_body(raw);
    let mut off = raw.len() - body.len();
    let mut fence: Option<(u8, usize)> = None;
    for line in body.split_inclusive('\n') {
        let s = line.trim_end_matches(['\r', '\n']);
        let trimmed = s.trim_start();
        let indent = s.len() - trimmed.len();
        if let Some(c) = trimmed
            .as_bytes()
            .first()
            .copied()
            .filter(|c| matches!(c, b'`' | b'~'))
        {
            let n = trimmed.bytes().take_while(|&b| b == c).count();
            if n >= 3 && indent <= 3 {
                match fence {
                    None => fence = Some((c, n)),
                    Some((f, m)) if f == c && n >= m && trimmed[n..].trim().is_empty() => {
                        fence = None
                    }
                    _ => {}
                }
                off += line.len();
                continue;
            }
        }
        if fence.is_none() && indent <= 3 {
            if let Some(label) = trimmed.strip_prefix("# ") {
                let head = label.trim();
                if !head.is_empty() {
                    let start = off + indent + 2 + (label.len() - label.trim_start().len());
                    return Some(start..start + head.len());
                }
            }
        }
        off += line.len();
    }
    None
}

pub fn fragment_character_count(raw: &str, selected: Range<usize>) -> usize {
    let text = if !selected.is_empty() {
        raw.get(selected)
    } else {
        None
    }
    .unwrap_or_else(|| fragment_body(raw));
    text.graphemes(true).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_reference_edits_keep_the_time_and_neighbors_and_refuse_ambiguous_parents() {
        let day = Path::new("/safe/days/2026-11-06.md");
        let fragment = Path::new("/safe/fragments/a.md");
        let a = "09:15 [Old](../fragments/a.md)";
        let b = "09:18 [Old](../fragments/b.md)";
        let src = format!("Old\r\n{a}\r\n{b}\r\n");
        let bound = fragment_passage(&src, day, fragment, None).unwrap();
        assert_eq!(&src[bound.bytes.clone()], a);
        let mut out = src.clone();
        out.replace_range(
            bound.bytes,
            &format!(
                "{} {}",
                bound.timestamp,
                fragment_markdown_link("Loan ledger", &bound.link)
            ),
        );
        assert_eq!(
            out,
            format!("Old\r\n09:15 [Loan ledger](../fragments/a.md)\r\n{b}\r\n")
        );
        assert!(fragment_passage(&format!("{a}\n{a}\n"), day, fragment, None).is_none());
        assert!(fragment_passage(&src, day, Path::new("/outside/a.md"), None).is_none());
    }
    #[test]
    fn title_selection_and_visible_character_count_use_utf8_boundaries() {
        let s = "```md\n# example\n```\r\n#  Café 🪴 \r\nbody";
        assert_eq!(&s[fragment_heading_range(s).unwrap()], "Café 🪴");
        let w = "e\u{301}🧑‍🚀";
        assert_eq!(fragment_character_count(w, 0..0), 2);
        assert_eq!(fragment_character_count(w, 0..3), 1);
    }
}
