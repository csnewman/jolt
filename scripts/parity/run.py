"""Capture the editor suite using a Community frame and a disposable Jolt instance."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import statistics
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageChops

from frames import record
from report import crop, difference, read, report

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "LICENSE"
SAMPLES = {
    "enter": (0, 100, 175, 250, 350, 500),
    "leave": (0, 150, 300, 375, 450, 525, 600, 800, 1050, 1250),
}


class Port:
    def __init__(self, address, side, folder):
        self.side = side
        self.folder = folder
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(30)
        self.sock.connect(str(address))
        self.file = self.sock.makefile("rb")

    def close(self):
        self.file.close()
        self.sock.close()

    def __call__(self, command):
        if "\n" in command or "\r" in command:
            raise ValueError("multiline port command")
        self.sock.sendall((command+"\n").encode())
        answer = self.file.readline().decode().strip()
        if not answer or answer.lower().startswith("error"):
            raise RuntimeError(f"{self.side} {command} failed ({answer or 'disconnected'})")
        return answer

    def capture(self, name, rect=None):
        path = self.folder / f"{name}-{self.side}.png"
        args = str(path)
        if rect is not None and self.side == "jolt":
            args += " " + " ".join(map(str, rect))
        self(("vcapture " if self.side == "ij" else "capture ") + args)
        return path

    def action(self, name):
        self(("action " if self.side == "ij" else "perform ") + name)


def selection_origin(focus, selected):
    # Calibration only. Find the dominant changed fill on line one, ignoring
    # the blinking caret and antialiased glyphs. Never resample either frame.
    if focus.size != selected.size:
        raise ValueError("frame changed size during capture")
    delta = ImageChops.difference(focus, selected)
    mask = delta.convert("L").point(lambda d: 255 if d else 0)
    colors = selected.copy()
    colors.putalpha(mask)
    counts = colors.getcolors(maxcolors=1 << 20)
    area, fill = max(((n, c) for n, c in counts if c[3]), default=(0, None))
    if area < 1000:
        raise ValueError("no first-line selection found, check LICENSE and editor focus")
    # Find the bounds of this fill. Short gaps in text are OK.
    x0, y0, x1, y1 = mask.getbbox()
    region = colors.crop((x0, y0, x1, y1))
    match = ImageChops.difference(region, Image.new("RGBA", region.size, fill))
    channels = match.split()
    pixels = channels[0]
    for channel in channels[1:]:
        pixels = ImageChops.lighter(pixels, channel)
    left, top, right, bottom = pixels.point(lambda d: 0 if d else 255).getbbox()
    if right-left < 100 or bottom-top > 60:
        raise ValueError("ambiguous selection, close overlays or use an isolated frame")
    return x0+left, y0+top


def popup_window(windows, frame, popups):
    # Menu coordinates are screen-relative. Match the actual popup, never
    # assume the last native window belongs to the editor.
    pattern = r"(\d+) (\w+) '.*?' (-?\d+),(-?\d+) (\d+)x(\d+)$"
    records = {}
    for item in windows.split(" | "):
        m = re.fullmatch(pattern, item)
        if m:
            index, kind, *bounds = m.groups()
            records[int(index)] = kind, list(map(int, bounds))
    x, y, w, h = map(int, re.findall(r"-?\d+", popups.split(" | ")[0]))
    matches = [i for i, (kind, b) in records.items()
               if kind == "HeavyWeightWindow" and b == [x, y, w, h]]
    if len(matches) != 1:
        raise ValueError(f"expected one heavyweight popup at {popups}, got {windows}")
    fx, fy = records[frame][1][:2]
    return matches[0], (x-fx, y-fy, w, h)


def frame_regions(image):
    # Test windows keep the project dock width fixed. Compare each group
    # relative to the edge it follows, excluding editor carets and hover fades.
    w, h = image.size
    return {
        "project": crop(image, (0, 0, 320, 40)),
        "project-panel": crop(image, (0, 42, 350, 150)),
        "tabs": crop(image, (400, 42, 220, 40)),
        "actions": crop(image, (w-265, 0, 265, 40)),
        "breadcrumbs": crop(image, (0, h-25, 340, 25)),
        "status": crop(image, (w-245, h-25, 245, 25)),
    }


def resize_check(jo, folder, threshold):
    """Check the Git Log's nested dividers before a second draw can correct them."""
    def resize(w, h):
        jo(f"resize {w} {h}")
        for _ in range(100):
            if jo("size") == f"{w}x{h}":
                return
            time.sleep(.01)
        raise RuntimeError(f"window did not reach {w}x{h}")

    resize(1440, 900)
    jo("perform ActivateVersionControlToolWindow")
    time.sleep(1)
    # bounds_changed reads the native mouse location. Keep the Project header
    # active so its actions stay visible even if the pointer leaves the pane.
    jo("perform ActivateProjectToolWindow")
    time.sleep(.25)
    jo("trace-start offscreen")
    try:
        for i in range(10):
            jo(f"resize {1440-i*20} {900-i*10}")
            time.sleep(.04)
        time.sleep(.3)
    finally:
        trace = json.loads(jo("trace-stop"))
    (folder/"resize-trace.json").write_text(json.dumps(trace, indent=2))
    durations = [e["end"]-e["start"] for e in trace["events"] if e["kind"] == "draw"]
    if not durations or trace["lost"]:
        raise RuntimeError("incomplete resize trace")
    result = {"median_draw_ms": statistics.median(durations)/1000, "draws": len(durations)}
    # Both a one-point change and a large shrink can expose unstable positioning.
    reference = None
    result["edges"] = {}
    for name, w, h in (("grow", 1470, 1000), ("step", 1469, 999), ("shrink", 1100, 760)):
        resize(w, h)
        if sys.platform == "darwin":
            layer = json.loads(jo("layer"))
            result.setdefault("layers", {})[name] = layer
            if (layer["width"], layer["height"]) != (w, h) or layer["gravity"] != "topLeft":
                raise RuntimeError(f"unexpected backing layer at {w}x{h}: {layer}")
        first, settled = [folder/f"{name}-{stage}.png" for stage in ("first", "settled")]
        jo(f"capture-once {first}")
        jo(f"capture {settled}")
        initial, final = read(first), read(settled)
        region = (50, h-280, w-100, 240)
        stats, strip = difference(crop(initial, region), crop(final, region), threshold)
        strip.save(folder/f"{name}.png")
        result[name] = stats
        if reference is None:
            reference = frame_regions(final)
        for part, current in frame_regions(initial).items():
            stats, strip = difference(reference[part], current, threshold)
            key = f"{name}-{part}"
            strip.save(folder/f"{key}.png")
            result["edges"][key] = stats
    return result


def capture_suite(ij, jo, frame, folder, threshold, args):
    width, height = map(int, ij("size").split("x"))
    jo(f"resize {width} {height}")
    ij(f"openin {FIXTURE}")
    ij("fakeactive")
    jo("fakeactive")
    time.sleep(.7)
    if ij("size") != jo("size"):
        raise ValueError("window sizes differ")
    # The sample point is an input in the editor, not a ported layout value.
    ij(f"fakefocus {width//2} {height//4}")
    anchors = {}
    components = []
    ports = (ij, jo)

    def save(name, port, image, rect):
        if name not in components:
            components.append(name)
        crop(image, rect).save(folder / f"{name}-{port.side}.png")

    for port in ports:
        port("hover -1 -1" if port is ij else f"move {width//2} {height//4}")
        port.action("EditorTextStart")
    time.sleep(1.3)
    for port in ports:
        focus = read(port.capture("frame-focus"))
        if focus.size != (width, height):
            raise ValueError("expected 1:1 window coordinates, check display scaling")
        port.action("EditorLineEndWithSelection")
        time.sleep(.18)
        selected = read(port.capture("frame-selection"))
        x, y = selection_origin(focus, selected)
        anchors[port.side] = [x, y]
        save("editor-focus", port, focus, (x-70, y, 640, 176))
        save("tab-focus", port, focus, (x-70, y-40, 200, 40))
        save("selection", port, selected, (x-70, y, 640, 66))
        header = (x-280, y-40, 200, 40)
        save("project-rest", port, focus, header)
        port(("hover" if port is ij else "move") + f" {x-268} {y-20}")
        time.sleep(.35)
        hover = read(port.capture("frame-hover"))
        save("project-hover", port, hover, header)
        if not ImageChops.difference(crop(focus, header),
                                    crop(hover, header)).getbbox():
            raise ValueError(f"{port.side} Project header did not react to hover")
        port("hover -1 -1" if port is ij else f"move {width//2} {height//4}")

    x, y = anchors["ij"]
    u, v = anchors["jolt"]
    try:
        ij(f"popup EditorPopupMenu {x+100} {y+10}")
        jo(f"rclick {u+100} {v+10}")
        time.sleep(.4)
        index, rect = popup_window(ij("windows"), frame, ij("popups"))
        ij(f"use {index}")
        menu = read(ij.capture("frame-popup"))
        a, b, w, h = rect
        anchors["popup"] = list(rect)
        save("popup", ij, menu, (0, 0, w, h))
        popup = read(jo.capture("frame-popup"))
        save("popup", jo, popup, (u+a-x, v+b-y, w, h))
    finally:
        ij("popupclose")
        ij(f"use {frame}")
        jo("key escape")

    for port in ports:
        port.action("EditorTextStart")
    time.sleep(1.5)

    if args.ij_pid:
        record(ij, jo, args.ij_pid, args.ij, folder, anchors, width, height)
        time.sleep(1.5)

    def sample(port):
        # Each port has its own clock relative to dispatch. Include the full
        # request/response interval, not a guessed GPU presentation timestamp.
        rect = (width-60, anchors[port.side][1]+26, 20, 145)
        rest = crop(read(port.capture("frame-rest")), rect)
        rest.save(folder / f"scroll-rest-{port.side}.png")
        frames = []
        for phase, offsets in SAMPLES.items():
            point = (width-47, rect[1]+18) if phase == "enter" else (width//2, height//4)
            start = time.monotonic()
            port(("hover" if port is ij else "move") + f" {point[0]} {point[1]}")
            for ms in offsets:
                time.sleep(max(0, start+ms/1000-time.monotonic()))
                before = time.monotonic()
                name = f"{phase}-{ms}"
                path = port.capture("frame-"+name, rect)
                after = time.monotonic()
                image = read(path)
                if port is ij:
                    image = crop(image, rect)
                image.save(folder / f"{name}-{port.side}.png")
                stats, _ = difference(rest, image, threshold)
                frames.append(dict(start=round(1000*(before-start)), end=round(1000*(after-start)),
                                   changed=stats["over"], mae=stats["mae"]))
            time.sleep(.25)
        return frames

    with ThreadPoolExecutor(2) as pool:
        left, right = pool.map(sample, ports)
    components.append("scroll-rest")
    timing = []
    names = [f"{phase}-{ms}" for phase, offsets in SAMPLES.items() for ms in offsets]
    for name, first, second in zip(names, left, right):
        components.append(name)
        timing.append(dict(name=name, ij=first, jolt=second))
    return dict(suite=2, fixture=hashlib.sha256(FIXTURE.read_bytes()).hexdigest(),
                size=[width, height], anchors=anchors, components=components, timing=timing)


def run(args):
    # Isolate the socket, workspace state and preferences from the developer's app.
    with tempfile.TemporaryDirectory(prefix="parity-", dir="/tmp") as home:
        address = Path(home) / "j.sock"
        env = dict(os.environ, HOME=home, JOLT_BACKGROUND="1", JOLT_DEBUG_SOCKET=str(address))
        binary = ROOT / "target/debug/jolt"
        ij = Port(args.ij, "ij", args.output)
        try:
            if not re.search(rf"(?:^| \| ){args.frame} IdeFrameImpl ", ij("windows")):
                raise ValueError("choose an open Community project frame")
            ij(f"use {args.frame}")
            with subprocess.Popen([binary, ROOT, FIXTURE], env=env) as child:
                try:
                    for _ in range(200):
                        if address.exists() or child.poll() is not None:
                            break
                        time.sleep(.05)
                    if not address.exists():
                        raise RuntimeError("build jolt with --features debug-port first")
                    jo = Port(address, "jolt", args.output)
                    try:
                        time.sleep(.6)
                        result = capture_suite(ij, jo, args.frame, args.output, args.threshold, args)
                        if args.resize:
                            result["resize"] = resize_check(jo, args.output, args.threshold)
                        return result
                    finally:
                        jo.close()
                finally:
                    child.terminate()
        finally:
            try:
                ij("hover -1 -1")
                ij("use frame")
            finally:
                ij.close()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--ij", required=True, help="Community inspection socket")
    p.add_argument("--resize", action="store_true", help="check dock layout and frame bars during Jolt resizes")
    p.add_argument("--ij-pid", type=int, help="trace render events using the Community process and its bundled JBR 25")
    p.add_argument("--frame", type=int, required=True, help="dedicated Community project frame index")
    p.add_argument("--output", type=Path, required=True, help="new run directory")
    p.add_argument("--baseline", type=Path, help="previous run directory")
    p.add_argument("--threshold", type=int, default=10, help="maximum channel delta ignored by drift check")
    p.add_argument("--budget", type=int, default=0, help="allowed changed pixels per static crop per app")
    args = p.parse_args()
    args.output = args.output.resolve()
    if any(c.isspace() for c in str(args.output)):
        p.error("use an output path without spaces for the Jolt port")
    if args.frame < 0 or not 0 <= args.threshold <= 255 or args.budget < 0:
        p.error("invalid frame, threshold or pixel budget")
    args.output.mkdir(parents=True, exist_ok=False)
    manifest = run(args)
    (args.output / "run.json").write_text(json.dumps(manifest, indent=2))
    failed = report(args.output, manifest, args.threshold, args.baseline, args.budget)
    for failure in failed:
        print(failure, file=sys.stderr)
    return int(bool(failed))


if __name__ == "__main__":
    sys.exit(main())
