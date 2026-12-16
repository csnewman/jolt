//! A control port for development and testing, built with the `debug-port` feature and enabled by
//! setting `JOLT_DEBUG_SOCKET` to a socket path. Each connection sends lines and gets one reply
//! line per command (`ok`, a value, or `error: ...`). Coordinates are window points.
//!
//! - `move X Y`, `down X Y [N]`, `up X Y [N]`, `click X Y [N]`: mouse input, N the click count;
//!   `move` while the button is down drags.
//! - `scroll X Y DX DY`: a precise (pixel) scroll at a point.
//! - `key KEYSTROKE`: a key press such as `cmd-o` or `down`; `type TEXT`: types the text.
//! - `capture PATH`: renders the current frame offscreen and saves it as a PNG, which works when
//!   the screen is locked or the window is hidden. Every command draws a frame first, since none
//!   are drawn while the screen is locked.
//! - `resize W H`: resizes the window's content; `size`: the window's content size.
//! - `windows`: how many windows are open; `use N`: the window the commands act on, by the order
//!   they opened (0, the first, by default).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::mpsc;
use std::time::Duration;

use gpui::{
    App, AsyncApp, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, Window, point, px,
};

type Request = (String, mpsc::Sender<String>);

pub fn start(cx: &mut App) {
    let Ok(path) = std::env::var("JOLT_DEBUG_SOCKET") else { return };
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            log::error!("debug port: cannot listen on {path}: {error}");
            return;
        }
    };
    log::info!("debug port listening on {path}");
    let (requests, incoming) = mpsc::channel::<Request>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let requests = requests.clone();
            std::thread::spawn(move || {
                let Ok(mut writer) = stream.try_clone() else { return };
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let (reply, answer) = mpsc::channel();
                    if requests.send((line, reply)).is_err() {
                        return;
                    }
                    let answer = answer.recv().unwrap_or_else(|_| "error: no answer".into());
                    if writeln!(writer, "{answer}").is_err() {
                        return;
                    }
                }
            });
        }
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut state = State::default();
        loop {
            while let Ok((line, reply)) = incoming.try_recv() {
                let answer = cx.update(|cx| state.handle(&line, cx));
                let _ = reply.send(answer);
            }
            cx.background_executor().timer(Duration::from_millis(5)).await;
        }
    })
    .detach();
}

#[derive(Default)]
struct State {
    pressed: Option<MouseButton>,
    /// The window commands act on, as an index into the app's windows (`use N`).
    target: usize,
}

impl State {
    fn handle(&mut self, line: &str, cx: &mut App) -> String {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some((&command, args)) = parts.split_first() else { return "error: empty command".into() };
        let number = |index: usize| args.get(index).and_then(|value| value.parse::<f32>().ok());
        match command {
            "windows" => return format!("{} windows, using {}", cx.windows().len(), self.target),
            "use" => {
                self.target = number(0).map_or(0, |index| index as usize);
                return "ok".into();
            }
            _ => {}
        }
        let Some(window) = cx.windows().get(self.target).or(cx.windows().first()).copied() else {
            return "error: no window".into();
        };
        let result = window.update(cx, |_, window: &mut Window, cx: &mut App| -> Result<String, String> {
            let at = || match (number(0), number(1)) {
                (Some(x), Some(y)) => Ok(point(px(x), px(y))),
                _ => Err("expected X Y".to_string()),
            };
            match command {
                "move" => {
                    let position = at()?;
                    let event = MouseMoveEvent { position, pressed_button: self.pressed, modifiers: Modifiers::default() };
                    window.dispatch_event(PlatformInput::MouseMove(event), cx);
                }
                "down" | "up" | "click" => {
                    let position = at()?;
                    if command != "up" {
                        self.pressed = Some(MouseButton::Left);
                        let event = MouseDownEvent {
                            button: MouseButton::Left,
                            position,
                            modifiers: Modifiers::default(),
                            click_count: number(2).map_or(1, |count| count as usize),
                            first_mouse: false,
                        };
                        window.dispatch_event(PlatformInput::MouseDown(event), cx);
                    }
                    if command != "down" {
                        self.pressed = None;
                        let event =
                            MouseUpEvent {
                            button: MouseButton::Left,
                            position,
                            modifiers: Modifiers::default(),
                            click_count: number(2).map_or(1, |count| count as usize),
                        };
                        window.dispatch_event(PlatformInput::MouseUp(event), cx);
                    }
                }
                // A right click (no drag state: Swing opens popups on press).
                "rclick" => {
                    let position = at()?;
                    let modifiers = Modifiers::default();
                    let down = MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false };
                    window.dispatch_event(PlatformInput::MouseDown(down), cx);
                    let up = MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 };
                    window.dispatch_event(PlatformInput::MouseUp(up), cx);
                }
                "scroll" => {
                    let position = at()?;
                    let (dx, dy) = (number(2).unwrap_or(0.), number(3).unwrap_or(0.));
                    let event = ScrollEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
                        modifiers: Modifiers::default(),
                        touch_phase: TouchPhase::Moved,
                        source: ScrollSource::Pointer,
                    };
                    window.dispatch_event(PlatformInput::Scroll(event), cx);
                }
                "key" => {
                    let source: &'static str = Box::leak(args.join(" ").into_boxed_str());
                    let keystroke = Keystroke::parse(source).map_err(|error| error.to_string())?;
                    // As the platform delivers it: bindings first, then text input.
                    window.dispatch_keystroke(keystroke, cx);
                }
                "type" => {
                    let text = line.split_once(' ').map_or("", |(_, text)| text).to_owned();
                    for ch in text.chars() {
                        let key = ch.to_string();
                        let keystroke = Keystroke { modifiers: Modifiers::default(), key: key.clone(), key_char: Some(key) };
                        window.dispatch_keystroke(keystroke, cx);
                        window.draw(cx).clear(cx);
                    }
                }
                "group" => {
                    // group ID: the action group's entries as popup menus get them, separated by " | ".
                    fn list(entries: &[jolt_ui::popup_menu::MenuEntry], depth: usize, out: &mut Vec<String>) {
                        for entry in entries {
                            match entry {
                                jolt_ui::popup_menu::MenuEntry::Separator => out.push(format!("{}----", "  ".repeat(depth))),
                                jolt_ui::popup_menu::MenuEntry::Item(item) => {
                                    let shortcut = item.shortcut.as_ref().map(|s| format!(" [{s}]")).unwrap_or_default();
                                    out.push(format!("{}{}: {}{}", "  ".repeat(depth), item.id, item.text, shortcut));
                                    if let Some(children) = &item.submenu {
                                        list(children, depth + 1, out);
                                    }
                                }
                            }
                        }
                    }
                    let id = args.first().ok_or("expected ID")?;
                    let mut out = Vec::new();
                    list(&jolt_ui::popup_menu::ActionGroups::entries(id, cx), 0, &mut out);
                    return Ok(out.join(" | "));
                }
                "perform" => {
                    // perform ID: runs an IntelliJ action id as a shortcut or menu would, from the focused element.
                    let id = args.first().ok_or("expected ID")?;
                    window.dispatch_action(Box::new(jolt_ui::PerformAction { id: (*id).to_owned().into() }), cx);
                }
                "capture" => {
                    let path = args.first().ok_or("expected PATH")?;
                    // The display link stops while the screen is locked: draw the frame here, twice,
                    // as a layout measured while drawing settles on the frame after.
                    for _ in 0..2 {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    }
                    let image = window.render_to_image().map_err(|error| error.to_string())?;
                    image.save(path).map_err(|error| error.to_string())?;
                    return Ok(format!("{}x{}", image.width(), image.height()));
                }
                "resize" => {
                    let (Some(width), Some(height)) = (number(0), number(1)) else {
                        return Err("expected WIDTH HEIGHT".into());
                    };
                    window.resize(gpui::size(px(width), px(height)));
                }
                "size" => {
                    let size = window.viewport_size();
                    return Ok(format!("{}x{}", f32::from(size.width), f32::from(size.height)));
                }
                // textwidth TEXT: TEXT's width in the UI font as Java's integer metrics give it,
                // with each character's rounded advance.
                "textwidth" => {
                    let text = line.split_once(' ').map_or("", |(_, text)| text).to_owned();
                    let theme = jolt_ui::ActiveTheme::theme(cx);
                    let font = jolt_ui::fonts::ui_font(&theme.ui_font_family);
                    let size = theme.ui_font_size;
                    let width = jolt_ui::text_metrics::java_string_width(&text, &font, size, window);
                    let chars: Vec<String> = text
                        .chars()
                        .map(|ch| format!("U+{:04X}={}", ch as u32, f32::from(jolt_ui::text_metrics::java_string_width(&ch.to_string(), &font, size, window))))
                        .collect();
                    return Ok(format!("width={} {}", f32::from(width), chars.join(" ")));
                }
                // Brings the application and this window to the front, so that it draws as active.
                "activate" => {
                    cx.activate(true);
                    window.activate_window();
                }
                _ => return Err(format!("unknown command {command}")),
            }
            // Draw as the platform would on its next frame, so hit testing for the next event and
            // captures see the result even when no frames are presented.
            window.refresh();
            window.draw(cx).clear(cx);
            Ok("ok".into())
        });
        match result {
            Ok(Ok(answer)) => answer,
            Ok(Err(error)) => format!("error: {error}"),
            Err(error) => format!("error: {error}"),
        }
    }
}
