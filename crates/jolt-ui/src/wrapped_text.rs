//! Styled text wrapped to a width, laid out as Swing's HTML views lay out the simple HTML of
//! IntelliJ's panels (`HtmlPanel`: a body of runs in a font, bold and colored spans, links and line
//! breaks): words go on a line while they fit, the line breaking after the whitespace before the
//! first that does not (`BreakIterator`'s line breaks); a word longer than a whole line breaks
//! between characters when the panel allows it (`ExtendableHTMLViewFactory.Extensions.WORD_WRAP`).
//! Text is measured with the integer metrics Swing's text views use, and each line is as tall as
//! its tallest font, with no spacing between lines.

use gpui::{App, Font, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled, Window, div, px};

use crate::text_metrics::{FontMetrics, java_string_width};

/// A span of text in one font and color.
#[derive(Clone)]
pub struct Run {
    pub text: SharedString,
    pub font: Font,
    pub color: Hsla,
}

impl Run {
    pub fn new(text: impl Into<SharedString>, font: Font, color: Hsla) -> Self {
        Self { text: text.into(), font, color }
    }
}

/// A piece of a run on a line, `x` from the line's start.
#[derive(Clone)]
pub struct Piece {
    pub text: SharedString,
    pub font: Font,
    pub color: Hsla,
    pub x: f32,
}

#[derive(Clone)]
pub struct Line {
    pub pieces: Vec<Piece>,
    /// The line's top, its baseline below it, and its height.
    pub top: f32,
    pub ascent: f32,
    pub height: f32,
}

/// A piece of one run within a unit.
struct UnitPart {
    run: usize,
    text: String,
    width: f32,
}

/// What wrapping keeps together: the text from one break opportunity to the next, a word and
/// the whitespace after it, perhaps across runs. The whitespace must fit on the line too.
struct Unit {
    parts: Vec<UnitPart>,
    width: f32,
    /// A line break (`<br>`, a newline) follows it.
    breaks: bool,
}

/// Lays `runs` out in `width`, at `size`, breaking words longer than a line when `break_words`.
pub fn layout(runs: &[Run], width: f32, size: Pixels, break_words: bool, window: &Window, cx: &App) -> Vec<Line> {
    let measure = |text: &str, font: &Font| f32::from(java_string_width(text, font, size, window));
    // Break opportunities come after whitespace, before the next word (`BreakIterator`'s line
    // instance); a newline breaks the line.
    let mut units: Vec<Unit> = Vec::new();
    let mut unit = Unit { parts: Vec::new(), width: 0., breaks: false };
    let mut after_space = false;
    for (index, run) in runs.iter().enumerate() {
        let mut part = String::new();
        let flush_part = |part: &mut String, unit: &mut Unit| {
            if !part.is_empty() {
                let width = measure(part, &run.font);
                unit.width += width;
                unit.parts.push(UnitPart { run: index, text: std::mem::take(part), width });
            }
        };
        for ch in run.text.chars() {
            if ch == '\n' {
                flush_part(&mut part, &mut unit);
                unit.breaks = true;
                units.push(std::mem::replace(&mut unit, Unit { parts: Vec::new(), width: 0., breaks: false }));
                after_space = false;
                continue;
            }
            let space = ch.is_whitespace();
            if after_space && !space {
                flush_part(&mut part, &mut unit);
                units.push(std::mem::replace(&mut unit, Unit { parts: Vec::new(), width: 0., breaks: false }));
            }
            part.push(ch);
            after_space = space;
        }
        flush_part(&mut part, &mut unit);
    }
    if !unit.parts.is_empty() {
        units.push(unit);
    }

    let mut lines: Vec<Line> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut x = 0.;
    let finish = |pieces: &mut Vec<Piece>, x: &mut f32, lines: &mut Vec<Line>| {
        let top = lines.last().map_or(0., |line| line.top + line.height);
        let fonts: Vec<&Font> =
            if pieces.is_empty() { runs.first().map(|run| &run.font).into_iter().collect() } else { pieces.iter().map(|piece| &piece.font).collect() };
        let (mut ascent, mut descent) = (0i32, 0i32);
        for font in fonts {
            let metrics = FontMetrics::new(&font.family, size, font.weight, cx);
            ascent = ascent.max(metrics.ascent);
            descent = descent.max(metrics.height - metrics.ascent);
        }
        lines.push(Line { pieces: std::mem::take(pieces), top, ascent: ascent as f32, height: (ascent + descent) as f32 });
        *x = 0.;
    };
    let place = |part: &UnitPart, text: String, width: f32, x: &mut f32, pieces: &mut Vec<Piece>| {
        let run = &runs[part.run];
        pieces.push(Piece { text: text.into(), font: run.font.clone(), color: run.color, x: *x });
        *x += width;
    };
    for unit in units {
        if x > 0. && x + unit.width > width {
            finish(&mut pieces, &mut x, &mut lines);
        }
        if x == 0. && unit.width > width && break_words {
            // A unit longer than the line: as many characters as fit on each line.
            for part in &unit.parts {
                let font = &runs[part.run].font;
                let mut text = String::new();
                for ch in part.text.chars() {
                    let candidate = format!("{text}{ch}");
                    if x + measure(&candidate, font) > width && (x > 0. || !text.is_empty()) {
                        let text_width = measure(&text, font);
                        place(part, std::mem::take(&mut text), text_width, &mut x, &mut pieces);
                        finish(&mut pieces, &mut x, &mut lines);
                    }
                    text.push(ch);
                }
                let text_width = measure(&text, font);
                place(part, text, text_width, &mut x, &mut pieces);
            }
        } else {
            for part in &unit.parts {
                place(part, part.text.clone(), part.width, &mut x, &mut pieces);
            }
        }
        if unit.breaks {
            finish(&mut pieces, &mut x, &mut lines);
        }
    }
    if !pieces.is_empty() {
        finish(&mut pieces, &mut x, &mut lines);
    }
    lines
}

/// The lines' height together.
pub fn height(lines: &[Line]) -> f32 {
    lines.last().map_or(0., |line| line.top + line.height)
}

/// The text laid out in `width`, as tall as its lines.
#[derive(IntoElement)]
pub struct WrappedText {
    runs: Vec<Run>,
    width: f32,
    size: Pixels,
    break_words: bool,
}

impl WrappedText {
    pub fn new(runs: Vec<Run>, width: f32, size: Pixels) -> Self {
        Self { runs, width, size, break_words: false }
    }

    /// Breaks words longer than a line between characters (`WORD_WRAP`).
    pub fn break_words(mut self) -> Self {
        self.break_words = true;
        self
    }
}

impl RenderOnce for WrappedText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let lines = layout(&self.runs, self.width, self.size, self.break_words, window, cx);
        let size = self.size;
        let mut text = div().relative().w(px(self.width)).h(px(height(&lines))).text_size(size);
        for line in lines {
            for piece in line.pieces {
                let metrics = FontMetrics::new(&piece.font.family, size, piece.font.weight, cx);
                let baseline = (line.top + line.ascent) as i32;
                text = text.child(
                    div()
                        .absolute()
                        .left(px(piece.x))
                        .top(metrics.top_for_baseline(baseline))
                        .line_height(metrics.line_height())
                        .whitespace_nowrap()
                        .font(piece.font)
                        .text_color(piece.color)
                        .child(piece.text),
                );
            }
        }
        text
    }
}
