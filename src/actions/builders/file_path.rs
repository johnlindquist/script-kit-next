use super::types::{Action, ActionCategory};
use crate::designs::icon_variations::IconName;
use crate::file_search::FileInfo;
use crate::prompts::PathInfo;
use std::path::Path;

// =========================================================================
// Current-directory context for file-search view-level actions
// =========================================================================

/// Sort mode for directory-browse file search views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileSearchSortMode {
    #[default]
    NameAsc,
    NameDesc,
    ModifiedDesc,
    ModifiedAsc,
}

/// Context for current-directory actions in the file-search actions dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSearchDirectoryInfo {
    pub path: String,
    pub name: String,
    pub sort_mode: FileSearchSortMode,
}

impl FileSearchDirectoryInfo {
    pub fn new(
        path: impl Into<String>,
        name: impl Into<String>,
        sort_mode: FileSearchSortMode,
    ) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            sort_mode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileSearchSortActionPlan {
    ActiveSort,
    AvailableSort,
}

impl FileSearchSortActionPlan {
    fn from_active(active: bool) -> Self {
        if active {
            Self::ActiveSort
        } else {
            Self::AvailableSort
        }
    }

    fn title(self, base: &str) -> String {
        match self {
            Self::ActiveSort => format!("{base} \u{2713}"),
            Self::AvailableSort => base.to_string(),
        }
    }

    fn description(self, base: &str) -> String {
        match self {
            Self::ActiveSort => format!("{base}. Current sort"),
            Self::AvailableSort => base.to_string(),
        }
    }
}

/// Build the canonical path action that opens Quick Terminal rooted at the path.
///
/// The filesystem work is intentionally deferred to dispatch; constructing
/// action lists must stay cheap for search rows.
pub fn open_in_quick_terminal_action(_path: &Path) -> Action {
    Action::new(
        "file:open_in_quick_terminal",
        "Open in Quick Terminal",
        Some("Opens Quick Terminal at this location".to_string()),
        ActionCategory::ScriptContext,
    )
    .with_icon(IconName::Terminal)
    .with_section("Share")
}

/// The ordering actions alone, for search results outside a browsed directory.
pub fn get_file_search_sort_actions(sort_mode: FileSearchSortMode) -> Vec<Action> {
    let dir = FileSearchDirectoryInfo::new(String::new(), String::new(), sort_mode);
    get_file_search_directory_actions(&dir)
        .into_iter()
        .filter(|a| a.id.starts_with("file:sort_"))
        .collect()
}

/// Build view-level actions for the current browsed directory.
pub fn get_file_search_directory_actions(dir_info: &FileSearchDirectoryInfo) -> Vec<Action> {
    let name_asc_active = dir_info.sort_mode == FileSearchSortMode::NameAsc;
    let name_desc_active = dir_info.sort_mode == FileSearchSortMode::NameDesc;
    let modified_desc_active = dir_info.sort_mode == FileSearchSortMode::ModifiedDesc;
    let modified_asc_active = dir_info.sort_mode == FileSearchSortMode::ModifiedAsc;
    let name_asc_plan = FileSearchSortActionPlan::from_active(name_asc_active);
    let name_desc_plan = FileSearchSortActionPlan::from_active(name_desc_active);
    let modified_desc_plan = FileSearchSortActionPlan::from_active(modified_desc_active);
    let modified_asc_plan = FileSearchSortActionPlan::from_active(modified_asc_active);

    let actions = vec![
        Action::new(
            "file:refresh_directory",
            "Refresh Directory",
            Some("Reloads the current directory listing".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("\u{2318}\u{21e7}R")
        .with_icon(IconName::Refresh)
        .with_section("Directory"),
        Action::new(
            "file:reveal_current_directory",
            "Reveal in Finder",
            Some("Shows the current directory in Finder".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("\u{2318}\u{21e7}F")
        .with_icon(IconName::FolderOpen)
        .with_section("Directory"),
        Action::new(
            "file:open_current_directory_in_quick_terminal",
            "Open in Quick Terminal",
            Some("Opens Quick Terminal at the current directory".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::Terminal)
        .with_section("Directory"),
        Action::new(
            "file:copy_current_directory_path",
            "Copy Directory Path",
            Some("Copies the current directory path to the clipboard".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("\u{2318}\u{21e7}C")
        .with_icon(IconName::Copy)
        .with_section("Directory"),
        Action::new(
            "file:sort_name_asc",
            name_asc_plan.title("Sort by Name (A\u{2192}Z)"),
            Some(name_asc_plan.description("Sorts alphabetically")),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::ArrowUp)
        .with_section("Sort"),
        Action::new(
            "file:sort_name_desc",
            name_desc_plan.title("Sort by Name (Z\u{2192}A)"),
            Some(name_desc_plan.description("Sorts reverse alphabetically")),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::ArrowDown)
        .with_section("Sort"),
        Action::new(
            "file:sort_modified_desc",
            modified_desc_plan.title("Sort by Modified (Newest)"),
            Some(modified_desc_plan.description("Sorts by most recently modified")),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::ArrowDown)
        .with_section("Sort"),
        Action::new(
            "file:sort_modified_asc",
            modified_asc_plan.title("Sort by Modified (Oldest)"),
            Some(modified_asc_plan.description("Sorts by least recently modified")),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::ArrowUp)
        .with_section("Sort"),
    ];

    tracing::debug!(
        target: "script_kit::actions",
        dir_path = %dir_info.path,
        ?dir_info.sort_mode,
        action_count = actions.len(),
        "Building current-directory actions for file search"
    );

    actions
}

// =========================================================================
// Shared secondary-command contract for file search
// =========================================================================

/// A single secondary command definition that drives the file-search action
/// list, footer text, and keyboard dispatch from one source of truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileSearchSecondaryCommand {
    pub action_id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub shortcut: &'static str,
    pub icon: IconName,
    /// Section header label for grouping in the actions dialog.
    pub section: &'static str,
    pub key: &'static str,
    pub requires_shift: bool,
    /// Whether ⌥ must be held too (⌘⌥C is Copy Filename, ⌘C is Copy File).
    pub requires_alt: bool,
    /// When true, this command is only available for files (not directories).
    pub files_only: bool,
    /// When true, this command is only available on macOS.
    pub macos_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileSearchSecondaryDescriptionPlan {
    StaticDescription,
    TrashItem,
}

impl FileSearchSecondaryDescriptionPlan {
    fn from_action_id(action_id: &str) -> Self {
        match action_id {
            "move_to_trash" => Self::TrashItem,
            _ => Self::StaticDescription,
        }
    }

    fn description(
        self,
        fallback_description: &'static str,
        item_plan: FileItemActionPlan,
    ) -> String {
        match self {
            Self::StaticDescription => fallback_description.to_string(),
            Self::TrashItem => format!("Moves this {} to the Trash", item_plan.item_noun()),
        }
    }
}

impl FileSearchSecondaryCommand {
    /// Whether this command applies to the given item type.
    pub(crate) fn supports(self, is_dir: bool) -> bool {
        if self.files_only && is_dir {
            return false;
        }
        #[cfg(not(target_os = "macos"))]
        if self.macos_only {
            return false;
        }
        true
    }

    /// Whether the given key event matches this command for the given item.
    #[allow(dead_code)] // used by binary target via include!() in main.rs
    pub(crate) fn matches(
        self,
        key: &str,
        has_cmd: bool,
        has_shift: bool,
        has_alt: bool,
        is_dir: bool,
    ) -> bool {
        if !has_cmd
            || has_shift != self.requires_shift
            || has_alt != self.requires_alt
            || !self.supports(is_dir)
        {
            return false;
        }
        match self.key {
            "backspace_or_delete" => {
                key.eq_ignore_ascii_case("backspace") || key.eq_ignore_ascii_case("delete")
            }
            expected => key.eq_ignore_ascii_case(expected),
        }
    }

    /// Build an `Action` from this command definition.
    pub(crate) fn to_action(self, file_info: &FileInfo) -> Action {
        let action_plan = FileItemActionPlan::from_is_dir(file_info.is_dir);
        let description_plan = FileSearchSecondaryDescriptionPlan::from_action_id(self.action_id);
        let description = description_plan.description(self.description, action_plan);

        Action::new(
            format!("file:{}", self.action_id),
            self.title,
            Some(description),
            ActionCategory::ScriptContext,
        )
        .with_shortcut(self.shortcut)
        .with_icon(self.icon)
        .with_section(self.section)
    }
}

/// The canonical list of secondary commands for the file-search surface.
/// Order here determines action-list order and footer label order.
pub(crate) const FILE_SEARCH_SECONDARY_COMMANDS: [FileSearchSecondaryCommand; 13] = [
    FileSearchSecondaryCommand {
        action_id: "open_with",
        title: "Open With\u{2026}",
        description: "Chooses which app opens this item",
        shortcut: "\u{2318}O",
        icon: IconName::FolderOpen,
        section: "Actions",
        key: "o",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: true,
    },
    FileSearchSecondaryCommand {
        action_id: "rename_path",
        title: "Rename\u{2026}",
        description: "Renames the selected file or folder",
        shortcut: "\u{2318}R",
        icon: IconName::Pencil,
        section: "Edit",
        key: "r",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "move_path",
        title: "Move to\u{2026}",
        description: "Moves the selected file or folder to another folder",
        shortcut: "\u{2318}\u{21e7}M",
        icon: IconName::FolderOpen,
        section: "Edit",
        key: "m",
        requires_shift: true,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "copy_to",
        title: "Copy to\u{2026}",
        description: "Copies the selected file or folder to another folder",
        shortcut: "\u{2318}\u{2325}\u{21e7}C",
        icon: IconName::Copy,
        section: "Edit",
        key: "c",
        requires_shift: true,
        requires_alt: true,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "duplicate_path",
        title: "Duplicate",
        description: "Creates a copy of the selected file or folder",
        shortcut: "\u{2318}D",
        icon: IconName::Copy,
        section: "Edit",
        key: "d",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "open_in_editor",
        title: "Open in Editor",
        description: "Opens this item in $EDITOR",
        shortcut: "\u{2318}E",
        icon: IconName::Pencil,
        section: "Edit",
        key: "e",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "copy_file",
        title: "Copy File",
        description: "Copies the file itself, ready to paste into Finder, Mail or a chat",
        shortcut: "\u{2318}C",
        icon: IconName::Copy,
        section: "Share",
        key: "c",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "paste_file",
        title: "Paste File",
        description: "Pastes the file into the app you were using",
        shortcut: "\u{2318}\u{21e7}V",
        icon: IconName::Copy,
        section: "Share",
        key: "v",
        requires_shift: true,
        requires_alt: false,
        files_only: false,
        macos_only: true,
    },
    FileSearchSecondaryCommand {
        action_id: "copy_filename",
        title: "Copy Filename",
        description: "Copies only the filename to the clipboard",
        shortcut: "\u{2318}\u{2325}C",
        icon: IconName::Copy,
        section: "Share",
        key: "c",
        requires_shift: false,
        requires_alt: true,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "copy_path",
        title: "Copy Path",
        description: "Copies the full path to the clipboard",
        shortcut: "\u{2318}\u{21e7}C",
        icon: IconName::Copy,
        section: "Share",
        key: "c",
        requires_shift: true,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "move_to_trash",
        title: "Move to Trash",
        description: "Moves the selected item to the Trash",
        shortcut: "\u{2318}\u{232b}",
        icon: IconName::Trash,
        section: "Destructive",
        key: "backspace_or_delete",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: false,
    },
    FileSearchSecondaryCommand {
        action_id: "quick_look",
        title: "Quick Look",
        description: "Previews this item with Quick Look",
        shortcut: "\u{2318}Y",
        icon: IconName::File,
        section: "Actions",
        key: "y",
        requires_shift: false,
        requires_alt: false,
        files_only: true,
        macos_only: true,
    },
    FileSearchSecondaryCommand {
        action_id: "show_info",
        title: "Show Info",
        description: "Shows file information in Finder",
        shortcut: "\u{2318}I",
        icon: IconName::File,
        section: "Actions",
        key: "i",
        requires_shift: false,
        requires_alt: false,
        files_only: false,
        macos_only: true,
    },
];

/// Resolve a keyboard shortcut to a secondary action ID using the shared contract.
#[allow(dead_code)] // used by binary target via include!() in main.rs
pub(crate) fn resolve_file_search_secondary_action_id(
    key: &str,
    has_cmd: bool,
    has_shift: bool,
    has_alt: bool,
    file_info: &FileInfo,
) -> Option<&'static str> {
    FILE_SEARCH_SECONDARY_COMMANDS
        .iter()
        .copied()
        .find(|command| command.matches(key, has_cmd, has_shift, has_alt, file_info.is_dir))
        .map(|command| command.action_id)
}

fn has_missing_file_context_fields(name: &str, path: &str) -> bool {
    name.trim().is_empty() || path.trim().is_empty()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileItemActionPlan {
    File,
    Directory,
}

impl FileItemActionPlan {
    fn from_is_dir(is_dir: bool) -> Self {
        if is_dir {
            Self::Directory
        } else {
            Self::File
        }
    }

    fn item_noun(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "folder",
        }
    }

    fn supports_attach_to_ai(self) -> bool {
        matches!(self, Self::File)
    }

    fn file_context_primary_action(self, name: &str) -> Action {
        match self {
            Self::File => Action::new(
                "file:open_file",
                format!("Open \"{}\"", name),
                Some("Opens with the default app".to_string()),
                ActionCategory::ScriptContext,
            )
            .with_shortcut("\u{21b5}")
            .with_icon(IconName::File)
            .with_section("Actions"),
            Self::Directory => Action::new(
                "file:open_directory",
                format!("Open \"{}\"", name),
                Some("Opens this folder".to_string()),
                ActionCategory::ScriptContext,
            )
            .with_shortcut("\u{21b5}")
            .with_icon(IconName::FolderOpen)
            .with_section("Actions"),
        }
    }

    fn path_context_primary_action(self, name: &str) -> Action {
        match self {
            Self::File => Action::new(
                "file:select_file",
                format!("Select \"{}\"", name),
                Some("Selects this file".to_string()),
                ActionCategory::ScriptContext,
            )
            .with_shortcut("↵")
            .with_icon(IconName::File),
            Self::Directory => Action::new(
                "file:open_directory",
                format!("Open \"{}\"", name),
                Some("Opens this directory".to_string()),
                ActionCategory::ScriptContext,
            )
            .with_shortcut("↵")
            .with_icon(IconName::FolderOpen),
        }
    }
}

/// The sentences of a small text file, in reading order, without Markdown markers.
pub fn readable_sentences(path: &Path) -> Vec<String> {
    let text_like = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "md" | "markdown" | "txt" | "text"
        )
    });
    let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 256 * 1024);
    if !text_like || !small {
        return Vec::new();
    }
    std::fs::read_to_string(path)
        .map(|t| split_sentences(&t))
        .unwrap_or_default()
}

/// Splits text into sentences at . ! ? followed by a space, and at line breaks.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches(['#', '-', '*', '>']).trim();
        if line.is_empty() || line.starts_with("---") || line.starts_with("```") {
            continue;
        }
        let mut current = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            current.push(*c);
            let ends =
                matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
            if ends {
                let s = current.trim().to_string();
                if s.chars().any(char::is_alphanumeric) {
                    out.push(s);
                }
                current.clear();
            }
        }
        let s = current.trim().to_string();
        if s.chars().any(char::is_alphanumeric) {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod sentence_tests {
    #[test]
    fn sentences_split_at_stops_and_lines() {
        assert_eq!(
            super::split_sentences("# Omega report\n\nShip it. Then rest! Done?\n- one more"),
            [
                "Omega report",
                "Ship it.",
                "Then rest!",
                "Done?",
                "one more"
            ]
        );
    }
}

/// Get actions specific to a file search result.
///
/// Actions vary based on whether the item is a file or directory:
/// - Directory: `file:open_directory` as primary
/// - File: `file:open_file` as primary, plus Quick Look and Attach to Agent Chat (macOS)
///
/// Secondary actions are driven by `FILE_SEARCH_SECONDARY_COMMANDS` — the
/// single source of truth shared with the footer and key handler.
pub fn get_file_context_actions(file_info: &FileInfo) -> Vec<Action> {
    if has_missing_file_context_fields(&file_info.name, &file_info.path) {
        tracing::warn!(
            target: "script_kit::actions",
            name = %file_info.name,
            path = %file_info.path,
            is_dir = file_info.is_dir,
            "Invalid file context info: missing path or name; returning no actions"
        );
        return Vec::new();
    }

    let mut actions = Vec::new();
    let action_plan = FileItemActionPlan::from_is_dir(file_info.is_dir);

    tracing::debug!(
        target: "script_kit::actions",
        name = %file_info.name,
        is_dir = file_info.is_dir,
        "Building file context actions"
    );

    // Primary action: open file or directory
    actions.push(action_plan.file_context_primary_action(&file_info.name));

    // Reveal in Finder — kept explicit (not a secondary keyboard command)
    actions.push(
        Action::new(
            "file:reveal_in_finder",
            "Reveal in Finder",
            Some("Shows this item in Finder".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("\u{2318}\u{21e7}F")
        .with_icon(IconName::FolderOpen)
        .with_section("Share"),
    );

    actions.push(open_in_quick_terminal_action(Path::new(&file_info.path)));

    // Secondary commands from the shared contract
    for command in FILE_SEARCH_SECONDARY_COMMANDS.iter().copied() {
        if !command.supports(file_info.is_dir) {
            continue;
        }
        actions.push(command.to_action(file_info));
    }

    // A readable text file can be heard one sentence at a time; each sentence is its own control.
    if !file_info.is_dir {
        for (i, sentence) in readable_sentences(Path::new(&file_info.path))
            .iter()
            .enumerate()
            .take(8)
        {
            let short: String = sentence.chars().take(48).collect();
            let more = if sentence.chars().count() > 48 {
                "…"
            } else {
                ""
            };
            actions.push(
                Action::new(
                    format!("file:speak_sentence:{i}"),
                    format!("Play Sentence {}: “{short}{more}”", i + 1),
                    Some("Read just this sentence of the file aloud".to_string()),
                    ActionCategory::ScriptContext,
                )
                .with_icon(IconName::PlayOutlined)
                .with_section("Read aloud"),
            );
        }
    }

    if action_plan.supports_attach_to_ai() {
        actions.push(
            Action::new(
                "file:attach_to_ai",
                "Attach to Agent Chat",
                Some("Attaches this file to Agent Chat".to_string()),
                ActionCategory::ScriptContext,
            )
            .with_shortcut("\u{2303}\u{2318}A")
            .with_icon(IconName::MessageCircle)
            .with_section("Actions"),
        );
    }

    actions
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::*;
    use crate::file_search::{FileInfo, FileType};

    #[test]
    fn test_get_file_context_actions_includes_show_info_on_macos() {
        let file_info = FileInfo {
            path: "/tmp/example.txt".to_string(),
            name: "example.txt".to_string(),
            file_type: FileType::File,
            is_dir: false,
        };

        let actions = get_file_context_actions(&file_info);
        let show_info = actions
            .iter()
            .find(|action| action.id == "file:show_info")
            .expect("missing show_info action");

        assert_eq!(show_info.title, "Show Info");
        assert_eq!(show_info.shortcut.as_deref(), Some("⌘I"));
    }
}

/// Get actions specific to a file/folder path
pub fn get_path_context_actions(path_info: &PathInfo) -> Vec<Action> {
    if has_missing_file_context_fields(&path_info.name, &path_info.path) {
        tracing::warn!(
            target: "script_kit::actions",
            name = %path_info.name,
            path = %path_info.path,
            is_dir = path_info.is_dir,
            "Invalid path context info: missing path or name; returning no actions"
        );
        return Vec::new();
    }

    let action_plan = FileItemActionPlan::from_is_dir(path_info.is_dir);
    let mut actions = vec![
        Action::new(
            "file:copy_path",
            "Copy Path",
            Some("Copies the full path to the clipboard".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("⌘⇧C")
        .with_icon(IconName::Copy),
        Action::new(
            "file:open_in_finder",
            "Reveal in Finder",
            Some("Shows this item in Finder".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("⌘⇧F")
        .with_icon(IconName::FolderOpen),
        open_in_quick_terminal_action(Path::new(&path_info.path)),
        Action::new(
            "file:open_in_editor",
            "Open in Editor",
            Some("Opens this item in $EDITOR".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("⌘E")
        .with_icon(IconName::Pencil),
        Action::new(
            "file:copy_filename",
            "Copy Filename",
            Some("Copies only the filename".to_string()),
            ActionCategory::ScriptContext,
        )
        .with_icon(IconName::Copy),
        Action::new(
            "file:move_to_trash",
            "Move to Trash",
            Some(format!(
                "Moves this {} to the Trash",
                action_plan.item_noun()
            )),
            ActionCategory::ScriptContext,
        )
        .with_shortcut("⌘⌫")
        .with_icon(IconName::Trash),
    ];

    actions.insert(0, action_plan.path_context_primary_action(&path_info.name));

    actions
}

#[cfg(test)]
mod namespace_tests {
    use super::*;
    use crate::designs::icon_variations::IconName;
    use crate::file_search::{FileInfo, FileType};

    fn sample_file_info(is_dir: bool) -> FileInfo {
        FileInfo {
            path: "/tmp/example".to_string(),
            name: "example".to_string(),
            file_type: if is_dir {
                FileType::Directory
            } else {
                FileType::File
            },
            is_dir,
        }
    }

    fn sample_path_info(is_dir: bool) -> PathInfo {
        PathInfo {
            path: "/tmp/example".to_string(),
            name: "example".to_string(),
            is_dir,
        }
    }

    #[test]
    fn move_to_ranks_the_folder_action_above_trash() {
        let actions = get_file_context_actions(&sample_file_info(false));
        let score = |id: &str, query: &str| {
            let action = actions.iter().find(|a| a.id == id).unwrap();
            crate::actions::ActionsDialog::score_action(action, query)
        };
        assert!(score("file:move_path", "move to") > score("file:move_to_trash", "move to"));
        assert!(score("file:move_to_trash", "trash") > score("file:move_path", "trash"));
    }

    #[test]
    fn test_get_file_context_actions_prefixes_ids_with_file_namespace() {
        let file_actions = get_file_context_actions(&sample_file_info(false));
        assert!(file_actions
            .iter()
            .all(|action| action.id.starts_with("file:")));

        let directory_actions = get_file_context_actions(&sample_file_info(true));
        assert!(directory_actions
            .iter()
            .all(|action| action.id.starts_with("file:")));
    }

    #[test]
    fn test_get_path_context_actions_prefixes_ids_with_file_namespace() {
        let file_actions = get_path_context_actions(&sample_path_info(false));
        assert!(file_actions
            .iter()
            .all(|action| action.id.starts_with("file:")));

        let directory_actions = get_path_context_actions(&sample_path_info(true));
        assert!(directory_actions
            .iter()
            .all(|action| action.id.starts_with("file:")));
    }

    #[test]
    fn test_get_file_context_actions_returns_empty_when_required_fields_missing() {
        let mut file_info = sample_file_info(false);
        file_info.path = "   ".to_string();

        let actions = get_file_context_actions(&file_info);

        assert!(actions.is_empty());
    }

    #[test]
    fn test_get_path_context_actions_returns_empty_when_required_fields_missing() {
        let mut path_info = sample_path_info(true);
        path_info.name = "   ".to_string();

        let actions = get_path_context_actions(&path_info);

        assert!(actions.is_empty());
    }

    #[test]
    fn test_get_file_context_actions_includes_attach_to_ai_for_files() {
        let actions = get_file_context_actions(&sample_file_info(false));
        let attach = actions
            .iter()
            .find(|action| action.id == "file:attach_to_ai")
            .expect("missing file attach_to_ai action");

        assert_eq!(attach.title, "Attach to Agent Chat");
        assert_eq!(
            attach.description.as_deref(),
            Some("Attaches this file to Agent Chat")
        );
        assert_eq!(attach.shortcut.as_deref(), Some("⌃⌘A"));
        assert_eq!(attach.icon, Some(IconName::MessageCircle));
    }

    #[test]
    fn test_get_file_context_actions_excludes_attach_to_ai_for_directories() {
        let actions = get_file_context_actions(&sample_file_info(true));

        assert!(
            actions
                .iter()
                .all(|action| action.id != "file:attach_to_ai"),
            "directories should not include attach_to_ai action"
        );
    }

    #[test]
    fn test_get_file_context_actions_includes_core_file_manager_verbs() {
        let file_info = FileInfo {
            path: "/tmp/example.txt".to_string(),
            name: "example.txt".to_string(),
            file_type: FileType::File,
            is_dir: false,
        };

        let actions = get_file_context_actions(&file_info);
        let ids: Vec<&str> = actions.iter().map(|action| action.id.as_str()).collect();

        assert!(ids.contains(&"file:open_file"), "missing file:open_file");
        assert!(
            ids.contains(&"file:reveal_in_finder"),
            "missing file:reveal_in_finder"
        );
        assert!(
            ids.contains(&"file:open_in_editor"),
            "missing file:open_in_editor"
        );
        assert!(
            ids.contains(&"file:open_in_quick_terminal"),
            "missing file:open_in_quick_terminal"
        );
        assert!(ids.contains(&"file:copy_path"), "missing file:copy_path");
        assert!(
            ids.contains(&"file:copy_filename"),
            "missing file:copy_filename"
        );
        assert!(
            ids.contains(&"file:move_to_trash"),
            "missing file:move_to_trash"
        );
    }

    #[test]
    fn test_open_in_quick_terminal_has_no_shortcut() {
        let actions = get_file_context_actions(&sample_file_info(false));
        let action = actions
            .iter()
            .find(|action| action.id == "file:open_in_quick_terminal")
            .expect("missing open_in_quick_terminal action");

        assert_eq!(action.title, "Open in Quick Terminal");
        assert_eq!(action.shortcut, None);
    }

    #[test]
    fn test_get_file_context_actions_directory_uses_correct_primary_and_trash_label() {
        let dir_info = FileInfo {
            path: "/tmp/my_folder".to_string(),
            name: "my_folder".to_string(),
            file_type: FileType::Directory,
            is_dir: true,
        };

        let actions = get_file_context_actions(&dir_info);
        let ids: Vec<&str> = actions.iter().map(|action| action.id.as_str()).collect();

        assert!(
            ids.contains(&"file:open_directory"),
            "directory should have file:open_directory"
        );
        assert!(
            !ids.contains(&"file:open_file"),
            "directory should not have file:open_file"
        );
        assert!(
            !ids.contains(&"file:attach_to_ai"),
            "directory should not have file:attach_to_ai"
        );

        let trash = actions
            .iter()
            .find(|action| action.id == "file:move_to_trash")
            .expect("missing move_to_trash for directory");
        assert_eq!(
            trash.description.as_deref(),
            Some("Moves this folder to the Trash")
        );
    }

    #[test]
    fn test_file_and_path_copy_actions_share_copy_icon() {
        let file_actions = get_file_context_actions(&sample_file_info(false));
        let path_actions = get_path_context_actions(&sample_path_info(false));

        let file_copy_path = file_actions
            .iter()
            .find(|action| action.id == "file:copy_path")
            .expect("missing file copy_path action");
        let file_copy_filename = file_actions
            .iter()
            .find(|action| action.id == "file:copy_filename")
            .expect("missing file copy_filename action");
        let path_copy_path = path_actions
            .iter()
            .find(|action| action.id == "file:copy_path")
            .expect("missing path copy_path action");
        let path_copy_filename = path_actions
            .iter()
            .find(|action| action.id == "file:copy_filename")
            .expect("missing path copy_filename action");

        assert_eq!(file_copy_path.icon, Some(IconName::Copy));
        assert_eq!(file_copy_filename.icon, Some(IconName::Copy));
        assert_eq!(path_copy_path.icon, Some(IconName::Copy));
        assert_eq!(path_copy_filename.icon, Some(IconName::Copy));
    }
}

#[cfg(test)]
mod secondary_command_contract_tests {
    use super::*;
    use crate::file_search::{FileInfo, FileType};

    fn make_file(name: &str, path: &str) -> FileInfo {
        FileInfo {
            path: path.to_string(),
            name: name.to_string(),
            file_type: FileType::File,
            is_dir: false,
        }
    }

    fn make_dir(name: &str, path: &str) -> FileInfo {
        FileInfo {
            path: path.to_string(),
            name: name.to_string(),
            file_type: FileType::Directory,
            is_dir: true,
        }
    }

    // --- Shared contract: stable IDs ---

    #[test]
    fn secondary_command_ids_are_stable() {
        let ids: Vec<&str> = FILE_SEARCH_SECONDARY_COMMANDS
            .iter()
            .map(|c| c.action_id)
            .collect();
        assert_eq!(
            ids,
            vec![
                "open_with",
                "rename_path",
                "move_path",
                "copy_to",
                "duplicate_path",
                "open_in_editor",
                "copy_file",
                "paste_file",
                "copy_filename",
                "copy_path",
                "move_to_trash",
                "quick_look",
                "show_info",
            ]
        );
    }

    #[test]
    fn secondary_command_shortcuts_are_stable() {
        let shortcuts: Vec<&str> = FILE_SEARCH_SECONDARY_COMMANDS
            .iter()
            .map(|c| c.shortcut)
            .collect();
        assert_eq!(
            shortcuts,
            vec![
                "\u{2318}O",
                "\u{2318}R",
                "\u{2318}\u{21e7}M",
                "\u{2318}\u{2325}\u{21e7}C",
                "\u{2318}D",
                "\u{2318}E",
                "\u{2318}C",
                "\u{2318}\u{21e7}V",
                "\u{2318}\u{2325}C",
                "\u{2318}\u{21e7}C",
                "\u{2318}\u{232b}",
                "\u{2318}Y",
                "\u{2318}I",
            ]
        );
    }

    // --- Directory: exclude Quick Look, include the rest ---

    #[test]
    fn directory_excludes_quick_look() {
        let dir = make_dir("photos", "/tmp/photos");
        let actions = get_file_context_actions(&dir);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();
        assert!(
            !ids.contains(&"file:quick_look"),
            "Directories must not have Quick Look"
        );
    }

    #[test]
    fn directory_includes_all_non_file_only_secondary_commands() {
        let dir = make_dir("photos", "/tmp/photos");
        let actions = get_file_context_actions(&dir);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();

        for cmd in FILE_SEARCH_SECONDARY_COMMANDS.iter() {
            if cmd.files_only || cmd.macos_only {
                continue;
            }
            let expected_id = format!("file:{}", cmd.action_id);
            assert!(
                ids.contains(&expected_id.as_str()),
                "Directory should have {expected_id}"
            );
        }
    }

    // --- File on macOS: Quick Look and Attach to Agent Chat ---

    #[cfg(target_os = "macos")]
    #[test]
    fn file_on_macos_includes_quick_look() {
        let file = make_file("photo.png", "/tmp/photo.png");
        let actions = get_file_context_actions(&file);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();
        assert!(
            ids.contains(&"file:quick_look"),
            "Files on macOS should have Quick Look"
        );
    }

    #[test]
    fn file_includes_attach_to_ai() {
        let file = make_file("data.csv", "/tmp/data.csv");
        let actions = get_file_context_actions(&file);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();
        assert!(
            ids.contains(&"file:attach_to_ai"),
            "Files should have Attach to Agent Chat"
        );
    }

    #[test]
    fn directory_excludes_attach_to_ai() {
        let dir = make_dir("photos", "/tmp/photos");
        let actions = get_file_context_actions(&dir);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();
        assert!(
            !ids.contains(&"file:attach_to_ai"),
            "Directories must not have Attach to Agent Chat"
        );
    }

    // --- Keyboard resolver ---

    #[test]
    fn resolver_cmd_c_copies_the_file_and_cmd_alt_c_the_name() {
        let dir = make_dir("photos", "/tmp/photos");
        assert_eq!(
            resolve_file_search_secondary_action_id("c", true, false, false, &dir),
            Some("copy_file")
        );
        assert_eq!(
            resolve_file_search_secondary_action_id("c", true, false, true, &dir),
            Some("copy_filename")
        );
        assert_eq!(
            resolve_file_search_secondary_action_id("c", true, true, true, &dir),
            Some("copy_to")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn resolver_open_with_and_paste_file() {
        let file = make_file("data.csv", "/tmp/data.csv");
        assert_eq!(
            resolve_file_search_secondary_action_id("o", true, false, false, &file),
            Some("open_with")
        );
        assert_eq!(
            resolve_file_search_secondary_action_id("v", true, true, false, &file),
            Some("paste_file")
        );
    }

    #[test]
    fn resolver_cmd_shift_c_resolves_to_copy_path() {
        let file = make_file("data.csv", "/tmp/data.csv");
        assert_eq!(
            resolve_file_search_secondary_action_id("c", true, true, false, &file),
            Some("copy_path")
        );
    }

    #[test]
    fn resolver_cmd_y_on_directory_returns_none() {
        let dir = make_dir("photos", "/tmp/photos");
        assert_eq!(
            resolve_file_search_secondary_action_id("y", true, false, false, &dir),
            None,
            "Quick Look must not resolve for directories"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn resolver_cmd_y_on_file_returns_quick_look() {
        let file = make_file("photo.png", "/tmp/photo.png");
        assert_eq!(
            resolve_file_search_secondary_action_id("y", true, false, false, &file),
            Some("quick_look")
        );
    }

    #[test]
    fn resolver_cmd_r_resolves_to_rename() {
        let file = make_file("data.csv", "/tmp/data.csv");
        assert_eq!(
            resolve_file_search_secondary_action_id("r", true, false, false, &file),
            Some("rename_path")
        );
    }

    #[test]
    fn resolver_cmd_shift_m_resolves_to_move() {
        let dir = make_dir("photos", "/tmp/photos");
        assert_eq!(
            resolve_file_search_secondary_action_id("m", true, true, false, &dir),
            Some("move_path")
        );
    }

    #[test]
    fn resolver_cmd_backspace_resolves_to_trash() {
        let file = make_file("temp.log", "/tmp/temp.log");
        assert_eq!(
            resolve_file_search_secondary_action_id("backspace", true, false, false, &file),
            Some("move_to_trash")
        );
    }

    #[test]
    fn resolver_cmd_delete_resolves_to_trash() {
        let file = make_file("temp.log", "/tmp/temp.log");
        assert_eq!(
            resolve_file_search_secondary_action_id("delete", true, false, false, &file),
            Some("move_to_trash")
        );
    }

    #[test]
    fn resolver_without_cmd_returns_none() {
        let file = make_file("data.csv", "/tmp/data.csv");
        assert_eq!(
            resolve_file_search_secondary_action_id("c", false, false, false, &file),
            None,
            "Without Cmd held, nothing should match"
        );
    }

    #[test]
    fn resolver_cmd_e_resolves_to_open_in_editor() {
        let dir = make_dir("src", "/tmp/src");
        assert_eq!(
            resolve_file_search_secondary_action_id("e", true, false, false, &dir),
            Some("open_in_editor")
        );
    }

    #[test]
    fn resolver_cmd_t_has_no_terminal_binding() {
        let dir = make_dir("src", "/tmp/src");
        assert_eq!(
            resolve_file_search_secondary_action_id("t", true, false, false, &dir),
            None
        );
    }

    // --- Action generation uses shared contract ---

    #[test]
    fn get_file_context_actions_secondary_ids_match_contract() {
        let file = make_file("data.csv", "/tmp/data.csv");
        let actions = get_file_context_actions(&file);
        let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();

        for cmd in FILE_SEARCH_SECONDARY_COMMANDS.iter() {
            if !cmd.supports(file.is_dir) {
                continue;
            }
            let expected_id = format!("file:{}", cmd.action_id);
            assert!(
                ids.contains(&expected_id.as_str()),
                "File actions should include {expected_id}"
            );
        }
    }

    #[test]
    fn get_file_context_actions_secondary_shortcuts_match_contract() {
        let file = make_file("data.csv", "/tmp/data.csv");
        let actions = get_file_context_actions(&file);

        for cmd in FILE_SEARCH_SECONDARY_COMMANDS.iter() {
            if !cmd.supports(file.is_dir) {
                continue;
            }
            let expected_id = format!("file:{}", cmd.action_id);
            let action = actions
                .iter()
                .find(|a| a.id == expected_id)
                .unwrap_or_else(|| panic!("missing action {expected_id}"));
            assert_eq!(
                action.shortcut.as_deref(),
                Some(cmd.shortcut),
                "Shortcut mismatch for {expected_id}"
            );
        }
    }

    #[test]
    fn trash_description_varies_by_item_type() {
        let file = make_file("temp.log", "/tmp/temp.log");
        let dir = make_dir("build", "/tmp/build");

        let file_actions = get_file_context_actions(&file);
        let dir_actions = get_file_context_actions(&dir);

        let file_trash = file_actions
            .iter()
            .find(|a| a.id == "file:move_to_trash")
            .expect("missing trash for file");
        let dir_trash = dir_actions
            .iter()
            .find(|a| a.id == "file:move_to_trash")
            .expect("missing trash for dir");

        assert!(file_trash
            .description
            .as_ref()
            .is_some_and(|d| d.contains("file")));
        assert!(dir_trash
            .description
            .as_ref()
            .is_some_and(|d| d.contains("folder")));
    }
}
