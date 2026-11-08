//! Day Page document binding — substrate-backed file session for today's page.

mod document;
mod fragment_lock;
mod fragment_text;
pub mod layout;
mod render;
mod sediment;
pub(crate) mod telemetry;
#[cfg(test)]
mod tests;

pub use document::{
    delete_note_permanently, set_note_pinned, trash_note, trash_note_with_undo, undo_trash_note,
    DayPageBinding, DayPageDocumentSession,
};
pub use fragment_text::{
    fragment_body, fragment_character_count, fragment_heading_range, fragment_markdown_link,
    fragment_passage, FragmentPassage,
};
pub use render::render_fragment_back_bar;
pub use sediment::{
    context_parts_from_day_page_markdown_links, day_page_markdown_reference_for_context_part,
    format_provenance_hint, fragment_reference_offset, join_day_page_clipboard_shelf,
    load_fragment_provenance, normalize_day_page_markdown_references, parse_day_page_segments,
    resolve_fragment_path, split_day_page_clipboard_shelf, ClipboardShelfItem, DayPageSegment,
    FragmentProvenance, FRAGMENT_BACK_ID,
};
