import unittest

from frames import parse_recording, timeline


def event(at, method="handle", descriptor="(Ljava/lang/String;)Ljava/lang/String;",
          owner="com/intellij/internal/JoltInspectionPortKt"):
    return {"values": {"method": {"name": method, "type": {"name": owner}, "descriptor": descriptor},
                       "duration": "PT0.000021375S",
                       "startTime": f"2026-12-19T08:00:00.{at:06d}000Z"}}


class FrameTests(unittest.TestCase):
    def test_filter_overloads_and_sort_in_jvm_clock(self):
        events = [
            event(10), event(120), event(260),
            event(300, "paintNow", "(III)V", "com/intellij/util/ui/ButtonlessScrollBarUI$10"),
            event(132, "paintNow", "(III)V", "com/intellij/util/ui/ButtonlessScrollBarUI$10"),
            event(25, "paintDirtyRegions", "(Ljava/util/Map;)V", "javax/swing/RepaintManager"),
            event(20, "paintDirtyRegions", "()V", "javax/swing/RepaintManager"),
        ]
        trace = parse_recording({"recording": {"events": events}})
        self.assertEqual(trace["moves"], [0, 110])
        self.assertEqual(trace["duration_us"], 250)
        self.assertEqual(trace["events"], [
            dict(kind="repaint", start=10, end=31),
            dict(kind="tick", start=122, end=143),
        ])

    def test_reject_ambiguous_input(self):
        for markers in (2, 4):
            with self.assertRaises(ValueError):
                parse_recording({"recording": {"events": [event(i) for i in range(markers)]}})

    def test_no_submission_is_distinct_from_offscreen_draw(self):
        trace = dict(moves=[10, 50], duration_us=100, events=[])
        offscreen = dict(trace, lost=1, events=[dict(kind="draw", start=60, end=83)])
        chart = timeline(dict(ij=trace, jolt=trace, offscreen=offscreen))
        self.assertIn("Jolt submissions (0)", chart)
        self.assertIn("Jolt offscreen draws (1)", chart)
        self.assertIn("Incomplete offscreen", chart)
