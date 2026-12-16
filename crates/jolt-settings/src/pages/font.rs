// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/application/options/editor/fonts/AppFontPanel.java
// - platform/platform-impl/src/com/intellij/application/options/editor/fonts/AppFontOptionsPanel.kt
// - platform/platform-impl/src/com/intellij/application/options/editor/fonts/AppEditorFontOptionsPanel.kt
// - platform/platform-impl/src/com/intellij/application/options/colors/FontPreviewService.kt
// - platform/platform-impl/src/com/intellij/application/options/colors/FontEditorPreview.java

//! Editor | Font (`AppEditorFontConfigurable`): the editor font's family, size, line height,
//! letter spacing and ligatures at the left, a preview in the chosen font at the right.

use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Window, div, px,
};
use jolt_ui::checkbox::CheckBox;
use jolt_ui::combo_box::{ComboBox, ComboBoxEvent};
use jolt_ui::form::{BorderedField, context_help, field_width, text_at};
use jolt_ui::text_field::{TextField, TextFieldEvent};
use jolt_ui::{ActiveTheme, FontMetrics, Theme};

use crate::form::{Cell, Row, SMALL_GAP, SMALL_ROW_GAP, layout};

/// `EditorFontsConstants`: the size and line spacing ranges.
const SIZE_RANGE: (f32, f32) = (4., 40.);
const LINE_SPACING_RANGE: (f32, f32) = (0.6, 3.0);
const DEFAULT_LINE_SPACING: f32 = 1.2;
/// `AppFontPanel`: the splitter's proportion and divider.
const PROPORTION: f32 = 0.3;
const DIVIDER: f32 = 7.;
/// The options' vertical scroll bar, always shown, and their insets: 5 at the left of the
/// panel, 5 around the form.
const SCROLL_BAR: f32 = 14.;
/// `FontFamilyCombo`'s width (its 230 pixel renderer and the combo box around it).
const FAMILY_WIDTH: f32 = 302.;
const FAMILY_MIN_WIDTH: f32 = 288.;
/// The preview's hint row (`FontEditorPreview`): `empty(10, 15, 10, 0)` around 11 pixel text.
const HINT_HEIGHT: f32 = 34.;

/// `FontPreviewService.fontPreviewText`, its product name Jolt's: each line's parts, bold or not.
const PREVIEW: &[&[(&str, bool)]] = &[
    &[("Jolt is an ", false), ("Integrated", true)],
    &[("Development Environment (IDE)", true), (" designed", false)],
    &[("to maximize productivity. It provides", false)],
    &[("clever code completion, static code", true)],
    &[("analysis, and refactorings,", true), (" and lets", false)],
    &[("you focus on the bright side of", false)],
    &[("software development making", false)],
    &[("it an enjoyable experience.", false)],
    &[],
    &[("Default:", false)],
    &[("abcdefghijklmnopqrstuvwxyz", false)],
    &[("ABCDEFGHIJKLMNOPQRSTUVWXYZ", false)],
    &[("0123456789 (){}[]", false)],
    &[("+ - * / = .,;:!? #&$%@|^", false)],
    &[],
    &[("Bold:", true)],
    &[("abcdefghijklmnopqrstuvwxyz", true)],
    &[("ABCDEFGHIJKLMNOPQRSTUVWXYZ", true)],
    &[("0123456789 (){}[]", true)],
    &[("+ - * / = .,;:!? #&$%@|^", true)],
    &[],
    &[("<!-- -- != := === >= >- >=> |-> -> <$>", false)],
    &[("</> #[ |||> |= ~@", false)],
];

/// The applied values, from the theme.
#[derive(Clone, PartialEq)]
struct FontOptions {
    family: SharedString,
    size: f32,
    line_spacing: f32,
    ligatures: bool,
}

impl FontOptions {
    fn current(theme: &Theme) -> Self {
        Self {
            family: theme.editor_font_family.clone(),
            size: f32::from(theme.editor_font_size),
            line_spacing: theme
                .editor_line_spacing
                .or_else(|| theme.editor_scheme().line_spacing())
                .unwrap_or(DEFAULT_LINE_SPACING),
            ligatures: theme.editor_ligatures,
        }
    }
}

pub struct FontPage {
    families: Vec<SharedString>,
    family: Entity<ComboBox>,
    size: Entity<TextField>,
    line_spacing: Entity<TextField>,
    letter_spacing: Entity<TextField>,
    ligatures: bool,
    _subscriptions: Vec<Subscription>,
}

impl FontPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let options = FontOptions::current(cx.theme());
        let families = monospaced_families(&options.family, cx);
        let selected = families.iter().position(|family| *family == options.family).unwrap_or(0);
        let family = cx.new(|cx| {
            let mut combo = ComboBox::new(families.clone(), selected, cx);
            combo.set_width(FAMILY_WIDTH);
            combo
        });
        let field = |text: String, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = TextField::new(cx);
                field.set_text(&text, cx);
                field
            })
        };
        let size = field(format!("{:.1}", options.size), cx);
        let line_spacing = field(format!("{}", options.line_spacing), cx);
        let letter_spacing = field("0.00".into(), cx);
        let subscriptions = vec![
            cx.subscribe(&family, |_, _, _: &ComboBoxEvent, cx| cx.notify()),
            cx.subscribe(&size, |_, _, _: &TextFieldEvent, cx| cx.notify()),
            cx.subscribe(&line_spacing, |_, _, _: &TextFieldEvent, cx| cx.notify()),
        ];
        Self { families, family, size, line_spacing, letter_spacing, ligatures: options.ligatures, _subscriptions: subscriptions }
    }

    /// The values on the page; a value that does not parse, or is out of range, keeps the
    /// applied one (`AbstractFontOptionsPanel` restores the field).
    fn options(&self, cx: &App) -> FontOptions {
        let current = FontOptions::current(cx.theme());
        let parse = |field: &Entity<TextField>, (min, max): (f32, f32), fallback: f32| {
            field.read(cx).text().trim().parse::<f32>().ok().filter(|value| (min..=max).contains(value)).unwrap_or(fallback)
        };
        FontOptions {
            family: self.families.get(self.family.read(cx).selected()).cloned().unwrap_or(current.family),
            size: parse(&self.size, SIZE_RANGE, current.size),
            line_spacing: parse(&self.line_spacing, LINE_SPACING_RANGE, current.line_spacing),
            ligatures: self.ligatures,
        }
    }

    pub fn is_modified(&self, cx: &App) -> bool {
        self.options(cx) != FontOptions::current(cx.theme())
    }

    pub fn apply(&mut self, cx: &mut Context<Self>) {
        let options = self.options(cx);
        cx.update_global::<Theme, _>(|theme, _| {
            theme.editor_font_family = options.family.clone();
            theme.editor_font_size = px(options.size);
            theme.editor_line_spacing = Some(options.line_spacing);
            theme.editor_ligatures = options.ligatures;
        });
        cx.refresh_windows();
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        let options = FontOptions::current(cx.theme());
        let selected = self.families.iter().position(|family| *family == options.family).unwrap_or(0);
        self.family.update(cx, |combo, cx| combo.set_selected(selected, cx));
        self.size.update(cx, |field, cx| field.set_text(&format!("{:.1}", options.size), cx));
        self.line_spacing.update(cx, |field, cx| field.set_text(&format!("{}", options.line_spacing), cx));
        self.ligatures = options.ligatures;
        cx.notify();
    }

    /// The options form (`AppFontOptionsPanel`).
    fn form(&self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, f32, f32) {
        let size_width = field_width(4, window, cx);
        let letter_width = field_width(6, window, cx);
        let ligatures_label = "Enable ligatures";
        let checkbox_width = CheckBox::width(ligatures_label, window, cx);
        let page = cx.weak_entity();
        let ligatures = CheckBox::new("ligatures", ligatures_label, self.ligatures).on_toggle(move |checked, _, cx| {
            page.update(cx, |page, cx| {
                page.ligatures = checked;
                cx.notify();
            })
            .ok();
        });
        let rows = vec![
            Row::labeled("Font:", vec![Cell::field(self.family.clone(), FAMILY_WIDTH)]),
            Row::labeled(
                "Size:",
                vec![
                    Cell::field(BorderedField::new(self.size.clone(), size_width), size_width),
                    Cell::label("Line height:", window, cx),
                    Cell::field(BorderedField::new(self.line_spacing.clone(), size_width), size_width),
                ],
            ),
            Row::labeled(
                "Letter spacing:",
                vec![
                    Cell::field(BorderedField::new(self.letter_spacing.clone(), letter_width), letter_width).gap(SMALL_GAP),
                    Cell::icon(context_help()),
                ],
            )
            .bottom_gap(SMALL_ROW_GAP),
            Row::new(vec![Cell::checkbox(ligatures, checkbox_width).gap(SMALL_GAP), Cell::icon(context_help())])
                .bottom_gap(SMALL_ROW_GAP),
        ];
        layout(rows, None, window, cx)
    }
}

/// The installed monospaced families, the current one first if it is not among them
/// (`FontFamilyCombo` lists them under "Monospaced").
fn monospaced_families(current: &SharedString, cx: &App) -> Vec<SharedString> {
    let text_system = cx.text_system();
    let mut names: Vec<String> = text_system.all_font_names();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    let mut families: Vec<SharedString> = names
        .into_iter()
        .filter(|name| !name.starts_with('.'))
        .filter(|name| {
            let id = text_system.resolve_font(&gpui::font(name.clone()));
            let advance = |ch| text_system.advance(id, px(13.), ch).map(|size| f32::from(size.width)).ok();
            matches!((advance('i'), advance('W')), (Some(i), Some(w)) if i > 0. && (i - w).abs() < 0.01)
        })
        .map(SharedString::from)
        .collect();
    if !families.contains(current) {
        families.insert(0, current.clone());
    }
    families
}

impl Render for FontPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let options = self.options(cx);
        let (form, form_width, form_height) = self.form(window, cx);
        let theme = cx.theme();
        let border = theme.color_or("Borders.color", 0x26282C);
        let page_width = f32::from(window.viewport_size().width);
        let _ = page_width;
        // The splitter honors the options' minimum: their form with the family combo at its
        // minimum width, the insets and the scroll bar.
        let options_width = 5. + 5. + form_width - (FAMILY_WIDTH - FAMILY_MIN_WIDTH) + 5. + SCROLL_BAR;
        let comment_color = theme.color_or("Label.infoForeground", 0x73767C);
        let link = theme.color_or("Link.activeForeground", 0x71A1FE);
        let small = theme.ui_font_size - px(1.);
        let small_metrics = FontMetrics::new(&theme.ui_font_family, small, FontWeight::NORMAL, cx);
        // The panel under the form follows the last row's small gap; its comment has 6 above.
        let comment_top = 6. + form_height + SMALL_ROW_GAP + 6.;
        // Then, 20 pixels down, the collapsed "Typography Settings" group
        // (`CollapsibleTitledSeparatorImpl`): a chevron, the title and a line to the right edge.
        let group_top = comment_top - 6. + 56. + 20. - 1.;
        let separator_color = theme.color_or("Group.separatorColor", 0x33353B);
        let label_color = theme.color_or("Label.foreground", 0xD1D3D9);
        let ui_metrics = FontMetrics::new(&theme.ui_font_family, theme.ui_font_size, FontWeight::NORMAL, cx);
        let title = "Typography Settings";
        let title_width = f32::from(jolt_ui::text_metrics::java_string_width(
            title,
            &jolt_ui::fonts::ui_font(&theme.ui_font_family),
            theme.ui_font_size,
            window,
        ));

        div()
            .relative()
            .size_full()
            // `AppFontPanel`: a line above the splitter.
            .child(div().absolute().left_0().right_0().top_0().h(px(1.)).bg(border))
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(6.))
                    .w(px(form_width))
                    .h(px(form_height))
                    .child(form),
            )
            // The comment under the form (`AppEditorFontOptionsPanel`).
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(comment_top))
                    .w(px(400.))
                    .h(px(small_metrics.height as f32))
                    .flex()
                    .child(text_at("See line height and ligatures also in ", 0., small_metrics.ascent, small, comment_color, cx).relative())
                    .child(text_at("Reader mode", 0., small_metrics.ascent, small, link, cx).relative()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(7.))
                    .top(px(group_top))
                    .w(px(options_width - 7. - 5. - SCROLL_BAR - 5.))
                    .h(px(29.))
                    .child(div().absolute().left(px(3.)).top(px(7.)).child(jolt_ui::icon("expui/general/chevronRight.svg")))
                    .child(text_at(title, 23., 7 + ui_metrics.ascent, theme.ui_font_size, label_color, cx))
                    .child(
                        div()
                            .absolute()
                            .left(px(3. + 16. + 4. + title_width + 6. + 3.))
                            .right_0()
                            .top(px(16.))
                            .h(px(1.))
                            .bg(separator_color),
                    ),
            )
            .child(self.preview(&options, options_width.max(PROPORTION * 600.), cx))
    }
}

impl FontPage {
    /// The preview (`FontEditorPreview`): the sample text in the page's font, without a gutter,
    /// between one pixel lines, above its hint.
    fn preview(&self, options: &FontOptions, left: f32, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.color_or("Borders.color", 0x26282C);
        let background = jolt_ui::current_theme::editor::background(theme);
        let text = jolt_ui::current_theme::editor::foreground(theme);
        let size = px(options.size);
        // The editor's line metrics (`EditorView.measureMetrics`), as the preview is an editor.
        let editor_metrics = jolt_editor::metrics::EditorMetrics::new(&options.family, size, options.line_spacing, cx);
        let metrics = editor_metrics.font;
        let line_height = editor_metrics.line_height as f32;
        let baseline = editor_metrics.ascent;
        let font = jolt_ui::editor_font(&options.family, options.ligatures);
        let lines = PREVIEW.iter().enumerate().map(|(index, parts)| {
            div()
                .absolute()
                .left(px(11.))
                .top(px(index as f32 * line_height) + metrics.top_for_baseline(baseline))
                .h(metrics.line_height())
                .line_height(metrics.line_height())
                .flex()
                .font(font.clone())
                .text_size(size)
                .text_color(text)
                .whitespace_nowrap()
                .children(parts.iter().map(|(part, bold)| {
                    div().font_weight(if *bold { FontWeight::BOLD } else { FontWeight::NORMAL }).child(*part)
                }))
        });
        let hint_color = theme.color_or("Label.infoForeground", 0x73767C);
        let hint_size = theme.ui_font_size - px(2.);
        let hint_metrics = FontMetrics::new(&theme.ui_font_family, hint_size, FontWeight::NORMAL, cx);
        div()
            .absolute()
            .left(px(left + DIVIDER))
            .right_0()
            .top(px(1.))
            .bottom_0()
            .border_l_1()
            .border_r_1()
            .border_color(border)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom(px(HINT_HEIGHT))
                    .overflow_hidden()
                    .bg(background)
                    .children(lines),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(HINT_HEIGHT))
                    .child(text_at("Enter any text to preview", 15., hint_metrics.string_y(HINT_HEIGHT as i32), hint_size, hint_color, cx)),
            )
    }
}
