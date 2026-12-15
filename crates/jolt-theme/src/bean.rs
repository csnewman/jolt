// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-impl/src/com/intellij/ide/ui/UIThemeBean.kt.

use indexmap::IndexMap;
use serde_json::{Map, Value as Json};

use crate::color_map::{ColorValue, read_color_map};
use crate::value::{Value, parse_string_value};
use crate::{Os, ThemeError};

/// The contents of one `*.theme.json` file, merged with its parents once
/// [`import_from_parent_theme`] has run.
#[derive(Clone, Debug, Default)]
pub struct ThemeBean {
    pub name: Option<String>,
    pub name_key: Option<String>,
    pub parent_theme: Option<String>,
    pub author: Option<String>,
    /// The editor color scheme the theme asks for.
    pub editor_scheme: Option<String>,
    pub dark: bool,
    /// The `ui` section, flattened to dotted keys. `None` values stand for JSON values that
    /// failed to parse: applying them removes the key, as `UIDefaults.put(key, null)` does.
    pub ui: Option<IndexMap<String, Option<Value>>>,
    pub icons: Option<Map<String, Json>>,
    pub background: Option<Map<String, Json>>,
    pub empty_frame_background: Option<Map<String, Json>>,
    pub colors: Option<IndexMap<String, ColorValue>>,
    pub icon_colors_on_selection: Option<IndexMap<String, ColorValue>>,
}

/// Reads a theme file. Port of `readTheme`.
pub fn read_theme(json: &str, os: Os) -> Result<ThemeBean, ThemeError> {
    let root: Json = serde_json::from_str(json).map_err(ThemeError::Json)?;
    let Json::Object(root) = root else {
        return Err(ThemeError::NotAnObject);
    };

    let mut bean = ThemeBean::default();
    for (key, value) in &root {
        match value {
            Json::Object(object) => match key.as_str() {
                "icons" => bean.icons = Some(object.clone()),
                "background" => bean.background = Some(object.clone()),
                "emptyFrameBackground" => bean.empty_frame_background = Some(object.clone()),
                "colors" => bean.colors = Some(read_color_map(object)),
                "iconColorsOnSelection" => bean.icon_colors_on_selection = Some(read_color_map(object)),
                "ui" => {
                    let mut map = IndexMap::with_capacity(700);
                    read_flat_map(object, &mut Vec::new(), &mut map, os);
                    put_defaults_if_absent(&mut map);
                    bean.ui = Some(
                        map.into_iter()
                            .map(|(key, entry)| (key, entry.value))
                            .collect(),
                    );
                }
                "UIDesigner" => {}
                _ => log::warn!("unknown object: {key}"),
            },
            Json::String(text) => match key.as_str() {
                "id" => log::warn!("do not set theme id in JSON (value={text})"),
                "name" => bean.name = Some(text.clone()),
                "nameKey" => bean.name_key = Some(text.clone()),
                "parentTheme" => bean.parent_theme = Some(text.clone()),
                "author" => bean.author = Some(text.clone()),
                "editorScheme" => bean.editor_scheme = Some(text.clone()),
                _ => {}
            },
            Json::Bool(flag) => {
                if key == "dark" {
                    bean.dark = *flag;
                }
            }
            other => log::warn!("unknown field: {key}={other}"),
        }
    }

    if bean.ui.is_none() {
        let mut map = IndexMap::new();
        put_defaults_if_absent(&mut map);
        bean.ui = Some(map.into_iter().map(|(key, entry)| (key, entry.value)).collect());
    }
    Ok(bean)
}

struct FlatEntry {
    value: Option<Value>,
    /// Set by an `os.default` key: a value for the current OS replaces it.
    os_default: bool,
}

/// Flattens nested objects to dotted keys and resolves per-OS values. Port of
/// `readFlatMapFromJson` and `putEntry`.
///
/// `"Editor": { "SearchField": { "borderInsets": "7,10,7,8" } }` becomes
/// `"Editor.SearchField.borderInsets"`. A `"UI"` path element is appended without a dot.
/// `"Menu.borderColor": { "os.default": "Grey12", "os.windows": "Blue12" }` becomes
/// `"Menu.borderColor"` with the value for the current OS. `"*"` patterns are not expanded here.
fn read_flat_map(
    object: &Map<String, Json>,
    prefix: &mut Vec<String>,
    result: &mut IndexMap<String, FlatEntry>,
    os: Os,
) {
    for (key, value) in object {
        match value {
            Json::Object(child) => {
                prefix.push(key.clone());
                read_flat_map(child, prefix, result, os);
                prefix.pop();
            }
            Json::Array(items) => {
                let mut path = prefix.join(".");
                if !path.is_empty() {
                    path.push('.');
                }
                path.push_str(key);
                for item in items {
                    match item {
                        Json::String(text) => {
                            result.insert(
                                path.clone(),
                                FlatEntry { value: Some(Value::String(text.clone())), os_default: false },
                            );
                        }
                        other => log::warn!("unsupported value in array {path}: {other}"),
                    }
                }
            }
            Json::String(text) => put_entry(prefix, key, result, os, |k| parse_string_value(text, k)),
            Json::Number(number) => put_entry(prefix, key, result, os, |_| {
                Some(match number.as_i64().and_then(|n| i32::try_from(n).ok()) {
                    Some(int) => Value::Int(int),
                    None => Value::Float(number.as_f64().unwrap_or_default()),
                })
            }),
            Json::Bool(flag) => put_entry(prefix, key, result, os, |_| Some(Value::Bool(*flag))),
            Json::Null => {}
        }
    }
}

fn put_entry(
    prefix: &[String],
    key: &str,
    result: &mut IndexMap<String, FlatEntry>,
    os: Os,
    value: impl FnOnce(&str) -> Option<Value>,
) {
    let mut path = String::new();
    for (index, element) in prefix.iter().enumerate() {
        if index > 0 && element != "UI" {
            path.push('.');
        }
        path.push_str(element);
    }

    match key {
        _ if key == os.theme_key() => {}
        "os.windows" | "os.mac" | "os.linux" => return,
        "os.default" => {
            let value = value(&path);
            match result.get(&path) {
                Some(existing) if existing.os_default => {
                    log::error!("duplicated value: (value={value:?}, compositeKey={path})");
                }
                Some(_) => {}
                None => {
                    result.insert(path, FlatEntry { value, os_default: true });
                }
            }
            return;
        }
        "UI" => path.push_str(key),
        _ => {
            if !path.is_empty() {
                path.push('.');
            }
            path.push_str(key);
        }
    }

    let value = value(&path);
    result.insert(path, FlatEntry { value, os_default: false });
}

/// Keys that New UI code expects every theme to define. Port of `putDefaultsIfAbsent`.
fn put_defaults_if_absent(ui: &mut IndexMap<String, FlatEntry>) {
    let defaults = [
        ("EditorTabs.underlineArc", Value::Int(4)),
        // Require themes to specify the tool window stripe button colors explicitly, without "*".
        ("ToolWindow.Button.selectedBackground", Value::String("#3573F0".into())),
        ("ToolWindow.Button.selectedForeground", Value::String("#FFFFFF".into())),
    ];
    for (key, value) in defaults {
        ui.entry(key.to_owned())
            .or_insert(FlatEntry { value: Some(value), os_default: false });
    }
}

/// Fills in everything the theme does not define from its parent. Port of `importFromParentTheme`.
pub fn import_from_parent_theme(theme: &mut ThemeBean, parent: &ThemeBean) {
    theme.ui = import_map(theme.ui.take(), parent.ui.as_ref());
    theme.icons = import_icons(theme.icons.take(), parent.icons.as_ref());
    theme.background = import_json_map(theme.background.take(), parent.background.as_ref());
    theme.empty_frame_background =
        import_json_map(theme.empty_frame_background.take(), parent.empty_frame_background.as_ref());
    theme.colors = import_map(theme.colors.take(), parent.colors.as_ref());
    theme.icon_colors_on_selection =
        import_map(theme.icon_colors_on_selection.take(), parent.icon_colors_on_selection.as_ref());
}

/// The parent's entries that the child does not override, in the parent's order, then the
/// child's entries. Port of `importMapFromParentTheme`.
fn import_map<T: Clone>(
    map: Option<IndexMap<String, T>>,
    parent: Option<&IndexMap<String, T>>,
) -> Option<IndexMap<String, T>> {
    let Some(parent) = parent else { return map };
    let Some(map) = map else { return Some(parent.clone()) };
    let mut result = IndexMap::with_capacity(parent.len() + map.len());
    for (key, value) in parent {
        if !map.contains_key(key) {
            result.insert(key.clone(), value.clone());
        }
    }
    result.extend(map);
    Some(result)
}

fn import_json_map(
    map: Option<Map<String, Json>>,
    parent: Option<&Map<String, Json>>,
) -> Option<Map<String, Json>> {
    let Some(parent) = parent else { return map };
    let Some(map) = map else { return Some(parent.clone()) };
    let mut result = Map::new();
    for (key, value) in parent {
        if !map.contains_key(key) {
            result.insert(key.clone(), value.clone());
        }
    }
    result.extend(map);
    Some(result)
}

/// Like [`import_json_map`], but the `ColorPalette` maps of both are merged. Port of
/// `importIconsFromParentTheme`.
fn import_icons(
    map: Option<Map<String, Json>>,
    parent: Option<&Map<String, Json>>,
) -> Option<Map<String, Json>> {
    let palette = map.as_ref().and_then(|m| m.get("ColorPalette")).cloned();
    let parent_palette = parent.and_then(|m| m.get("ColorPalette")).cloned();
    let mut result = import_json_map(map, parent)?;
    if let (Some(Json::Object(palette)), Some(Json::Object(mut united))) = (palette, parent_palette) {
        united.extend(palette);
        result.insert("ColorPalette".into(), Json::Object(united));
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Insets};

    #[test]
    fn flattens_nested_keys_and_os_values() {
        let bean = read_theme(
            r##"{
              "name": "Test",
              "dark": true,
              "ui": {
                "Editor": { "SearchField": { "borderInsets": "7,10,7,8" } },
                "Menu.borderColor": { "os.default": "#111111", "os.mac": "#222222", "os.windows": "#333333" },
                "Other": { "os.windows": "#333333", "os.default": "#444444" },
                "Foo": { "UI": "FooUIClass" },
                "*": { "background": "#555555" }
              }
            }"##,
            Os::Mac,
        )
        .unwrap();
        let ui = bean.ui.unwrap();
        assert_eq!(
            ui["Editor.SearchField.borderInsets"],
            Some(Value::Insets(Insets::new(7, 10, 7, 8)))
        );
        assert_eq!(ui["Menu.borderColor"], Some(Value::Color(Color::from_rgb(0x222222))));
        assert_eq!(ui["Other"], Some(Value::Color(Color::from_rgb(0x444444))));
        assert_eq!(ui["FooUI"], Some(Value::String("FooUIClass".into())));
        assert_eq!(ui["*.background"], Some(Value::Color(Color::from_rgb(0x555555))));
        assert_eq!(ui["EditorTabs.underlineArc"], Some(Value::Int(4)));
    }

    #[test]
    fn child_overrides_parent_and_keeps_parent_order() {
        let mut parent = read_theme(r#"{ "ui": { "A": 1, "B": 2 } }"#, Os::Mac).unwrap();
        parent.ui.as_mut().unwrap().shift_remove("EditorTabs.underlineArc");
        let mut child = read_theme(r#"{ "ui": { "B": 3, "C": 4 } }"#, Os::Mac).unwrap();
        import_from_parent_theme(&mut child, &parent);
        let ui = child.ui.unwrap();
        let keys: Vec<&str> = ui.keys().map(String::as_str).collect();
        assert_eq!(keys[0], "A");
        assert_eq!(ui["B"], Some(Value::Int(3)));
        assert_eq!(ui["C"], Some(Value::Int(4)));
    }
}
