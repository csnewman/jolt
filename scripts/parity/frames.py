"""Trace render work independently of the paired screenshot pass."""

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from decimal import Decimal
import json
import os
from pathlib import Path
import subprocess
import time


def command(*args):
    return subprocess.check_output(args, text=True, timeout=30)


def parse_recording(recording):
    # The no-argument entry point calls a Map overload. Counting both doubles
    # the number of paint passes. Count only the component UI paint overload too.
    methods = {
        **{(f"com/intellij/util/ui/ButtonlessScrollBarUI${n}", "paintNow", "(III)V"): "tick"
           for n in (10, 11, 12)},
        ("javax/swing/RepaintManager", "paintDirtyRegions", "()V"): "repaint",
        ("com/intellij/util/ui/ButtonlessScrollBarUI", "paintThumb",
         "(Ljava/awt/Graphics;Ljavax/swing/JComponent;Ljava/awt/Rectangle;)V"): "scrollbar",
        ("com/intellij/internal/JoltInspectionPortKt", "handle",
         "(Ljava/lang/String;)Ljava/lang/String;"): "port",
    }
    events = []
    for event in recording["recording"]["events"]:
        v = event["values"]
        method = v["method"]
        kind = methods.get((method["type"]["name"], method["name"], method["descriptor"]))
        if kind:
            start = datetime.fromisoformat(v["startTime"].replace("Z", "+00:00"))
            duration = int(Decimal(v["duration"][2:-1]) * 1_000_000)
            events.append((start, duration, kind))
    events.sort()
    markers = [t for t, _, kind in events if kind == "port"]
    if len(markers) != 3:
        raise ValueError(f"expected two pointer commands and an end marker, got {len(markers)} commands")
    first, leave, end = markers

    def us(t):
        return round((t-first).total_seconds()*1_000_000)

    return dict(moves=[0, us(leave)], duration_us=us(end),
                events=[dict(kind=kind, start=us(t), end=us(t)+duration)
                        for t, duration, kind in events if first <= t < end and kind != "port"])


def jbr_tools(pid, address):
    # Only profile the process that owns this specific inspection socket.
    sockets = command("lsof", "-a", "-p", str(pid), "-U", "-Fn").splitlines()
    if not any(s.startswith("n/") and Path(s[1:]).resolve() == Path(address).resolve() for s in sockets):
        raise ValueError("reference PID does not own the inspection socket")
    executable = Path(command("ps", "-p", str(pid), "-o", "comm=").strip())
    return executable.parents[1] / "jbr/Contents/Home/bin"


def record(ij, jo, pid, address, folder, anchors, width, height):
    tools = jbr_tools(pid, address)
    name = f"name=JoltParity{os.getpid()}"
    path = folder / "community.jfr"
    filters = ("com.intellij.util.ui.ButtonlessScrollBarUI$10::paintNow;"
               "com.intellij.util.ui.ButtonlessScrollBarUI$11::paintNow;"
               "com.intellij.util.ui.ButtonlessScrollBarUI$12::paintNow;"
               "javax.swing.RepaintManager::paintDirtyRegions;"
               "com.intellij.util.ui.ButtonlessScrollBarUI::paintThumb;"
               "com.intellij.internal.JoltInspectionPortKt::handle")

    def jcmd(action, *args):
        return command(tools/"jcmd", str(pid), action, name, *args)

    def exercise(port):
        point = f"{width-47} {anchors[port.side][1]+44}"
        move = "hover" if port is ij else "move"
        port(f"{move} {point}")
        time.sleep(.75)
        port(f"{move} {width//2} {height//4}")
        time.sleep(1.35)

    def community():
        exercise(ij)
        ij("size")  # last timestamp in the same JVM clock as the two hovers

    def jolt(offscreen=False):
        jo("trace-start offscreen" if offscreen else "trace-start")
        try:
            exercise(jo)
        finally:
            trace = json.loads(jo("trace-stop"))
        if len(trace["moves"]) != 2:
            raise ValueError("missing Jolt pointer events")
        return trace

    # Only this short, named recording is stopped. A timeout bounds its
    # lifetime if the runner is killed before the finally block.
    reply = jcmd("JFR.start", "settings=none", "duration=30s", "+jdk.MethodTrace#enabled=true",
                 "+jdk.MethodTrace#filter="+filters, "+jdk.MethodTrace#stackTrace=false")
    if "Started recording" not in reply:
        raise RuntimeError(reply)
    try:
        with ThreadPoolExecutor(2) as pool:
            reference = pool.submit(community)
            native = jolt()
            reference.result()
    finally:
        reply = jcmd("JFR.stop", "filename="+str(path))
    if not path.exists():
        raise RuntimeError(reply)
    raw = command(tools/"jfr", "print", "--json", "--events", "jdk.MethodTrace", path)
    traces = {"ij": parse_recording(json.loads(raw)), "jolt": native}
    if not any(e["kind"] == "present" for e in native["events"]):
        traces["offscreen"] = jolt(True)
    (folder/"frames.json").write_text(json.dumps(traces, indent=2))
    return traces


def timeline(traces):
    if not traces:
        return ""
    parts = ['<h2>Render trace</h2><p>Each row starts at its own pointer event. '
             'Hover a bar for the interval. Swing counts cover the whole JVM. '
             'Jolt draws include debug input handling. Submissions can be absent when occluded. '
             '<a href="frames.json">Trace data</a></p>']
    rows = [("ij", "tick", "Swing animator steps"), ("ij", "repaint", "Swing repaint passes"), ("ij", "scrollbar", "Swing scrollbar paints"),
            ("jolt", "tick", "Jolt scrollbar steps"), ("jolt", "draw", "Jolt draws"), ("jolt", "present", "Jolt submissions")]
    if "offscreen" in traces:
        rows.append(("offscreen", "tick", "Jolt offscreen steps"))
        rows.append(("offscreen", "draw", "Jolt offscreen draws"))
    for phase, label in enumerate(("Pointer entered", "Pointer left")):
        parts.append(f'<h3>{label}</h3><svg width="1040" height="{len(rows)*30+30}">')
        for ms in range(0, 1501, 250):
            x = 225 + ms/2
            parts.append(f'<path stroke="#414246" d="M{x} 20v{len(rows)*30}"/>'
                         f'<text fill="#aaa" x="{x}" y="14">{ms} ms</text>')
        for i, (side, kind, title) in enumerate(rows):
            trace = traces[side]
            start, end = (trace["moves"]+[trace["duration_us"]])[phase:phase+2]
            y = 26+i*30
            color = "#92bafe" if side == "ij" else "#51d1ad"
            events = [e for e in trace["events"] if e["kind"] == kind and start <= e["start"] < end]
            parts.append(f'<text fill="#ddd" x="0" y="{y+13}">{title} ({len(events)})</text>')
            for event in events:
                a, b = [(event[k]-start)/1000 for k in ("start", "end")]
                parts.append(f'<rect x="{225+a/2}" y="{y}" width="{max(1,(b-a)/2)}" height="17" '
                             f'fill="{color}"><title>{a:.3f}–{b:.3f} ms</title></rect>')
        parts.append("</svg>")
    for side, trace in traces.items():
        if trace.get("lost"):
            parts.append(f'<p>Incomplete {side} journal, {trace["lost"]} entries lost.</p>')
    return "".join(parts)
