// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/ColorMap.kt.

use std::collections::HashMap;

use indexmap::IndexMap;
use serde_json::{Map, Value as Json};

use crate::Color;
use crate::value::is_color_like;

/// An entry of a theme's `colors` section: a literal color or the name of another entry.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorValue {
    Named(String),
    Color(Color),
}

pub(crate) fn read_color_map(object: &Map<String, Json>) -> IndexMap<String, ColorValue> {
    let mut result = IndexMap::with_capacity(object.len());
    for (key, value) in object {
        match value {
            Json::String(text) => {
                if is_color_like(text) {
                    if let Some(color) = Color::from_hex(text) {
                        result.insert(key.clone(), ColorValue::Color(color));
                        continue;
                    }
                    log::warn!("{key}={text} has # prefix but cannot be parsed as color");
                }
                result.insert(key.clone(), ColorValue::Named(text.clone()));
            }
            other => log::warn!("not a color: {key}={other}"),
        }
    }
    result
}

/// Resolves every entry of a theme's `colors` section to a color, following chains of names.
/// Port of `initializeNamedColors`.
pub(crate) fn initialize_named_colors(raw: &IndexMap<String, ColorValue>) -> HashMap<String, Color> {
    let mut colors = HashMap::with_capacity(raw.len());
    let mut named_named = Vec::new();

    for (key, value) in raw {
        match value {
            ColorValue::Color(color) => {
                colors.insert(key.clone(), *color);
            }
            ColorValue::Named(name) => match raw.get(name) {
                None => {
                    log::warn!("color {name} is not mapped for key {key}");
                    colors.insert(key.clone(), Color::TRANSPARENT);
                }
                Some(ColorValue::Color(color)) => {
                    colors.insert(key.clone(), *color);
                }
                Some(ColorValue::Named(next)) => {
                    if name == next {
                        log::warn!("can't handle value {next} for key '{key}'");
                    } else {
                        named_named.push((key.clone(), next.clone()));
                    }
                }
            },
        }
    }

    for (key, name) in named_named {
        if let Some(color) = resolve_color_by_chain(&key, &name, raw, &colors) {
            colors.insert(key, color);
        }
    }
    colors
}

/// Follows a chain of named references of any length. Port of `resolveColorByChain`.
fn resolve_color_by_chain(
    key: &str,
    name: &str,
    raw: &IndexMap<String, ColorValue>,
    colors: &HashMap<String, Color>,
) -> Option<Color> {
    let mut current = name;
    // A chain cannot be longer than the number of colors unless it is cyclic.
    for _ in 0..raw.len() {
        if let Some(color) = colors.get(current) {
            return Some(*color);
        }
        match raw.get(current) {
            None => {
                log::warn!("can't calculate color {name} for key '{key}': {current} is not mapped");
                return None;
            }
            Some(ColorValue::Color(color)) => return Some(*color),
            Some(ColorValue::Named(next)) => current = next,
        }
    }
    log::warn!("can't calculate color {name} for key '{key}' because of a cyclic reference");
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(entries: &[(&str, &str)]) -> IndexMap<String, ColorValue> {
        let object: Map<String, Json> = entries
            .iter()
            .map(|(k, v)| (k.to_string(), Json::String(v.to_string())))
            .collect();
        read_color_map(&object)
    }

    #[test]
    fn resolves_chains() {
        let colors = initialize_named_colors(&raw(&[
            ("a", "b"),
            ("b", "c"),
            ("c", "#010203"),
            ("missing", "nowhere"),
        ]));
        assert_eq!(colors["a"], Color::rgb(1, 2, 3));
        assert_eq!(colors["missing"], Color::TRANSPARENT);
    }

    #[test]
    fn leaves_cycles_unresolved() {
        let colors = initialize_named_colors(&raw(&[("a", "b"), ("b", "c"), ("c", "a")]));
        assert!(colors.get("a").is_none());
    }
}
