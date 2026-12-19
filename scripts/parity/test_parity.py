import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest

from PIL import Image

from report import crop, difference, report
from run import frame_regions, popup_window, selection_origin


class ParityTests(unittest.TestCase):
    def test_metrics_and_heatmap(self):
        old = Image.new("RGB", (2, 1))
        new = old.copy()
        new.putdata([(10, 0, 0), (0, 11, 255)])
        stats, strip = difference(old, new, 10)
        self.assertEqual(stats, dict(changed=2, over=1, pixels=2, mae=46, bounds=(0, 0, 2, 1)))
        self.assertEqual(strip.size, (6, 1))
        self.assertEqual(strip.getpixel((5, 0)), (0, 44, 255))

    def test_no_silent_rescaling_or_padding(self):
        image = Image.new("RGB", (2, 2))
        with self.assertRaises(ValueError):
            difference(image, image.resize((1, 2)), 0)
        with self.assertRaises(ValueError):
            crop(image, (1, 0, 2, 2))

    def test_frame_regions_follow_their_window_edges(self):
        def sample(w, h):
            image = Image.new("RGB", (w, h))
            for xy in [(120, 18), (120, 57), (450, 55), (w-80, 16), (80, h-10), (w-70, h-10)]:
                image.putpixel(xy, (255, 0, 0))
            return frame_regions(image)

        large, small = sample(1470, 1000), sample(1100, 760)
        self.assertEqual(len(large), 6)
        for key, original in large.items():
            self.assertIsNotNone(original.getbbox())
            self.assertEqual(original, small[key])

    def test_native_popup_on_secondary_display(self):
        windows = ("0 IdeFrameImpl 'repo' -1000,80 800x700 | "
                   "1 HeavyWeightWindow '' -900,130 200x300 | "
                   "2 HeavyWeightWindow '' 50,60 200x300")
        self.assertEqual(popup_window(windows, 0, "-900,130 200x300"),
                         (1, (100, 50, 200, 300)))
        with self.assertRaises(ValueError):
            popup_window(windows, 0, "-901,130 200x300")

    def test_selection_calibration_ignores_unrelated_blink(self):
        focus = Image.new("RGB", (500, 400))
        selected = focus.copy()
        selected.paste("blue", (130, 70, 350, 90))
        selected.paste("white", (450, 240, 451, 260))
        self.assertEqual(selection_origin(focus, selected), (130, 70))
        with self.assertRaises(ValueError):
            selection_origin(focus, focus)

    def test_independent_baselines_and_anchor_drift(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
            baseline, current = Path(tmp)/"old", Path(tmp)/"new"
            manifest = dict(components=["tab"], timing=[], size=[1, 1], suite=1,
                            fixture="test", anchors={"ij": [0, 0], "jolt": [0, 0]})
            for folder in (baseline, current):
                folder.mkdir()
                for side in ("ij", "jolt"):
                    Image.new("RGB", (1, 1)).save(folder/f"tab-{side}.png")
            (baseline/"run.json").write_text(json.dumps(manifest))
            self.assertFalse(report(current, manifest, 0, baseline, 0))
            Image.new("RGB", (1, 1), "red").save(current/"tab-ij.png")
            self.assertEqual(report(current, manifest, 0, baseline, 0), ["tab ij drift 1px"])
            self.assertFalse(report(current, manifest, 0, baseline, 1))
            manifest["anchors"]["jolt"][0] += 1
            self.assertTrue(report(current, manifest, 0, baseline, 1))
            manifest["size"] = [2, 1]
            with self.assertRaises(ValueError):
                report(current, manifest, 0, baseline, 1)
