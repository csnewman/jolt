// Copyright 2000-2023 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/uiThemeParser.kt.

use crate::Color;

/// Insets in unscaled pixels, in `java.awt.Insets` order: top, left, bottom, right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub top: i32,
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
}

impl Insets {
    pub const fn new(top: i32, left: i32, bottom: i32, right: i32) -> Self {
        Self { top, left, bottom, right }
    }

    pub const fn all(value: i32) -> Self {
        Self::new(value, value, value, value)
    }

    /// `JBUI.insets(vertical, horizontal)`.
    pub const fn symmetric(vertical: i32, horizontal: i32) -> Self {
        Self::new(vertical, horizontal, vertical, horizontal)
    }
}

/// A size in unscaled pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Border {
    /// An empty border that only takes space.
    Empty(Insets),
    /// A line border of the given widths.
    Line { color: Color, widths: Insets },
    /// A Swing border class name. Kept as text; Jolt has no Swing borders.
    Class(String),
}

/// A parsed UI default, the equivalent of the objects IntelliJ stores in `UIDefaults`.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Color(Color),
    Int(i32),
    Float(f64),
    Bool(bool),
    Insets(Insets),
    Size(Size),
    Border(Border),
    /// An icon: a resource path ending in `.svg` or `.png`, or an `AllIcons.` field reference.
    Icon(String),
    /// Any other text, including references to named colors that are not resolved yet.
    String(String),
}

impl Value {
    pub fn as_color(&self) -> Option<Color> {
        match self {
            Value::Color(color) => Some(*color),
            _ => None,
        }
    }
}

/// Parses a string value read from the `ui` section of a theme, guided by its key.
/// Port of `parseStringValue`. Returns `None` where IntelliJ stores `null`.
pub fn parse_string_value(value: &str, key: &str) -> Option<Value> {
    let base_key = key.strip_suffix(".compact").unwrap_or(key);
    if base_key.ends_with("Insets") || base_key.ends_with(".insets") || base_key.ends_with("padding") {
        let insets = parse_insets(value);
        if insets.is_none() {
            log::warn!("cannot parse {value} for {key}");
        }
        insets.map(Value::Insets)
    } else if base_key.ends_with("Size") || base_key.ends_with(".size") {
        let size = parse_size(value);
        if size.is_none() {
            log::warn!("cannot parse {value} for {key}");
        }
        size.map(Value::Size)
    } else if base_key.ends_with("Border") || base_key.ends_with("border") {
        parse_border(value, false)
    } else if is_color_like(value) {
        match Color::from_hex(value) {
            Some(color) => Some(Value::Color(color)),
            None => {
                log::warn!("{key}={value} has # prefix but cannot be parsed as color");
                Some(Value::String(value.to_owned()))
            }
        }
    } else {
        // `grayFilter` values are kept as text until icons support gray filters.
        Some(Value::String(value.to_owned()))
    }
}

/// Parses a value when a theme is applied, after named colors were substituted.
/// Port of `parseUiThemeValue`.
pub fn parse_ui_theme_value(key: &str, value: Value) -> Option<Value> {
    let Value::String(text) = value else {
        return Some(value);
    };
    let base_key = key.strip_suffix(".compact").unwrap_or(key);
    if text.ends_with(".png") || text.ends_with(".svg") {
        Some(Value::Icon(text))
    } else if base_key.ends_with("Border") || base_key.ends_with("border") {
        parse_border(&text, true)
    } else if base_key.ends_with("Width") || base_key.ends_with("Height") {
        let number = parse_int_or_float(&text);
        if number.is_none() {
            log::warn!("can't parse: {key} = {text}");
        }
        number
    } else if text.starts_with("AllIcons.") {
        Some(Value::Icon(text))
    } else if base_key.ends_with("UI") {
        Some(Value::String(text))
    } else {
        match parse_string_value(&text, key) {
            Some(Value::String(_)) => {}
            other => return other,
        }
        if let Some(number) = parse_int_or_float(&text) {
            log::warn!("{key} has numeric value but specified as string");
            return Some(number);
        }
        if text.len() <= 8 {
            if let Some(color) = Color::from_hex(&text) {
                log::warn!("{key} has color value but doesn't have # prefix");
                return Some(Value::Color(color));
            }
        }
        Some(Value::String(text))
    }
}

pub(crate) fn is_color_like(text: &str) -> bool {
    text.len() <= 9 && text.starts_with('#')
}

fn parse_multi_value(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|part| !part.is_empty())
}

fn parse_ints<const N: usize>(value: &str) -> Option<[i32; N]> {
    let mut parts = parse_multi_value(value);
    let mut result = [0; N];
    for slot in &mut result {
        *slot = parts.next()?.parse().ok()?;
    }
    Some(result)
}

fn parse_insets(value: &str) -> Option<Insets> {
    let [top, left, bottom, right] = parse_ints::<4>(value)?;
    Some(Insets::new(top, left, bottom, right))
}

fn parse_size(value: &str) -> Option<Size> {
    let [width, height] = parse_ints::<2>(value)?;
    Some(Size::new(width, height))
}

/// `top,left,bottom,right` is an empty border, a fifth value adds a line color, and a single
/// value is a line color or, when classes can be loaded, a border class name.
fn parse_border(value: &str, allow_class: bool) -> Option<Value> {
    let parts: Vec<&str> = parse_multi_value(value).collect();
    match parts.len() {
        0 => None,
        1 => {
            if !allow_class {
                return Some(Value::String(value.to_owned()));
            }
            Some(Value::Border(match Color::from_hex(parts[0]) {
                Some(color) => Border::Line { color, widths: Insets::all(1) },
                None => Border::Class(parts[0].to_owned()),
            }))
        }
        len if len >= 4 => {
            let widths = parse_insets(value)?;
            if len > 4 {
                let color = Color::from_hex(parts[4])?;
                Some(Value::Border(Border::Line { color, widths }))
            } else {
                Some(Value::Border(Border::Empty(widths)))
            }
        }
        _ => {
            log::warn!("can't parse border {value}");
            None
        }
    }
}

fn parse_int_or_float(value: &str) -> Option<Value> {
    if value.contains('.') {
        value.parse::<f64>().ok().map(Value::Float)
    } else {
        value.parse::<i32>().ok().map(Value::Int)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_by_key_suffix() {
        assert_eq!(
            parse_string_value("-6,8,-6,8", "EditorTabs.tabInsets"),
            Some(Value::Insets(Insets::new(-6, 8, -6, 8)))
        );
        assert_eq!(
            parse_string_value("40,30", "TitlePane.Button.preferredSize.compact"),
            Some(Value::Size(Size::new(40, 30)))
        );
        assert_eq!(
            parse_string_value("#3574F0", "Foo.background"),
            Some(Value::Color(Color::rgb(0x35, 0x74, 0xF0)))
        );
        assert_eq!(
            parse_string_value("blue-60", "Foo.background"),
            Some(Value::String("blue-60".into()))
        );
    }

    #[test]
    fn parses_borders() {
        assert_eq!(
            parse_ui_theme_value("Foo.border", Value::String("1,2,3,4".into())),
            Some(Value::Border(Border::Empty(Insets::new(1, 2, 3, 4))))
        );
        assert_eq!(
            parse_ui_theme_value("Foo.border", Value::String("1,0,0,0,#FF0000".into())),
            Some(Value::Border(Border::Line {
                color: Color::rgb(0xFF, 0, 0),
                widths: Insets::new(1, 0, 0, 0)
            }))
        );
    }
}
