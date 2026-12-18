// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/openapi/keymap/impl/ui/KeymapPanel.java
// - platform/platform-impl/src/com/intellij/openapi/keymap/impl/ui/KeymapPanelUi.java

use crate::form::{COMPONENT_GAP, DEFAULT_GAP, SMALL_ROW_GAP};
use gpui::{App, AppContext as _, Context, Entity, Global, Render, SharedString, Subscription, Window, div, prelude::*, px, uniform_list};
use jolt_actions::{ActionSystem, KeyStroke, MAC_KEYMAP, ResolvedKeymap, Shortcut, strip_mnemonic};
use jolt_ui::{
    ActiveTheme,
    button::Button,
    search_field::SearchFieldWithExtension,
    text_field::{TextField, TextFieldEvent},
    tree::TreeLayout,
};
use std::collections::BTreeMap;

type Stroke = (bool, bool, bool, bool, String);
#[derive(Default, Clone, PartialEq)]
pub struct Overrides(pub BTreeMap<String, Option<Stroke>>);
impl Global for Overrides {}
impl Overrides {
    pub fn apply_to(&self, map: &mut ResolvedKeymap) {
        for (id, key) in &self.0 {
            let keys = key
                .iter()
                .map(|(ctrl, alt, shift, meta, key)| Shortcut {
                    first: KeyStroke { ctrl: *ctrl, alt: *alt, shift: *shift, meta: *meta, key: key.clone() },
                    second: None,
                })
                .collect();
            map.replace_shortcuts(id, keys);
        }
    }
}
pub struct KeymapPage {
    base: ResolvedKeymap,
    names: Vec<(String, String)>,
    selected: Option<String>,
    edits: Overrides,
    filter: Entity<TextField>,
    recording: Option<Subscription>,
    status: SharedString,
}
impl KeymapPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let system = ActionSystem::load_bundled(MAC_KEYMAP);
        let mut ids: Vec<_> = system.keymap.action_ids().chain(jolt_editor::ACTIONS.iter().copied()).collect();
        ids.extend([
            "RecentLocations",
            "ShowBookmarks",
            "SplitVertically",
            "SplitHorizontally",
            "PinActiveEditorTab",
            "SaveAll",
            "ReopenClosedTab",
            "ToggleBookmark",
        ]);
        ids.sort_unstable();
        ids.dedup();
        let mut names: Vec<_> = ids
            .into_iter()
            .map(|id| {
                let label = system
                    .registry
                    .get(id)
                    .and_then(|def| def.text.as_deref())
                    .map(strip_mnemonic)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| id.to_owned());
                (label, id.to_owned())
            })
            .collect();
        names.sort_by_cached_key(|entry| entry.0.to_lowercase());
        let filter = cx.new(TextField::new);
        cx.subscribe(&filter, |this, _, _: &TextFieldEvent, cx| {
            this.selected = None;
            this.status = "".into();
            this.recording = None;
            cx.notify();
        })
        .detach();
        Self {
            base: system.keymap,
            names,
            selected: None,
            edits: cx.try_global::<Overrides>().cloned().unwrap_or_default(),
            filter,
            recording: None,
            status: "".into(),
        }
    }
    pub fn is_modified(&self, cx: &App) -> bool {
        self.edits != cx.try_global::<Overrides>().cloned().unwrap_or_default()
    }
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        cx.set_global(self.edits.clone());
        cx.notify();
    }
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.edits = cx.try_global::<Overrides>().cloned().unwrap_or_default();
        self.status = "".into();
        self.recording = None;
        cx.notify();
    }
    fn capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else { return };
        let target = window.window_handle();
        let owner = cx.weak_entity();
        self.status = "Press a shortcut or Escape to cancel".into();
        self.recording = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if target != window.window_handle() {
                return;
            }
            let _ = owner.update(cx, |this, cx| {
                cx.stop_propagation();
                let key = &event.keystroke;
                let m = key.modifiers;
                this.recording = None;
                this.status = "".into();
                if key.key != "escape" {
                    let stroke = KeyStroke { ctrl: m.control, alt: m.alt, shift: m.shift, meta: m.platform, key: key.key.clone() };
                    let mut map = this.base.clone();
                    this.edits.apply_to(&mut map);
                    let conflict =
                        this.names.iter().find(|(_, other)| other != &id && map.shortcuts(other).iter().any(|s| s.first == stroke));
                    if !m.control && !m.platform && !m.alt && !key.key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok()) {
                        this.status = "Use Command, Control, Option or a function key".into();
                    } else if let Some((label, _)) = conflict {
                        this.status = format!("Already assigned to {label}").into();
                    } else if matches!(stroke.to_string().as_str(), "cmd-q" | "cmd-h" | "alt-cmd-h") {
                        this.status = "Reserved application shortcut".into();
                    } else {
                        this.edits.0.insert(id.clone(), Some((m.control, m.alt, m.shift, m.platform, key.key.clone())));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
impl Render for KeymapPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.color_or("Component.borderColor", 0x393B40);
        let selected = theme.color_or("Tree.selectionBackground", 0x2E436E);
        let row_height = TreeLayout::from_theme(cx).row_height;
        let mut map = self.base.clone();
        self.edits.apply_to(&mut map);
        let query = self.filter.read(cx).text().to_lowercase();
        let rows: Vec<_> = self
            .names
            .iter()
            .filter(|(label, id)| label.to_lowercase().contains(&query) || id.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let available = self.selected.is_some();
        let edited = self.selected.as_ref().is_some_and(|id| self.edits.0.contains_key(id));
        let list = uniform_list(
            "keymap-actions",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| {
                        let (name, id) = rows[i].clone();
                        let label = map
                            .shortcuts(&id)
                            .iter()
                            .map(|s| {
                                let strokes: Vec<_> = std::iter::once(&s.first)
                                    .chain(s.second.as_ref())
                                    .map(|k| (k.ctrl, k.alt, k.shift, k.meta, k.key.as_str()))
                                    .collect();
                                jolt_ui::popup_menu::mac_shortcut_text(&strokes)
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        div()
                            .id(("binding", i))
                            .w_full()
                            .gap(px(DEFAULT_GAP))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(DEFAULT_GAP))
                            .h(px(row_height))
                            .whitespace_nowrap()
                            .when(this.selected.as_ref() == Some(&id), |d| d.bg(selected))
                            .child(div().flex_1().min_w_0().overflow_hidden().child(name))
                            .child(label)
                            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, window, cx| {
                                this.recording = None;
                                this.selected = Some(id.clone());
                                this.status = id.clone().into();
                                if ev.click_count() == 2 {
                                    this.capture(window, cx);
                                }
                                cx.notify();
                            }))
                    })
                    .collect()
            }),
        )
        .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SMALL_ROW_GAP))
            .p(px(DEFAULT_GAP))
            .text_color(theme.color_or("Label.foreground", 0xDFE1E5))
            .child(
                div().flex().items_center().gap(px(DEFAULT_GAP)).child(MAC_KEYMAP).child(
                    div()
                        .flex_1()
                        .h(px(jolt_ui::form::FIELD_HEIGHT))
                        .child(SearchFieldWithExtension::new("Search actions").editor(self.filter.clone())),
                ),
            )
            .child(div().flex_1().min_h_0().border_1().border_color(border).child(list))
            .child(div().child(self.status.clone()))
            .child(
                div()
                    .flex()
                    .gap(px(COMPONENT_GAP))
                    .child(
                        Button::new("change-key", "Set Shortcut")
                            .enabled(available)
                            .on_click(cx.listener(|this, _, window, cx| this.capture(window, cx))),
                    )
                    .child(Button::new("clear-key", "Remove Shortcut").enabled(available).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(id) = &this.selected {
                            this.recording = None;
                            this.edits.0.insert(id.clone(), None);
                            cx.notify();
                        }
                    })))
                    .child(Button::new("reset-key", "Reset Shortcut").enabled(edited).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(id) = &this.selected {
                            this.recording = None;
                            this.edits.0.remove(id);
                            cx.notify();
                        }
                    }))),
            )
    }
}
#[test]
fn overrides_replace_or_clear_inherited_keys() {
    let mut map = ResolvedKeymap::default();
    let mut options = Overrides::default();
    options.0.insert("SaveAll".into(), Some((false, false, true, true, "s".into())));
    options.apply_to(&mut map);
    assert_eq!(map.shortcuts("SaveAll")[0].to_string(), "shift-cmd-s");
    options.0.insert("SaveAll".into(), None);
    options.apply_to(&mut map);
    assert!(map.shortcuts("SaveAll").is_empty());
}
