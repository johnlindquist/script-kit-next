//! Expected commands on a plain-text or image clipping. Compare IDs rather
//! than totals: losing Pin and adding an unrelated row must not pass. Relative
//! ordering and preview-dependent commands have their own behavioral checks.
use super::{builders::get_clipboard_history_context_actions, ClipboardEntryInfo};
use crate::clipboard_history::ContentType;

pub(super) fn assert_standard_actions(entry: &ClipboardEntryInfo) {
    let actions = get_clipboard_history_context_actions(entry);
    let mut expected = vec![
        "clip:clipboard_paste",
        "clip:clipboard_copy",
        "clip:clipboard_paste_keep_open",
        "clip:clipboard_share",
        "clip:clipboard_attach_to_ai",
        if entry.pinned { "clip:clipboard_unpin" } else { "clip:clipboard_pin" },
        "clip:clipboard_label",
        "clip:clipboard_toggle_recording",
        "clip:clipboard_keep_in_today",
        "clip:clipboard_save_file",
        "clip:clipboard_delete_recent",
        "clip:clipboard_delete",
        "clip:clipboard_delete_multiple",
        "clip:clipboard_delete_all",
    ];
    #[cfg(target_os = "macos")]
    expected.push("clip:clipboard_quick_look");
    match entry.content_type {
        ContentType::Text => expected.extend([
            "clip:clipboard_combine_below",
            "clip:clipboard_save_snippet",
        ]),
        ContentType::Image => {
            expected.push("clip:clipboard_ocr");
            #[cfg(target_os = "macos")]
            expected.extend([
                "clip:clipboard_open_with",
                "clip:clipboard_annotate_cleanshot",
                "clip:clipboard_upload_cleanshot",
            ]);
        }
        ref kind => panic!("no plain text/image test inventory for {kind:?}"),
    }
    let mut actual: Vec<_> = actions.iter().map(|a| a.id.as_str()).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(actual, expected, "unexpected commands for {:?}, pinned={}", entry.content_type, entry.pinned);
}
