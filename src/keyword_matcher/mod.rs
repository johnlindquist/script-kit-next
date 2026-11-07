//! Keyword trigger matching module
//!
//! This module provides a trigger detection system that buffers typed characters
//! and matches against registered keyword triggers. When a trigger keyword is
//! fully typed, a match is returned with information needed to perform the
//! text expansion.
//!

// --- merged from part_000.rs ---
use crate::keystroke_logger::keystroke_logger;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use tracing::debug;
/// Default maximum buffer size for typed characters
const DEFAULT_MAX_BUFFER_SIZE: usize = 50;
/// Characters that should clear the buffer when typed
const BUFFER_CLEAR_CHARS: &[char] = &[
    '\n',   // Enter/Return
    '\r',   // Carriage return
    '\x1b', // Escape
    '\t',   // Tab (optional, but common delimiter)
];
/// Result of a successful trigger match
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchResult {
    /// The trigger keyword that was matched (e.g., ":sig")
    pub trigger: String,
    /// Path to the scriptlet to execute
    pub scriptlet_path: PathBuf,
    /// Number of typed characters to replace, including any disambiguating space.
    pub chars_to_delete: usize,
}
/// Trigger detection system for text expansion
///
/// Maintains a rolling buffer of typed characters and checks for matches
/// against registered triggers. Unambiguous keywords fire immediately. If a
/// keyword also starts a longer one, Space confirms the shorter spelling.
#[derive(Debug)]
pub struct KeywordMatcher {
    /// Map of trigger keywords to their scriptlet paths
    triggers: HashMap<String, PathBuf>,
    /// Fast suffix-matching index keyed by trigger last character
    triggers_by_last_char: HashMap<char, Vec<TriggerPattern>>,
    /// Rolling buffer of recent keystrokes
    buffer: VecDeque<char>,
    /// Maximum size of the buffer
    max_buffer_size: usize,
}
#[derive(Debug, Clone)]
struct TriggerPattern {
    keyword: String,
    scriptlet_path: PathBuf,
    char_count: usize,
    reversed_chars: Vec<char>,
    /// An exact keyword is still an unfinished spelling of a longer keyword.
    wait: bool,
}
impl TriggerPattern {
    fn new(keyword: &str, scriptlet_path: PathBuf, spaces: usize, wait: bool) -> Self {
        let reversed_chars: Vec<char> = std::iter::repeat_n(' ', spaces)
            .chain(keyword.chars().rev())
            .collect();
        let char_count = reversed_chars.len();
        Self {
            keyword: keyword.to_owned(),
            scriptlet_path,
            char_count,
            reversed_chars,
            wait,
        }
    }

    fn matches_buffer_suffix(&self, buffer: &VecDeque<char>) -> bool {
        if self.char_count > buffer.len() {
            return false;
        }

        self.reversed_chars
            .iter()
            .zip(buffer.iter().rev())
            .all(|(pattern_char, buffered_char)| pattern_char == buffered_char)
    }
}
impl Default for KeywordMatcher {
    fn default() -> Self {
        Self::new()
    }
}
impl KeywordMatcher {
    /// Create a new KeywordMatcher with default settings
    pub fn new() -> Self {
        Self {
            triggers: HashMap::new(),
            triggers_by_last_char: HashMap::new(),
            buffer: VecDeque::with_capacity(DEFAULT_MAX_BUFFER_SIZE),
            max_buffer_size: DEFAULT_MAX_BUFFER_SIZE,
        }
    }

    /// Create a new KeywordMatcher with a custom buffer size
    #[allow(dead_code)]
    pub fn with_buffer_size(max_size: usize) -> Self {
        Self {
            triggers: HashMap::new(),
            triggers_by_last_char: HashMap::new(),
            buffer: VecDeque::with_capacity(max_size),
            max_buffer_size: max_size,
        }
    }

    /// Register a trigger keyword with its associated scriptlet path
    ///
    /// If the trigger already exists, it will be replaced.
    ///
    /// # Arguments
    /// * `keyword` - The trigger text (e.g., ":sig", "!today", "/date")
    /// * `scriptlet_path` - Path to the scriptlet file to execute on match
    pub fn register_trigger(&mut self, keyword: &str, scriptlet_path: PathBuf) {
        if keyword.is_empty() {
            debug!("Attempted to register empty trigger, ignoring");
            return;
        }

        debug!(
            trigger = %keyword,
            path = %scriptlet_path.display(),
            "Registering keyword trigger"
        );

        self.triggers.insert(keyword.to_string(), scriptlet_path);
        self.rebuild_trigger_index();
    }

    /// Unregister a trigger keyword
    ///
    /// # Arguments
    /// * `keyword` - The trigger text to remove
    ///
    /// # Returns
    /// `true` if the trigger was removed, `false` if it didn't exist
    #[allow(dead_code)]
    pub fn unregister_trigger(&mut self, keyword: &str) -> bool {
        let removed = self.triggers.remove(keyword).is_some();

        if removed {
            debug!(trigger = %keyword, "Unregistered keyword trigger");
            self.rebuild_trigger_index();
        }

        removed
    }

    /// Process a keystroke and check for trigger matches
    ///
    /// # Arguments
    /// * `c` - The character that was typed
    ///
    /// # Returns
    /// `Some(MatchResult)` if a trigger was matched, `None` otherwise
    pub fn process_keystroke(&mut self, c: char) -> Option<MatchResult> {
        // Check for buffer-clearing characters
        if BUFFER_CLEAR_CHARS.contains(&c) {
            keystroke_logger().record_buffer_clear();
            self.clear_buffer();
            return None;
        }

        // Add character to buffer
        self.buffer.push_back(c);

        // Trim buffer if it exceeds max size (remove from front)
        while self.buffer.len() > self.max_buffer_size {
            self.buffer.pop_front();
        }

        // Update buffer state for debounced logging
        keystroke_logger().update_buffer_state(self.buffer.len(), self.triggers.len());

        // Check for matches - look for triggers at the end of the buffer
        self.check_for_match(c)
    }

    /// Check if the buffer ends with any registered trigger
    fn check_for_match(&self, last_char: char) -> Option<MatchResult> {
        let candidates = self.triggers_by_last_char.get(&last_char)?;

        for candidate in candidates {
            if candidate.matches_buffer_suffix(&self.buffer) {
                return (!candidate.wait).then(|| MatchResult {
                    trigger: candidate.keyword.clone(),
                    scriptlet_path: candidate.scriptlet_path.clone(),
                    chars_to_delete: candidate.char_count,
                });
            }
        }

        None
    }

    /// Apply a Backspace: drop the last buffered character, so correcting a
    /// typo inside a keyword still lets it match.
    pub fn backspace(&mut self) {
        self.buffer.pop_back();
        keystroke_logger().update_buffer_state(self.buffer.len(), self.triggers.len());
    }

    /// Clear the keystroke buffer
    pub fn clear_buffer(&mut self) {
        self.buffer.clear();
        debug!("Buffer cleared");
    }

    /// Get the current buffer contents (for debugging)
    #[allow(dead_code)]
    pub fn buffer(&self) -> String {
        self.buffer.iter().collect()
    }

    /// Get the number of registered triggers
    pub fn trigger_count(&self) -> usize {
        self.triggers.len()
    }

    /// Check if a specific trigger is registered
    #[allow(dead_code)]
    pub fn has_trigger(&self, keyword: &str) -> bool {
        self.triggers.contains_key(keyword)
    }

    /// Get all registered triggers
    #[allow(dead_code)]
    pub fn triggers(&self) -> impl Iterator<Item = (&String, &PathBuf)> {
        self.triggers.iter()
    }

    /// Clear all registered triggers
    #[allow(dead_code)]
    pub fn clear_triggers(&mut self) {
        self.triggers.clear();
        self.triggers_by_last_char.clear();
        debug!("All triggers cleared");
    }

    /// Bulk register triggers from an iterator
    #[allow(dead_code)]
    pub fn register_triggers<I>(&mut self, triggers: I)
    where
        I: IntoIterator<Item = (String, PathBuf)>,
    {
        let mut has_updates = false;
        for (keyword, path) in triggers {
            if keyword.is_empty() {
                continue;
            }
            self.triggers.insert(keyword, path);
            has_updates = true;
        }

        if has_updates {
            self.rebuild_trigger_index();
        }
    }

    fn rebuild_trigger_index(&mut self) {
        self.triggers_by_last_char.clear();

        // A short keyword must not fire halfway through a longer one. Compile
        // explicit confirmations here, not on the global keystroke hot path.
        // If a longer phrase continues with literal spaces, wait past those.
        let mut confirmations = HashMap::<&str, usize>::new();
        for longer in self.triggers.keys() {
            if longer.chars().count() > self.max_buffer_size {
                continue;
            }
            for (end, _) in longer.char_indices().skip(1) {
                let (prefix, tail) = longer.split_at(end);
                if self.triggers.contains_key(prefix) {
                    let spaces = confirmations.entry(prefix).or_default();
                    *spaces = (*spaces).max(1 + tail.bytes().take_while(|b| *b == b' ').count());
                }
            }
        }
        let mut patterns = Vec::with_capacity(self.triggers.len() + confirmations.len());
        for (keyword, path) in &self.triggers {
            let confirmation = confirmations.get(keyword.as_str());
            patterns.push(TriggerPattern::new(
                keyword,
                path.clone(),
                0,
                confirmation.is_some(),
            ));
            if let Some(&spaces) = confirmation {
                patterns.push(TriggerPattern::new(keyword, path.clone(), spaces, false));
            }
        }

        // Prefer longer suffix matches first when multiple triggers can match
        // the same tail (e.g. ":sig" vs "ig").
        patterns.sort_by(|a, b| {
            b.char_count
                .cmp(&a.char_count)
                .then_with(|| a.keyword.cmp(&b.keyword))
        });

        for pattern in patterns {
            if let Some(&last_char) = pattern.reversed_chars.first() {
                self.triggers_by_last_char
                    .entry(last_char)
                    .or_default()
                    .push(pattern);
            }
        }
    }
}

// --- merged from part_001.rs ---
// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    // --- merged from tests/part_000.rs ---
    use super::*;
    // ========================================
    // Construction Tests
    // ========================================

    #[test]
    fn test_new_creates_empty_matcher() {
        let matcher = KeywordMatcher::new();
        assert_eq!(matcher.trigger_count(), 0);
        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_default_creates_empty_matcher() {
        let matcher = KeywordMatcher::default();
        assert_eq!(matcher.trigger_count(), 0);
        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_with_buffer_size_sets_custom_size() {
        let matcher = KeywordMatcher::with_buffer_size(100);
        assert_eq!(matcher.max_buffer_size, 100);
    }
    // ========================================
    // Registration Tests
    // ========================================

    #[test]
    fn test_register_trigger_adds_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        assert_eq!(matcher.trigger_count(), 1);
        assert!(matcher.has_trigger(":sig"));
    }
    #[test]
    fn test_register_multiple_triggers() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));
        matcher.register_trigger("!today", PathBuf::from("/test/today.md"));
        matcher.register_trigger("/date", PathBuf::from("/test/date.md"));

        assert_eq!(matcher.trigger_count(), 3);
        assert!(matcher.has_trigger(":sig"));
        assert!(matcher.has_trigger("!today"));
        assert!(matcher.has_trigger("/date"));
    }
    #[test]
    fn test_register_empty_trigger_ignored() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("", PathBuf::from("/test/empty.md"));

        assert_eq!(matcher.trigger_count(), 0);
    }
    #[test]
    fn test_register_trigger_replaces_existing() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig1.md"));
        matcher.register_trigger(":sig", PathBuf::from("/test/sig2.md"));

        assert_eq!(matcher.trigger_count(), 1);

        // Should use the new path
        for c in ":sig".chars() {
            matcher.process_keystroke(c);
        }
        // The last registration should be used
    }
    #[test]
    fn test_unregister_trigger_removes_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        assert!(matcher.unregister_trigger(":sig"));
        assert_eq!(matcher.trigger_count(), 0);
        assert!(!matcher.has_trigger(":sig"));
    }
    #[test]
    fn test_unregister_nonexistent_returns_false() {
        let mut matcher = KeywordMatcher::new();

        assert!(!matcher.unregister_trigger(":nonexistent"));
    }
    #[test]
    fn test_clear_triggers_removes_all() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));
        matcher.register_trigger("!today", PathBuf::from("/test/today.md"));

        matcher.clear_triggers();

        assert_eq!(matcher.trigger_count(), 0);
    }
    #[test]
    fn test_bulk_register_triggers() {
        let mut matcher = KeywordMatcher::new();
        let triggers = vec![
            (":sig".to_string(), PathBuf::from("/test/sig.md")),
            ("!today".to_string(), PathBuf::from("/test/today.md")),
        ];

        matcher.register_triggers(triggers);

        assert_eq!(matcher.trigger_count(), 2);
        assert!(matcher.has_trigger(":sig"));
        assert!(matcher.has_trigger("!today"));
    }
    // ========================================
    // Basic Matching Tests
    // ========================================

    #[test]
    fn test_process_keystroke_no_match_without_triggers() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }
    }
    #[test]
    fn test_process_keystroke_matches_simple_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type ":sig"
        assert!(matcher.process_keystroke(':').is_none());
        assert!(matcher.process_keystroke('s').is_none());
        assert!(matcher.process_keystroke('i').is_none());

        let result = matcher.process_keystroke('g');
        assert!(result.is_some());

        let result = result.unwrap();
        assert_eq!(result.trigger, ":sig");
        assert_eq!(result.chars_to_delete, 4);
        assert_eq!(result.scriptlet_path, PathBuf::from("/test/sig.md"));
    }
    #[test]
    fn test_match_result_chars_to_delete_counts_chars_not_bytes() {
        let mut matcher = KeywordMatcher::new();
        // Unicode trigger
        matcher.register_trigger("✓ok", PathBuf::from("/test/ok.md"));

        for c in "✓ok".chars() {
            matcher.process_keystroke(c);
        }

        // Would have matched on 'k'
        matcher.clear_buffer();

        for c in "✓o".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        let result = matcher.process_keystroke('k');
        assert!(result.is_some());

        let result = result.unwrap();
        // "✓ok" is 3 chars (not 5 bytes)
        assert_eq!(result.chars_to_delete, 3);
    }
    #[test]
    fn test_match_fires_immediately_when_complete() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type "Hello :sig" - match should fire right after 'g'
        for c in "Hello :si".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        let result = matcher.process_keystroke('g');
        assert!(result.is_some());
    }
    // ========================================
    // Buffer Behavior Tests
    // ========================================

    #[test]
    fn test_buffer_stores_keystrokes() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        assert_eq!(matcher.buffer(), "hello");
    }
    #[test]
    fn test_buffer_clears_on_enter() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        matcher.process_keystroke('\n');

        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_buffer_clears_on_carriage_return() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        matcher.process_keystroke('\r');

        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_buffer_clears_on_escape() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        matcher.process_keystroke('\x1b');

        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_buffer_clears_on_tab() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        matcher.process_keystroke('\t');

        assert!(matcher.buffer().is_empty());
    }
    #[test]
    fn test_backspace_lets_a_corrected_keyword_match() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("sig.md"));
        for c in ":sx".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }
        matcher.backspace();
        assert!(matcher.process_keystroke('i').is_none());
        let result = matcher
            .process_keystroke('g')
            .expect("corrected keyword matches");
        assert_eq!(result.trigger, ":sig");
        assert_eq!(result.chars_to_delete, 4);
    }

    #[test]
    fn test_backspace_on_empty_buffer_is_harmless() {
        let mut matcher = KeywordMatcher::new();
        matcher.backspace();
        assert_eq!(matcher.buffer(), "");
    }

    #[test]
    fn test_buffer_does_not_clear_on_space() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello world".chars() {
            matcher.process_keystroke(c);
        }

        assert_eq!(matcher.buffer(), "hello world");
    }
    #[test]
    fn test_buffer_trims_when_exceeds_max_size() {
        let mut matcher = KeywordMatcher::with_buffer_size(10);

        for c in "12345678901234567890".chars() {
            matcher.process_keystroke(c);
        }

        // Should only keep the last 10 characters
        assert_eq!(matcher.buffer().len(), 10);
        assert_eq!(matcher.buffer(), "1234567890");
    }
    #[test]
    fn test_buffer_trims_multibyte_chars_without_dropping_extra() {
        let mut matcher = KeywordMatcher::with_buffer_size(2);

        for c in "ééé".chars() {
            matcher.process_keystroke(c);
        }

        assert_eq!(matcher.buffer(), "éé");
    }
    #[test]
    fn test_clear_buffer_empties_buffer() {
        let mut matcher = KeywordMatcher::new();

        for c in "hello".chars() {
            matcher.process_keystroke(c);
        }

        matcher.clear_buffer();

        assert!(matcher.buffer().is_empty());
    }
    // ========================================
    // Trigger Prefix Tests
    // ========================================

    #[test]
    fn test_colon_prefix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        for c in "hello :sig".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, ":sig");
                return;
            }
        }
        panic!("Expected match for :sig");
    }
    #[test]
    fn test_exclamation_prefix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("!today", PathBuf::from("/test/today.md"));

        for c in "hello !today".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, "!today");
                return;
            }
        }
        panic!("Expected match for !today");
    }
    #[test]
    fn test_slash_prefix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("/date", PathBuf::from("/test/date.md"));

        for c in "hello /date".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, "/date");
                return;
            }
        }
        panic!("Expected match for /date");
    }
    #[test]
    fn test_double_comma_suffix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("sig,,", PathBuf::from("/test/sig.md"));

        for c in "hello sig,,".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, "sig,,");
                assert_eq!(result.chars_to_delete, 5);
                return;
            }
        }
        panic!("Expected match for sig,,");
    }
    #[test]
    fn test_semicolon_suffix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("email;", PathBuf::from("/test/email.md"));

        for c in "email;".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, "email;");
                return;
            }
        }
        panic!("Expected match for email;");
    }
    #[test]
    fn test_no_prefix_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("btw", PathBuf::from("/test/btw.md"));

        // Should match "btw" even without prefix
        for c in "btw".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, "btw");
                return;
            }
        }
        panic!("Expected match for btw");
    }
    // ========================================
    // Edge Cases and Complex Scenarios
    // ========================================

    #[test]
    fn test_partial_match_then_complete_different_trigger() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));
        matcher.register_trigger(":sign", PathBuf::from("/test/sign.md"));

        assert!(":sigx"
            .chars()
            .all(|c| matcher.process_keystroke(c).is_none()));
        matcher.backspace();
        let result = matcher.process_keystroke('n').unwrap();
        assert_eq!(result.trigger, ":sign");
        assert_eq!(result.chars_to_delete, 5);
    }
    #[test]
    fn test_longer_trigger_preferred_when_both_match() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger("sig", PathBuf::from("/test/short.md"));
        matcher.register_trigger(":sig", PathBuf::from("/test/long.md"));

        // Both suffixes finish on the same keystroke. Use the more specific one.
        let result = ":sig"
            .chars()
            .find_map(|c| matcher.process_keystroke(c))
            .unwrap();
        assert_eq!(result.trigger, ":sig");
        assert_eq!(result.chars_to_delete, 4);
    }
    #[test]
    fn test_match_after_buffer_clear() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type some text, then Enter (clears buffer), then trigger
        for c in "hello\n:sig".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, ":sig");
                return;
            }
        }
        panic!("Expected match for :sig");
    }

    // --- merged from tests/part_001.rs ---
    #[test]
    fn test_no_match_when_trigger_split_by_clear() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type ":si", then Enter (clears buffer), then "g"
        for c in ":si".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        matcher.process_keystroke('\n'); // Clear buffer

        // "g" alone shouldn't match
        assert!(matcher.process_keystroke('g').is_none());
    }
    #[test]
    fn test_trigger_in_middle_of_sentence() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type "Please sign here :sig thanks"
        for c in "Please sign here :sig".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, ":sig");
                return;
            }
        }
        panic!("Expected match for :sig");
    }
    #[test]
    fn test_multiple_triggers_same_text() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type ":sig" twice - should match twice
        let mut match_count = 0;

        for c in ":sig :sig".chars() {
            if matcher.process_keystroke(c).is_some() {
                match_count += 1;
            }
        }

        assert_eq!(match_count, 2);
    }
    #[test]
    fn test_trigger_with_numbers() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":addr1", PathBuf::from("/test/addr1.md"));

        for c in ":addr1".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, ":addr1");
                return;
            }
        }
        panic!("Expected match for :addr1");
    }
    #[test]
    fn a_shared_prefix_waits_for_the_longer_keyword_or_an_explicit_space() {
        let mut m = KeywordMatcher::new();
        for word in [";desk", ";deskbell", ";desk sign", ";dé"] {
            m.register_trigger(word, PathBuf::from(word));
        }
        let mut spell = |words: &str| {
            m.clear_buffer();
            words
                .chars()
                .filter_map(|c| m.process_keystroke(c))
                .map(|r| (r.trigger, r.chars_to_delete))
                .collect::<Vec<_>>()
        };
        assert!(spell(";desk").is_empty());
        assert!(spell(";deskb").is_empty());
        assert_eq!(spell(";deskbell"), [(";deskbell".into(), 9)]);
        assert_eq!(spell(";desk sign"), [(";desk sign".into(), 10)]);
        assert_eq!(spell(";desk  "), [(";desk".into(), 7)]);
        assert_eq!(spell(";dé"), [(";dé".into(), 3)]);
        m.unregister_trigger(";desk sign");
        m.clear_buffer();
        assert_eq!(
            ";desk "
                .chars()
                .find_map(|c| m.process_keystroke(c))
                .unwrap()
                .chars_to_delete,
            6
        );
        m.unregister_trigger(";deskbell");
        m.clear_buffer();
        assert_eq!(
            ";desk"
                .chars()
                .find_map(|c| m.process_keystroke(c))
                .unwrap()
                .chars_to_delete,
            5
        );
    }

    #[test]
    fn test_case_sensitive_triggers() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":Sig", PathBuf::from("/test/sig.md"));

        // Lowercase should NOT match
        for c in ":sig".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        matcher.clear_buffer();

        // Correct case should match
        for c in ":Si".chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        let result = matcher.process_keystroke('g');
        assert!(result.is_some());
        assert_eq!(result.unwrap().trigger, ":Sig");
    }
    // ========================================
    // Iterator and Inspection Tests
    // ========================================

    #[test]
    fn test_triggers_iterator() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));
        matcher.register_trigger("!today", PathBuf::from("/test/today.md"));

        let triggers: Vec<_> = matcher.triggers().collect();

        assert_eq!(triggers.len(), 2);
    }
    #[test]
    fn test_has_trigger_returns_true_for_registered() {
        let mut matcher = KeywordMatcher::new();
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        assert!(matcher.has_trigger(":sig"));
        assert!(!matcher.has_trigger(":nonexistent"));
    }
    // ========================================
    // Integration-style Tests
    // ========================================

    #[test]
    fn test_realistic_usage_scenario() {
        let mut matcher = KeywordMatcher::new();

        // Register common text expansion triggers
        matcher.register_trigger(":sig", PathBuf::from("/scriptlets/signature.md"));
        matcher.register_trigger(":email", PathBuf::from("/scriptlets/email.md"));
        matcher.register_trigger("!date", PathBuf::from("/scriptlets/date.md"));
        matcher.register_trigger("addr,,", PathBuf::from("/scriptlets/address.md"));

        // Simulate typing an email
        let text = "Dear John,\n\nThank you for your :email regarding the project.\n\nHere is my address: addr,,\n\nBest regards,\n:sig";

        let mut matches = Vec::new();

        for c in text.chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                matches.push(result.trigger.clone());
            }
        }

        // Should have matched :email, addr,,, and :sig
        // Note: \n clears buffer, so triggers after newlines still work
        assert!(matches.contains(&":email".to_string()));
        assert!(matches.contains(&"addr,,".to_string()));
        assert!(matches.contains(&":sig".to_string()));
    }
    #[test]
    fn test_buffer_wrapping_preserves_recent_context() {
        let mut matcher = KeywordMatcher::with_buffer_size(20);
        matcher.register_trigger(":sig", PathBuf::from("/test/sig.md"));

        // Type a lot of text to cause buffer trimming
        let long_text = "This is a very long sentence that will definitely exceed the buffer size ";
        for c in long_text.chars() {
            assert!(matcher.process_keystroke(c).is_none());
        }

        // Now type the trigger - should still match because buffer keeps recent chars
        for c in ":sig".chars() {
            if let Some(result) = matcher.process_keystroke(c) {
                assert_eq!(result.trigger, ":sig");
                return;
            }
        }
        panic!("Expected match for :sig after buffer wrap");
    }
}
