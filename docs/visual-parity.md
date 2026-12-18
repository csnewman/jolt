# Visual parity checks

Use a dedicated, source-built Community project frame with the local
[inspection port](architecture.md#testing-the-ui). The runner opens this checkout's
`LICENSE` in that frame and changes focus, selection and hover. It leaves the file open
and resets the inspection target to `use frame`. Use the port's `windows` command to
find the project index. Never use a paid build as a reference.

The editor suite expects the Islands dark theme, a single editor group with the
fixture as its first tab, Project visible on the left, and room for the popup.
Keep the frame, tool window layout and system scrollbar settings consistent across
runs. The tested Community frame was 1362 × 1005 at one image pixel per point.
Jolt starts separately with a temporary home and socket, and resizes to match.
The runner never sends input to the development instance.

## Capture and replay

From the repository root, set `IJ_INSPECT_SOCKET` to the reference socket and
replace frame 0 with the desired index. Use a fresh output directory without spaces
on each invocation. Keep reports local since full frames can contain project data.

```sh
cargo build -p jolt --features debug-port
python3 -m venv target/parity-env
target/parity-env/bin/pip install 'Pillow>=10'
target/parity-env/bin/python -m unittest discover scripts/parity
target/parity-env/bin/python scripts/parity/run.py \
  --ij "$IJ_INSPECT_SOCKET" --frame 0 --output target/parity/baseline

# After rebuilding the debug binary, compare both apps against the saved run.
target/parity-env/bin/python scripts/parity/run.py \
  --ij "$IJ_INSPECT_SOCKET" --frame 0 --output target/parity/replay \
  --baseline target/parity/baseline --budget 40
open target/parity/replay/index.html
```

The baseline is an immutable input to the replay. Review a new run before using
it as a replacement. The default budget is zero. The example allows for a blinking
caret, which changed 36 pixels in one replay. This tolerance applies to every
static crop. Use `--threshold 0 --budget 0` for strict comparisons.

## Read the report

- Each strip shows Community, Jolt and four times the absolute channel difference
  at native resolution. The metrics use the original RGB values. MAE is the mean
  absolute channel error. A pixel counts against the budget if any channel changes
  by more than `--threshold` (default 10).
- The suite finds the first-line selection in each frame to align editor crops.
  `run.json` records both origins and the popup rectangle. Origin changes across
  runs fail the check. Use `frame-*.png` to inspect surrounding layout. These
  coordinates are only for verification and must never supply product constants.
- Community uses GPU `vcapture` throughout. The runner matches the heavyweight
  popup's screen bounds to a native window and captures it separately. Jolt draws
  the menu in its frame. Its comparison covers the reference menu extent, so
  check the full frame for overflow. Action visibility can depend on the popup
  invocation context and installed plugins.
- With a baseline, links show before, after and difference for each app separately.
  `results.json` lists failures. Static drift over budget in either app or a moved
  origin returns a nonzero status. Cross-app differences remain visible even when
  both apps match their respective baselines. Incompatible fixtures, sizes or
  suites abort the comparison.
- Scrollbar hover and exit are sampled concurrently on independent clocks.
  Each interval runs from sending the capture request until its reply, relative
  to dispatching that phase's pointer event. The table compares each sample to
  the same app at rest. Timed samples are excluded from the static failure budget.
  Jolt's `capture PATH X Y WIDTH HEIGHT` crops before PNG encoding. Both ports
  redraw on demand and can perturb animation scheduling. The report cannot
  establish display refresh rates, dropped frames or exact presentation times.
