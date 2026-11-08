//! Markdown preview rendering for Notes.
//!
//! Uses pulldown-cmark to parse markdown and renders to GPUI StyledText with highlights.

use gpui::{
    div, px, AnyElement, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    IntoElement, ParentElement, StatefulInteractiveElement, Styled, StyledText, UnderlineStyle,
};
use gpui_component::theme::{Theme, ThemeMode};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

use crate::notes::code_highlight::highlight_code_lines;

// =============================================================================
// Markdown rendering opacity tokens — code-block / inline-code backgrounds
// =============================================================================

/// Inline code background alpha for dark themes.
const CODE_INLINE_BG_ALPHA_DARK: f32 = 0.28;

/// Code fence block background alpha for dark themes.
const CODE_BLOCK_BG_ALPHA_DARK: f32 = 0.20;

/// Inline code background alpha for light themes (higher for visibility).
const CODE_INLINE_BG_ALPHA_LIGHT: f32 = 0.45;

/// Code fence block background alpha for light themes.
const CODE_BLOCK_BG_ALPHA_LIGHT: f32 = 0.35;

/// Border alpha applied to code-related elements.
const CODE_BORDER_ALPHA: f32 = 0.4;

/// Gap between top-level markdown blocks (px).
const BLOCK_GAP: f32 = 8.0;

/// Convert hex color to HSLA
fn hex_to_hsla(hex: u32) -> Hsla {
    let color = gpui::rgb(hex);
    color.into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownText {
    pub text: String,
    pub spans: Vec<MarkdownSpan>,
}

impl MarkdownText {
    fn new() -> Self {
        Self {
            text: String::new(),
            spans: Vec::new(),
        }
    }

    fn push_text(&mut self, chunk: &str, style: SpanStyle) {
        if chunk.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(chunk);
        let end = self.text.len();
        if style.is_default() {
            return;
        }
        if let Some(last) = self.spans.last_mut() {
            if last.style == style && last.range.end == start {
                last.range.end = end;
                return;
            }
        }
        self.spans.push(MarkdownSpan {
            range: start..end,
            style,
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownSpan {
    pub range: Range<usize>,
    pub style: SpanStyle,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

impl SpanStyle {
    fn is_default(&self) -> bool {
        !self.bold && !self.italic && !self.code && self.link.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Paragraph(MarkdownText),
    Heading {
        level: u8,
        text: MarkdownText,
    },
    ListItem {
        ordered: bool,
        number: usize,
        indent: usize,
        text: MarkdownText,
        /// Some(checked) when this is a task list item (`- [ ]` / `- [x]`).
        checked: Option<bool>,
        /// Byte range of the task marker in the source markdown, used to
        /// toggle the checkbox from the preview.
        marker_range: Option<Range<usize>>,
    },
    CodeBlock {
        language: Option<String>,
        text: String,
    },
    /// A pipe table: the header row, then the body rows, each a list of cells.
    Table {
        header: Vec<MarkdownText>,
        rows: Vec<Vec<MarkdownText>>,
    },
}

/// A table being read: rows of cells, the first row being the header.
#[derive(Default)]
struct TableBuilder {
    rows: Vec<Vec<MarkdownText>>,
    in_head: bool,
    head_rows: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BlockKind {
    Paragraph,
    Heading(u8),
    ListItem {
        ordered: bool,
        number: usize,
        indent: usize,
        checked: Option<bool>,
        marker_range: Option<Range<usize>>,
    },
    CodeBlock {
        language: Option<String>,
    },
}

struct BlockBuilder {
    kind: BlockKind,
    text: MarkdownText,
    code_text: String,
}

impl BlockBuilder {
    fn new(kind: BlockKind) -> Self {
        Self {
            kind,
            text: MarkdownText::new(),
            code_text: String::new(),
        }
    }

    fn finish(self) -> Option<MarkdownBlock> {
        match self.kind {
            BlockKind::Paragraph => {
                if self.text.text.trim().is_empty() {
                    None
                } else {
                    Some(MarkdownBlock::Paragraph(self.text))
                }
            }
            BlockKind::Heading(level) => Some(MarkdownBlock::Heading {
                level,
                text: self.text,
            }),
            BlockKind::ListItem {
                ordered,
                number,
                indent,
                checked,
                marker_range,
            } => Some(MarkdownBlock::ListItem {
                ordered,
                number,
                indent,
                text: self.text,
                checked,
                marker_range,
            }),
            BlockKind::CodeBlock { language } => Some(MarkdownBlock::CodeBlock {
                language,
                text: self.code_text,
            }),
        }
    }
}

#[derive(Default)]
struct InlineState {
    bold_depth: usize,
    italic_depth: usize,
    link_stack: Vec<String>,
}

impl InlineState {
    fn current_style(&self) -> SpanStyle {
        SpanStyle {
            bold: self.bold_depth > 0,
            italic: self.italic_depth > 0,
            code: false,
            link: self.link_stack.last().cloned(),
        }
    }

    fn with_code(&self) -> SpanStyle {
        let mut style = self.current_style();
        style.code = true;
        style
    }
}

struct ListState {
    ordered: bool,
    next_number: usize,
}

fn flush_current(current: &mut Option<BlockBuilder>, blocks: &mut Vec<MarkdownBlock>) {
    if let Some(builder) = current.take() {
        if let Some(block) = builder.finish() {
            blocks.push(block);
        }
    }
}

/// Parse markdown into blocks with inline style spans using pulldown-cmark.
pub fn parse_markdown(markdown: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut current: Option<BlockBuilder> = None;
    let mut inline = InlineState::default();
    let mut list_stack: Vec<ListState> = Vec::new();

    let mut options = Options::all();
    options.remove(Options::ENABLE_DEFINITION_LIST);

    let mut table: Option<TableBuilder> = None;
    let parser = Parser::new_ext(markdown, options);
    for (event, source_range) in parser.into_offset_iter() {
        // Inside a table, cells collect their own text; nothing else becomes a block.
        if let Some(t) = table.as_mut() {
            match &event {
                Event::End(TagEnd::Table) => {
                    let mut rows = std::mem::take(&mut t.rows);
                    let header = if rows.is_empty() {
                        Vec::new()
                    } else {
                        rows.remove(0)
                    };
                    blocks.push(MarkdownBlock::Table { header, rows });
                    table = None;
                }
                Event::Start(Tag::TableHead) => {
                    t.in_head = true;
                    t.rows.push(Vec::new());
                    t.head_rows += 1;
                }
                Event::End(TagEnd::TableHead) => t.in_head = false,
                Event::Start(Tag::TableRow) => t.rows.push(Vec::new()),
                Event::Start(Tag::TableCell) => {
                    if let Some(row) = t.rows.last_mut() {
                        row.push(MarkdownText::new());
                    }
                }
                Event::Start(Tag::Strong) => inline.bold_depth += 1,
                Event::End(TagEnd::Strong) => {
                    inline.bold_depth = inline.bold_depth.saturating_sub(1)
                }
                Event::Start(Tag::Emphasis) => inline.italic_depth += 1,
                Event::End(TagEnd::Emphasis) => {
                    inline.italic_depth = inline.italic_depth.saturating_sub(1)
                }
                Event::Text(text) | Event::Code(text) => {
                    let style = if matches!(event, Event::Code(_)) {
                        inline.with_code()
                    } else {
                        inline.current_style()
                    };
                    if let Some(cell) = t.rows.last_mut().and_then(|r| r.last_mut()) {
                        cell.push_text(text, style);
                    }
                }
                _ => {}
            }
            continue;
        }
        if matches!(event, Event::Start(Tag::Table(_))) {
            flush_current(&mut current, &mut blocks);
            table = Some(TableBuilder::default());
            continue;
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    let in_list_item = current
                        .as_ref()
                        .is_some_and(|b| matches!(&b.kind, BlockKind::ListItem { .. }));
                    if !in_list_item {
                        flush_current(&mut current, &mut blocks);
                        current = Some(BlockBuilder::new(BlockKind::Paragraph));
                    }
                }
                Tag::Heading { level, .. } => {
                    flush_current(&mut current, &mut blocks);
                    current = Some(BlockBuilder::new(BlockKind::Heading(heading_level_to_u8(
                        level,
                    ))));
                }
                Tag::List(start) => {
                    let ordered = start.is_some();
                    let next_number = start.unwrap_or(1) as usize;
                    list_stack.push(ListState {
                        ordered,
                        next_number,
                    });
                }
                Tag::Item => {
                    let (ordered, number, indent) = list_stack
                        .last()
                        .map(|state| {
                            (
                                state.ordered,
                                state.next_number,
                                list_stack.len().saturating_sub(1),
                            )
                        })
                        .unwrap_or((false, 1, 0));
                    flush_current(&mut current, &mut blocks);
                    current = Some(BlockBuilder::new(BlockKind::ListItem {
                        ordered,
                        number,
                        indent,
                        checked: None,
                        marker_range: None,
                    }));
                }
                Tag::CodeBlock(kind) => {
                    flush_current(&mut current, &mut blocks);
                    let language = match kind {
                        CodeBlockKind::Fenced(lang) if !lang.is_empty() => Some(lang.to_string()),
                        _ => None,
                    };
                    current = Some(BlockBuilder::new(BlockKind::CodeBlock { language }));
                }
                Tag::Strong => {
                    inline.bold_depth += 1;
                }
                Tag::Emphasis => {
                    inline.italic_depth += 1;
                }
                Tag::Link { dest_url, .. } => {
                    inline.link_stack.push(dest_url.to_string());
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Paragraph => {
                    let in_list_item = current
                        .as_ref()
                        .is_some_and(|b| matches!(&b.kind, BlockKind::ListItem { .. }));
                    if !in_list_item {
                        flush_current(&mut current, &mut blocks);
                    }
                }
                TagEnd::Heading(_) => {
                    flush_current(&mut current, &mut blocks);
                }
                TagEnd::Item => {
                    flush_current(&mut current, &mut blocks);
                    if let Some(state) = list_stack.last_mut() {
                        state.next_number += 1;
                    }
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::CodeBlock => {
                    flush_current(&mut current, &mut blocks);
                }
                TagEnd::Strong => {
                    inline.bold_depth = inline.bold_depth.saturating_sub(1);
                }
                TagEnd::Emphasis => {
                    inline.italic_depth = inline.italic_depth.saturating_sub(1);
                }
                TagEnd::Link => {
                    inline.link_stack.pop();
                }
                _ => {}
            },
            Event::Text(text) => {
                if current.is_none() {
                    current = Some(BlockBuilder::new(BlockKind::Paragraph));
                }
                if let Some(ref mut builder) = current {
                    match builder.kind {
                        BlockKind::CodeBlock { .. } => builder.code_text.push_str(&text),
                        _ => builder.text.push_text(&text, inline.current_style()),
                    }
                }
            }
            Event::Code(text) => {
                if current.is_none() {
                    current = Some(BlockBuilder::new(BlockKind::Paragraph));
                }
                if let Some(ref mut builder) = current {
                    builder.text.push_text(&text, inline.with_code());
                }
            }
            Event::TaskListMarker(is_checked) => {
                if let Some(ref mut builder) = current {
                    if let BlockKind::ListItem {
                        ref mut checked,
                        ref mut marker_range,
                        ..
                    } = builder.kind
                    {
                        *checked = Some(is_checked);
                        *marker_range = Some(source_range.clone());
                    }
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if current.is_none() {
                    current = Some(BlockBuilder::new(BlockKind::Paragraph));
                }
                if let Some(ref mut builder) = current {
                    match builder.kind {
                        BlockKind::CodeBlock { .. } => builder.code_text.push('\n'),
                        _ => builder.text.push_text("\n", inline.current_style()),
                    }
                }
            }
            _ => {}
        }
    }

    flush_current(&mut current, &mut blocks);
    blocks
}

fn heading_level_to_u8(level: pulldown_cmark::HeadingLevel) -> u8 {
    match level {
        pulldown_cmark::HeadingLevel::H1 => 1,
        pulldown_cmark::HeadingLevel::H2 => 2,
        pulldown_cmark::HeadingLevel::H3 => 3,
        pulldown_cmark::HeadingLevel::H4 => 4,
        pulldown_cmark::HeadingLevel::H5 => 5,
        pulldown_cmark::HeadingLevel::H6 => 6,
    }
}

struct RenderStyles {
    text: Hsla,
    muted: Hsla,
    link: Hsla,
    code_bg: Hsla,
    code_block_bg: Hsla,
    border: Hsla,
    mono_font: String,
    is_dark: bool,
}

impl RenderStyles {
    fn from_theme(theme: &Theme) -> Self {
        let is_dark = matches!(theme.mode, ThemeMode::Dark);
        // Use higher opacity for light mode since subtle backgrounds are harder to see
        let (code_bg_alpha, code_block_bg_alpha) = if is_dark {
            (CODE_INLINE_BG_ALPHA_DARK, CODE_BLOCK_BG_ALPHA_DARK)
        } else {
            (CODE_INLINE_BG_ALPHA_LIGHT, CODE_BLOCK_BG_ALPHA_LIGHT)
        };
        let code_bg = with_alpha(theme.muted, code_bg_alpha);
        let code_block_bg = with_alpha(theme.muted, code_block_bg_alpha);
        Self {
            text: theme.foreground,
            muted: theme.muted_foreground,
            link: theme.link,
            code_bg,
            code_block_bg,
            border: with_alpha(theme.border, CODE_BORDER_ALPHA),
            mono_font: theme.mono_font_family.to_string(),
            is_dark,
        }
    }
}

fn with_alpha(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

/// Callback invoked when a task checkbox is clicked in the preview.
/// Receives the byte range of the task marker in the source markdown and
/// the current checked state.
pub type TaskToggleHandler =
    std::rc::Rc<dyn Fn(Range<usize>, bool, &mut gpui::Window, &mut gpui::App)>;

/// Render markdown to GPUI elements using StyledText + HighlightStyle.
pub fn render_markdown_preview(markdown: &str, theme: &Theme) -> impl IntoElement {
    render_markdown_preview_impl(markdown, theme, None)
}

/// Render markdown with clickable task checkboxes.
pub fn render_markdown_preview_interactive(
    markdown: &str,
    theme: &Theme,
    on_toggle_task: TaskToggleHandler,
) -> impl IntoElement {
    render_markdown_preview_impl(markdown, theme, Some(on_toggle_task))
}

fn render_markdown_preview_impl(
    markdown: &str,
    theme: &Theme,
    on_toggle_task: Option<TaskToggleHandler>,
) -> impl IntoElement {
    let styles = RenderStyles::from_theme(theme);
    let blocks = parse_markdown(markdown);

    let mut container = div()
        .flex()
        .flex_col()
        .gap(px(BLOCK_GAP))
        .w_full()
        .min_w_0()
        .text_sm();

    for (index, block) in blocks.iter().enumerate() {
        container = container.child(render_block(block, &styles, index, on_toggle_task.as_ref()));
    }

    container
}

fn render_task_checkbox(
    index: usize,
    checked: bool,
    marker_range: Option<&Range<usize>>,
    styles: &RenderStyles,
    on_toggle_task: Option<&TaskToggleHandler>,
) -> AnyElement {
    let glyph = if checked { "☑" } else { "☐" };
    let color = if checked { styles.muted } else { styles.text };
    let base = div()
        .id(("notes-task-checkbox", index))
        .text_color(color)
        .child(glyph);

    match (on_toggle_task, marker_range) {
        (Some(handler), Some(range)) => {
            let handler = handler.clone();
            let range = range.clone();
            base.cursor_pointer()
                .hover(|s| s.text_color(styles.link))
                .on_click(move |_, window, cx| {
                    handler(range.clone(), checked, window, cx);
                })
                .into_any_element()
        }
        _ => base.into_any_element(),
    }
}

fn render_block(
    block: &MarkdownBlock,
    styles: &RenderStyles,
    index: usize,
    on_toggle_task: Option<&TaskToggleHandler>,
) -> AnyElement {
    match block {
        MarkdownBlock::Paragraph(text) => div()
            .text_color(styles.text)
            .child(styled_text(text, styles))
            .into_any_element(),
        MarkdownBlock::Heading { level, text } => {
            let base = div()
                .text_color(styles.text)
                .child(styled_text(text, styles));
            let sized = match level {
                1 => base.text_lg().font_weight(FontWeight::BOLD),
                2 => base.text_base().font_weight(FontWeight::BOLD),
                3 => base.text_sm().font_weight(FontWeight::SEMIBOLD),
                4 => base.text_sm().font_weight(FontWeight::SEMIBOLD),
                5 => base.text_sm().text_color(styles.muted),
                _ => base.text_xs().text_color(styles.muted),
            };
            sized.into_any_element()
        }
        MarkdownBlock::ListItem {
            ordered,
            number,
            indent,
            text,
            checked,
            marker_range,
        } => {
            let marker: AnyElement = match checked {
                Some(checked) => render_task_checkbox(
                    index,
                    *checked,
                    marker_range.as_ref(),
                    styles,
                    on_toggle_task,
                ),
                None => {
                    let bullet = if *ordered {
                        format!("{}.", number)
                    } else {
                        "-".to_string()
                    };
                    div()
                        .text_color(styles.muted)
                        .child(bullet)
                        .into_any_element()
                }
            };
            let text_color = if *checked == Some(true) {
                styles.muted
            } else {
                styles.text
            };
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(BLOCK_GAP))
                .pl(px(12.0 * (*indent as f32)))
                .text_color(text_color)
                .child(marker)
                .child(div().flex_1().min_w_0().child(styled_text(text, styles)))
                .into_any_element()
        }
        MarkdownBlock::Table { header, rows } => {
            let columns = header
                .len()
                .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                .max(1);
            let cell = |text: Option<&MarkdownText>, head: bool| {
                let base = div()
                    .flex_1()
                    .min_w_0()
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_color(styles.text);
                let base = if head {
                    base.font_weight(FontWeight::SEMIBOLD)
                } else {
                    base
                };
                match text {
                    Some(t) => base.child(styled_text(t, styles)),
                    None => base,
                }
            };
            let row = |cells: &[MarkdownText], head: bool| {
                let mut r = div()
                    .flex()
                    .flex_row()
                    .w_full()
                    .border_b_1()
                    .border_color(styles.border);
                for i in 0..columns {
                    r = r.child(cell(cells.get(i), head));
                }
                r
            };
            let mut table = div()
                .id(("notes-markdown-table", index))
                .flex()
                .flex_col()
                .w_full()
                .rounded(px(6.0))
                .border_1()
                .border_color(styles.border)
                .child(row(header, true).bg(styles.code_bg));
            for r in rows {
                table = table.child(row(r, false));
            }
            table.into_any_element()
        }
        MarkdownBlock::CodeBlock { language, text } => {
            let styled_code = styled_code_block(text, language.as_deref(), styles.is_dark);
            div()
                .rounded(px(6.0))
                .bg(styles.code_block_bg)
                .border_1()
                .border_color(styles.border)
                .p(px(10.0))
                .font_family(styles.mono_font.clone())
                .text_color(styles.text)
                .child(styled_code)
                .into_any_element()
        }
    }
}

fn styled_code_block(code: &str, language: Option<&str>, is_dark: bool) -> StyledText {
    let trimmed = code.trim_end_matches('\n');
    if trimmed.is_empty() {
        return StyledText::new(String::new());
    }

    let lines = highlight_code_lines(trimmed, language, is_dark);
    if lines.is_empty() {
        return StyledText::new(trimmed.to_string());
    }

    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    for (line_index, line) in lines.iter().enumerate() {
        for span in &line.spans {
            let start = text.len();
            text.push_str(&span.text);
            let end = text.len();
            if start < end {
                highlights.push((
                    start..end,
                    HighlightStyle {
                        color: Some(hex_to_hsla(span.color)),
                        ..Default::default()
                    },
                ));
            }
        }

        if line_index + 1 < lines.len() {
            text.push('\n');
        }
    }

    if highlights.is_empty() {
        StyledText::new(text)
    } else {
        StyledText::new(text).with_highlights(highlights)
    }
}

fn styled_text(text: &MarkdownText, styles: &RenderStyles) -> StyledText {
    if text.spans.is_empty() {
        return StyledText::new(text.text.clone());
    }

    let highlights = text
        .spans
        .iter()
        .map(|span| (span.range.clone(), highlight_for_span(&span.style, styles)));
    StyledText::new(text.text.clone()).with_highlights(highlights)
}

fn highlight_for_span(style: &SpanStyle, styles: &RenderStyles) -> HighlightStyle {
    let mut highlight = HighlightStyle::default();
    if style.bold {
        highlight.font_weight = Some(FontWeight::BOLD);
    }
    if style.italic {
        highlight.font_style = Some(FontStyle::Italic);
    }
    if style.code {
        highlight.background_color = Some(styles.code_bg);
        highlight.font_weight = Some(FontWeight::MEDIUM);
    }
    if style.link.is_some() {
        highlight.color = Some(styles.link);
        highlight.underline = Some(UnderlineStyle {
            thickness: px(1.0),
            ..Default::default()
        });
    }
    highlight
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_heading_block() {
        let blocks = parse_markdown("# Hello");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            MarkdownBlock::Heading { level, text } => {
                assert_eq!(*level, 1);
                assert_eq!(text.text, "Hello");
            }
            other => panic!("Expected heading block, got {other:?}"),
        }
    }

    #[test]
    fn parses_inline_styles() {
        let blocks = parse_markdown("Hello **bold** _italic_ `code` [link](https://example.com)");
        assert_eq!(blocks.len(), 1);
        let paragraph = match &blocks[0] {
            MarkdownBlock::Paragraph(text) => text,
            other => panic!("Expected paragraph, got {other:?}"),
        };

        assert_eq!(paragraph.text, "Hello bold italic code link");

        let mut found_bold = false;
        let mut found_italic = false;
        let mut found_code = false;
        let mut found_link = false;

        for span in &paragraph.spans {
            let slice = &paragraph.text[span.range.clone()];
            if span.style.bold {
                found_bold = slice == "bold";
            }
            if span.style.italic {
                found_italic = slice == "italic";
            }
            if span.style.code {
                found_code = slice == "code";
            }
            if span.style.link.is_some() {
                found_link = slice == "link";
            }
        }

        assert!(found_bold, "bold span missing");
        assert!(found_italic, "italic span missing");
        assert!(found_code, "code span missing");
        assert!(found_link, "link span missing");
    }

    #[test]
    fn parses_lists_and_code_blocks() {
        let markdown = "- one\n- two\n\n1. first\n2. second\n\n```\nlet x = 1;\n```";
        let blocks = parse_markdown(markdown);
        assert_eq!(blocks.len(), 5);

        match &blocks[0] {
            MarkdownBlock::ListItem { ordered, text, .. } => {
                assert!(!ordered);
                assert_eq!(text.text, "one");
            }
            other => panic!("Expected list item, got {other:?}"),
        }

        match &blocks[1] {
            MarkdownBlock::ListItem { ordered, text, .. } => {
                assert!(!ordered);
                assert_eq!(text.text, "two");
            }
            other => panic!("Expected list item, got {other:?}"),
        }

        match &blocks[2] {
            MarkdownBlock::ListItem {
                ordered,
                number,
                text,
                ..
            } => {
                assert!(*ordered);
                assert_eq!(*number, 1);
                assert_eq!(text.text, "first");
            }
            other => panic!("Expected ordered list item, got {other:?}"),
        }

        match &blocks[3] {
            MarkdownBlock::ListItem {
                ordered,
                number,
                text,
                ..
            } => {
                assert!(*ordered);
                assert_eq!(*number, 2);
                assert_eq!(text.text, "second");
            }
            other => panic!("Expected ordered list item, got {other:?}"),
        }

        match &blocks[4] {
            MarkdownBlock::CodeBlock { text, .. } => {
                assert_eq!(text.trim(), "let x = 1;");
            }
            other => panic!("Expected code block, got {other:?}"),
        }
    }

    #[test]
    fn a_pipe_table_becomes_a_header_row_and_body_rows() {
        let blocks = parse_markdown("| Desk | Host |\n| --- | --- |\n| Tickets | Robin |\n");
        match &blocks[..] {
            [MarkdownBlock::Table { header, rows }] => {
                let h: Vec<_> = header.iter().map(|c| c.text.as_str()).collect();
                assert_eq!(h, ["Desk", "Host"]);
                let r: Vec<Vec<_>> = rows
                    .iter()
                    .map(|r| r.iter().map(|c| c.text.as_str()).collect())
                    .collect();
                assert_eq!(r, vec![vec!["Tickets", "Robin"]]);
            }
            other => panic!("Expected one table, got {other:?}"),
        }
    }
}
