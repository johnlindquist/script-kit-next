use gpui::{div, prelude::*, px, AnyElement, App, Entity, IntoElement, ParentElement, Styled};
use gpui_component::{
    input::{Editor as Input, EditorState as InputState},
    scroll::ScrollableElement,
    theme::{ActiveTheme, Theme},
};

use crate::notes::markdown;

use super::NotesEditor;

impl NotesEditor {
    /// Render a host-owned accessory on the same horizontal plane as editor
    /// text. The host owns the accessory's contents and vertical budget; the
    /// shared editor remains the sole owner of its horizontal inset.
    pub fn render_content_accessory(&self, accessory: AnyElement) -> AnyElement {
        let layout = self.layout;

        div()
            .w_full()
            .flex_none()
            .px(px(layout.padding_x))
            .pb(px(layout.padding_y))
            .child(accessory)
            .into_any_element()
    }

    /// Render the markdown preview surface.
    pub fn render_preview(
        &self,
        content: &str,
        on_toggle_task: Option<markdown::TaskToggleHandler>,
        theme: &Theme,
    ) -> AnyElement {
        let layout = self.layout;

        div()
            .id("notes-markdown-preview")
            .debug_selector(|| "notes-markdown-preview".to_string())
            .flex_1()
            .min_h(px(0.))
            .track_scroll(&self.preview_scroll_handle)
            .overflow_y_scroll()
            .vertical_scrollbar(&self.preview_scroll_handle)
            .px(px(layout.padding_x))
            .py(px(layout.padding_y))
            .child(match on_toggle_task {
                Some(handler) => {
                    markdown::render_markdown_preview_interactive(content, theme, handler)
                        .into_any_element()
                }
                None => markdown::render_markdown_preview(content, theme).into_any_element(),
            })
            .into_any_element()
    }

    /// Render the editable markdown input surface.
    pub fn render_input(&self, cx: &App) -> AnyElement {
        let layout = self.layout;

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .h_full()
            .px(px(layout.padding_x))
            .py(px(layout.padding_y))
            .child(Self::render_input_state(&self.input_state, cx))
            .into_any_element()
    }

    pub fn render_input_state(input_state: &Entity<InputState>, cx: &App) -> AnyElement {
        let editor = Input::new(input_state)
            .h_full()
            .appearance(false)
            // Pin the inner text inset the contract publishes (gpui-kit would
            // derive 10×8 from Size::Medium; the fork's Medium was 12×8).
            .editor_paddings(gpui::Edges {
                top: px(super::contract::NOTES_EDITOR_INPUT_PADDING_Y_PX),
                right: px(super::contract::NOTES_EDITOR_INPUT_PADDING_X_PX),
                bottom: px(super::contract::NOTES_EDITOR_INPUT_PADDING_Y_PX),
                left: px(super::contract::NOTES_EDITOR_INPUT_PADDING_X_PX),
            })
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(cx.theme().mono_font_size)
            // Keep the fork's 20pt line box (gpui-kit Editor defaults to 1.5×).
            .line_height(gpui::rems(
                crate::theme::gpui_kit_bridge::KIT_MULTILINE_EDITOR_LINE_HEIGHT_REMS,
            ));

        let on_return = input_state.clone();
        let on_transpose = input_state.clone();
        div()
            .capture_action(move |enter: &gpui_component::input::Enter, window, cx| {
                if !enter.shift
                    && !enter.secondary
                    && on_return.update(cx, |state, cx| {
                        state.edit_at_single_caret(super::caret_edits::checklist_return, window, cx)
                    })
                {
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            })
            .capture_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                let m = event.keystroke.modifiers;
                if m.control
                    && !m.platform
                    && !m.alt
                    && !m.shift
                    && !m.function
                    && event.keystroke.key.eq_ignore_ascii_case("t")
                    && on_transpose.update(cx, |state, cx| {
                        state.edit_at_single_caret(super::caret_edits::transpose, window, cx)
                    })
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .debug_selector(|| "notes-editor-input-viewport".to_string())
            .h_full()
            .child(editor)
            .into_any_element()
    }
}
