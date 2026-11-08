//! Scrollable document-only preview. Paper uses US Letter dimensions in points; the
//! surrounding window, controls and export preview continue to use the active theme.
use crate::{
    designs::{get_tokens, DesignVariant},
    theme::{ColorScheme, Theme},
};
use gpui::{div, prelude::*, px, rgb, AnyElement};
use gpui_component::scroll::ScrollableElement;

#[allow(dead_code, reason = "rendered by the standalone app’s notebook view")]
pub(crate) fn document_sheet(
    title: &str,
    body: &str,
    paper: bool,
    theme: &Theme,
    design: DesignVariant,
) -> AnyElement {
    document_sheet_scoped("notebook-sheet-page", title, body, paper, theme, design)
}

pub(crate) fn document_sheet_scoped(
    id: &'static str,
    title: &str,
    body: &str,
    paper: bool,
    theme: &Theme,
    design: DesignVariant,
) -> AnyElement {
    const LETTER_WIDTH: f32 = 612.;
    const LETTER_HEIGHT: f32 = 792.;
    const PAGE_MARGIN: f32 = 48.;
    let tokens = get_tokens(design);
    let spacing = tokens.spacing();
    let type_ = tokens.typography();
    let light = ColorScheme::light_default();
    let ink = if paper {
        light.text.primary
    } else {
        theme.colors.text.primary
    };
    let content = div()
        .id(id)
        .debug_selector(move || id.into())
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(spacing.padding_lg))
        .text_color(rgb(ink))
        .when(paper, |p| {
            p.max_w(px(LETTER_WIDTH))
                .min_h(px(LETTER_HEIGHT))
                .bg(rgb(light.background.main))
                .p(px(PAGE_MARGIN))
        })
        .when(!paper, |p| p.p(px(spacing.padding_lg)))
        .child(
            div()
                .text_size(px(type_.font_size_lg))
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(type_.font_size_md))
                .child(body.to_owned()),
        );
    div()
        .id(gpui::SharedString::from(format!("{id}-scroll")))
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .items_center()
        .p(px(spacing.padding_md))
        .child(content)
        .into_any_element()
}
