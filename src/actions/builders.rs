//! Action builders
//!
//! Factory functions for creating context-specific action lists.

// Re-export action types into the builders module namespace so
// submodules can import them as `super::types::*`.
pub(super) mod types {
    pub use crate::actions::types::{Action, ActionCategory, ScriptInfo};
}

// Flat re-exports for test submodules that do `use super::*`.
#[cfg(test)]
pub(super) use crate::actions::types::{Action, ActionCategory, ScriptInfo};

mod chat;
mod clipboard;
mod emoji;
mod file_path;
mod notes;
mod script_context;
mod scriptlet;
mod shared;

pub use chat::{get_chat_composer_actions, ChatComposerFacts, ChatModelInfo, ChatPromptInfo};
pub use clipboard::{
    get_clipboard_delete_recent_route, ClipboardEntryInfo, RecentWindow, DELETE_RECENT_ACTION_ID,
};
pub use emoji::{
    emoji_tone_action_id, emoji_unicode_text, get_emoji_context_actions, EmojiActionInfo,
    EmojiPickerAction,
};
pub use notes::{NewChatModelInfo, NewChatPresetInfo, NoteSwitcherNoteInfo, NotesInfo};
pub use shared::to_deeplink_name;

#[allow(unused_imports)]
pub(crate) use scriptlet::get_scriptlet_defined_actions;
#[allow(unused_imports)]
pub(crate) use shared::format_shortcut_hint;

#[allow(unused_imports)]
pub use chat::get_chat_model_picker_actions;
pub(crate) use chat::get_chat_root_route_with_facts;
#[allow(unused_imports)]
pub use chat::{get_ai_command_bar_actions, get_chat_context_actions};
#[allow(unused_imports)]
pub use chat::{
    get_chat_model_picker_route, get_chat_root_route, CHAT_CHANGE_MODEL_ACTION_ID,
    CHAT_MODEL_PICKER_ROUTE_ID, CHAT_ROOT_ROUTE_ID,
};
pub use clipboard::get_clipboard_history_context_actions;
pub(crate) use file_path::resolve_file_search_secondary_action_id;
pub use file_path::{
    get_file_context_actions, get_file_search_directory_actions, get_file_search_sort_actions,
    get_path_context_actions, readable_sentences, FileSearchDirectoryInfo, FileSearchSortMode,
};
pub(crate) use notes::get_canonical_note_search_actions;
pub use notes::{
    get_day_note_switcher_actions, get_new_chat_actions, get_note_switcher_actions,
    get_notes_command_bar_actions,
};
pub(crate) use script_context::{get_global_actions, get_script_context_actions};
pub use scriptlet::get_scriptlet_context_actions_with_custom;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "builders_tests.rs"]
mod builders_extended_tests;
