//! The settings Jolt keeps between runs, where IntelliJ keeps its `options` files (`laf.xml`,
//! `editor-font.xml`, `ui.lnf.xml`, `other.xml`): one JSON file in the configuration directory,
//! written when settings are applied and read at startup.

use std::path::PathBuf;

use gpui::{App, BorrowAppContext as _, SharedString, px};
use jolt_ui::{ActiveTheme, Theme};
use serde_json::{Map, Value, json};

use jolt_editor::EditorSettings;

use crate::pages::{AppearanceOptions, EditorAppearanceOptions, GitOptions};
use crate::theme_sync::ThemeSync;

/// The configuration directory: `~/Library/Application Support/Jolt` on macOS, the XDG one on
/// Linux, `%APPDATA%\Jolt` on Windows.
fn config_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/Jolt"))
    } else if cfg!(target_os = "windows") {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Jolt"))
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("jolt"))
    }
}

fn options_path() -> Option<PathBuf> {
    Some(config_dir()?.join("options.json"))
}

fn read() -> Map<String, Value> {
    let Some(path) = options_path() else { return Map::new() };
    let Ok(text) = std::fs::read_to_string(&path) else { return Map::new() };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => {
            log::warn!("cannot read the settings in {}", path.display());
            Map::new()
        }
    }
}

/// The theme saved by the last run, if any.
pub fn saved_theme() -> Option<String> {
    read().get("theme").and_then(Value::as_str).map(str::to_owned)
}

/// Applies the saved settings other than the theme: the editor and UI fonts and the appearance
/// options.
pub fn load(cx: &mut App) {
    let options = read();
    if let Some(Value::Object(editor)) = options.get("editorFont") {
        cx.update_global::<Theme, _>(|theme, _| {
            if let Some(family) = editor.get("family").and_then(Value::as_str) {
                theme.editor_font_family = SharedString::from(family.to_owned());
            }
            if let Some(size) = editor.get("size").and_then(Value::as_f64) {
                theme.editor_font_size = px(size as f32);
            }
            if let Some(spacing) = editor.get("lineSpacing").and_then(Value::as_f64) {
                theme.editor_line_spacing = Some(spacing as f32);
            }
            if let Some(ligatures) = editor.get("ligatures").and_then(Value::as_bool) {
                theme.editor_ligatures = ligatures;
            }
            if let Some(weight) = editor.get("weight").and_then(Value::as_f64) {
                theme.editor_weight = gpui::FontWeight(weight as f32);
            }
            if let Some(weight) = editor.get("boldWeight").and_then(Value::as_f64) {
                theme.editor_bold_weight = gpui::FontWeight(weight as f32);
            }
            theme.editor_fallback =
                editor.get("fallback").and_then(Value::as_str).map(|family| SharedString::from(family.to_owned()));
            if let Some(Value::Array(features)) = editor.get("characterVariants") {
                theme.editor_features = features.iter().filter_map(Value::as_str).map(str::to_owned).collect();
            }
        });
    }
    if let Some(Value::Object(ui)) = options.get("uiFont") {
        cx.update_global::<Theme, _>(|theme, _| {
            if let Some(family) = ui.get("family").and_then(Value::as_str) {
                theme.ui_font_family = SharedString::from(family.to_owned());
            }
            if let Some(size) = ui.get("size").and_then(Value::as_f64) {
                theme.ui_font_size = px(size as f32);
            }
        });
    }
    if let Some(Value::Object(appearance)) = options.get("appearance") {
        cx.set_global(AppearanceOptions::from_json(appearance));
    }
    if let Some(Value::Object(sync)) = options.get("themeSync") {
        let mut settings = ThemeSync::default();
        if let Some(enabled) = sync.get("enabled").and_then(Value::as_bool) {
            settings.enabled = enabled;
        }
        if let Some(dark) = sync.get("preferredDark").and_then(Value::as_str) {
            settings.preferred_dark = dark.to_owned();
        }
        if let Some(light) = sync.get("preferredLight").and_then(Value::as_str) {
            settings.preferred_light = light.to_owned();
        }
        cx.set_global(settings);
    }
    if let Some(Value::Object(editor)) = options.get("editor") {
        let mut settings = EditorSettings::default();
        if let Some(value) = editor.get("blinkCaret").and_then(Value::as_bool) {
            settings.blink_caret = value;
        }
        if let Some(value) = editor.get("blinkPeriod").and_then(Value::as_u64) {
            settings.blink_period_ms = value;
        }
        if let Some(value) = editor.get("lineNumbers").and_then(Value::as_bool) {
            settings.line_numbers = value;
        }
        if let Some(value) = editor.get("rightMargin").and_then(Value::as_bool) {
            settings.right_margin = value;
        }
        if let Some(value) = editor.get("roundedHighlighting").and_then(Value::as_bool) {
            settings.rounded_highlighting = value;
        }
        cx.set_global(settings);
        cx.set_global(EditorAppearanceOptions::from_json(editor));
    }
    if let Some(Value::Object(git)) = options.get("git") {
        cx.set_global(GitOptions::from_json(git));
    }
}

/// Writes the applied settings.
pub fn save(cx: &App) {
    let theme = cx.theme();
    let mut options = Map::new();
    options.insert("theme".into(), json!(theme.id()));
    let sync = ThemeSync::get(cx);
    options.insert(
        "themeSync".into(),
        json!({ "enabled": sync.enabled, "preferredDark": sync.preferred_dark, "preferredLight": sync.preferred_light }),
    );
    options.insert(
        "editorFont".into(),
        json!({
            "family": theme.editor_font_family.as_ref(),
            "size": f32::from(theme.editor_font_size),
            // Rounded to the field's precision, without the float's noise.
            "lineSpacing": theme.editor_line_spacing.map(|spacing| (f64::from(spacing) * 100.).round() / 100.),
            "ligatures": theme.editor_ligatures,
            "weight": theme.editor_weight.0,
            "boldWeight": theme.editor_bold_weight.0,
            "fallback": theme.editor_fallback.as_ref().map(|family| family.as_ref()),
            "characterVariants": theme.editor_features,
        }),
    );
    let custom = theme.ui_font_family.as_ref() != jolt_ui::fonts::UI_FONT_FAMILY || theme.ui_font_size != px(13.);
    if custom {
        options.insert(
            "uiFont".into(),
            json!({ "family": theme.ui_font_family.as_ref(), "size": f32::from(theme.ui_font_size) }),
        );
    }
    let appearance = cx.try_global::<AppearanceOptions>().cloned().unwrap_or_default();
    options.insert("appearance".into(), Value::Object(appearance.to_json()));
    let settings = EditorSettings::get(cx);
    let mut editor = cx.try_global::<EditorAppearanceOptions>().cloned().unwrap_or_default().to_json();
    editor.insert("blinkCaret".into(), json!(settings.blink_caret));
    editor.insert("blinkPeriod".into(), json!(settings.blink_period_ms));
    editor.insert("lineNumbers".into(), json!(settings.line_numbers));
    editor.insert("rightMargin".into(), json!(settings.right_margin));
    editor.insert("roundedHighlighting".into(), json!(settings.rounded_highlighting));
    options.insert("editor".into(), Value::Object(editor));
    if let Some(git) = cx.try_global::<GitOptions>() {
        options.insert("git".into(), Value::Object(git.to_json()));
    }

    let Some(path) = options_path() else { return };
    let text = serde_json::to_string_pretty(&Value::Object(options)).unwrap_or_default();
    let result = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text));
    if let Err(error) = result {
        log::error!("cannot save the settings to {}: {error}", path.display());
    }
}
