//! Record gpui's foreground journal without GPU readbacks. Optional offscreen redraws support a stopped display link.

use std::time::Instant;

use gpui::profiler::journal::{ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry, IntervalBoundary};
use gpui::{App, WindowId};
use serde_json::json;

pub(super) struct Trace {
    pub offscreen: bool,
    collector: ForegroundJournalCollector,
    window: WindowId,
    started: Instant,
    moves: Vec<u64>,
}

impl Trace {
    pub fn start(cx: &App, window: WindowId, offscreen: bool) -> Self {
        Self { offscreen, collector: cx.foreground_journal().collector(), window, moves: Vec::new(), started: Instant::now() }
    }

    pub fn mark_move(&mut self, window: WindowId) {
        if self.window == window && self.moves.len() < 4096 {
            self.moves.push(self.started.elapsed().as_micros() as u64);
        }
    }

    /// The display link can be idle when occluded. Only drive a dirty window or
    /// a scheduled callback, and stop even if a client disconnects mid-trace.
    pub fn draw_pending(&self, cx: &mut App) {
        if self.started.elapsed().as_secs() >= 10 {
            return;
        }
        let state = cx.debug_state();
        let Some(row) = state["windows"].as_array().and_then(|rows| rows.iter().find(|r| r["id"] == self.window.as_u64())) else {
            return;
        };
        let frame = &row["frame"];
        if frame["dirty"] != true && frame["next_frame_callbacks"].as_u64().unwrap_or_default() == 0 {
            return;
        }
        if let Some(handle) = cx.windows().into_iter().find(|h| h.window_id() == self.window) {
            let _ = handle.update(cx, |_, window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
            });
        }
    }

    pub fn finish(mut self) -> String {
        let elapsed = |time: Instant| time.saturating_duration_since(self.started).as_micros() as u64;
        let duration = elapsed(Instant::now());
        let batch = self.collector.collect_unseen();
        let mut events = Vec::new();
        for entry in batch.entries {
            // New scenes have a Presented boundary. gpui records submissions of an existing
            // scene (e.g. GPU-only animations) as Present events without a corresponding draw.
            let event = match entry {
                ForegroundJournalEntry::Event(ForegroundEvent::Draw(d)) if d.window_id == self.window => {
                    json!({"kind":"draw", "start":elapsed(d.draw_start), "end":elapsed(d.draw_end), "invalidations":d.invalidations})
                }
                ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(frame)) if frame.presentation.window_id == self.window => {
                    let p = frame.presentation;
                    json!({"kind":"present", "start":elapsed(p.present_start), "end":elapsed(p.present_end),
                        "draw":elapsed(frame.frame.draw_start)})
                }
                ForegroundJournalEntry::Event(ForegroundEvent::Present(p)) if p.window_id == self.window => {
                    json!({"kind":"present", "start":elapsed(p.present_start), "end":elapsed(p.present_end)})
                }
                ForegroundJournalEntry::Boundary(IntervalBoundary::FrameSkipped(s)) if s.window_id == self.window => {
                    json!({"kind":"skip", "start":elapsed(s.at), "reason":format!("{:?}", s.reason)})
                }
                _ => continue,
            };
            events.push(event);
        }
        json!({"moves":self.moves,"offscreen":self.offscreen,"duration_us":duration, "window":self.window.as_u64(), "lost":batch.lost, "events":events})
            .to_string()
    }
}
