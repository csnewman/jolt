// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - platform/platform-impl/src/com/intellij/toolWindow/ToolWindowDragHelper.kt
// - platform/platform-impl/src/com/intellij/openapi/wm/impl/FloatingDecorator.java
// - platform/platform-impl/src/com/intellij/ide/actions/ToolWindowMoveAction.java

use super::*;
use gpui::{Bounds, TitlebarOptions, WindowBounds, WindowOptions};

pub(super) struct ToolDrag(pub &'static str);
pub(super) struct Detached {
    content: gpui::AnyView,
}
impl Render for Detached {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .bg(window_theme::background(theme))
            .font(jolt_ui::fonts::ui_font(&theme.ui_font_family))
            .text_size(theme.ui_font_size)
            .text_color(window_theme::foreground(theme))
            .child(self.content.clone())
    }
}
impl Workbench {
    pub(super) fn dock_at(&mut self, id: &'static str, anchor: Anchor, split: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.redock(id, window, cx);
        self.hide_tool_window(id, window, cx);
        if let Some(tool) = self.tool_windows.iter_mut().find(|t| t.id == id) {
            tool.anchor = anchor;
            tool.split = split;
            tool.on_stripe = true;
        }
        self.show_tool_window(id, window, cx);
    }
    pub(super) fn redock(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(float) = self.floating.remove(id) {
            let _ = float.update(cx, |_, w, _| w.remove_window());
            self.show_tool_window(id, window, cx);
        }
    }
    pub(super) fn float_tool(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.floating.contains_key(id) {
            return;
        }
        let Some(tool) = self.tool_windows.iter().find(|t| t.id == id) else { return };
        let content: gpui::AnyView = match id {
            layout::PROJECT => self.project_view.clone().into(),
            "Commit" => self.commit_view.clone().into(),
            "Version Control" => self.log_view.clone().into(),
            _ => return,
        };
        let mut size = window.viewport_size();
        match tool.anchor {
            Anchor::Left => size.width = self.left_width,
            Anchor::Right => size.width = self.right_width,
            Anchor::Bottom => size.height = self.bottom_height,
        }
        let bounds = Bounds::centered_at(window.bounds().center(), size);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(tool.title.clone()), ..Default::default() }),
            ..Default::default()
        };
        self.hide_tool_window(id, window, cx);
        let owner = cx.weak_entity();
        let handle = window.window_handle();
        let task = cx.open_window(options, move |window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                let _ = handle.update(cx, |_, parent, cx| {
                    owner.update(cx, |this, cx| {
                        this.floating.remove(id);
                        this.show_tool_window(id, parent, cx);
                    })
                });
                true
            });
            cx.new(|_| Detached { content })
        });
        cx.spawn_in(window, async move |this, cx| {
            let opened = task.await;
            let _ = this.update_in(cx, |this, window, cx| match opened {
                Ok(handle) => {
                    this.floating.insert(id, handle);
                    cx.notify();
                }
                Err(e) => {
                    this.show_tool_window(id, window, cx);
                    notify_error(window, "tool.window", "Cannot float tool window", &e.to_string(), cx);
                }
            });
        })
        .detach();
    }
}
