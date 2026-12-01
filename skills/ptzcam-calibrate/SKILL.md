---
name: ptzcam-calibrate
description: >
  Determine and record which control and sign produce each logical direction
  (up, down, left, right, zoom_in, zoom_out) on a PTZ camera, in the
  calibration file that ptzcam-move-dir uses. Use when a camera moves the
  wrong way, when an axis is swapped or inverted, or when setting up a camera
  for the first time.
argument-hint: "[--control pan|tilt|zoom] [--direction 1|-1]"
when-to-use: calibrate camera, camera axis wrong, up pans, directions swapped, inverted axis, camera calibration, ptzcam-calibrate, ptzcam_calibrate_probe, ptzcam_move_dir, ptzcam-mcp ptzcam-calibrate-probe
user-invocable: true
---

# ptzcam-calibrate

`bin/ptzcam-mcp ptzcam-calibrate-probe` moves one control, reports the
position, and returns to origin. Compare what moved with what was commanded to
learn the axis mapping, then write it to the calibration file that
`ptzcam-move-dir` reads.

Probe over VISCA by default: it is the transport that actually moves the
reference camera and it reads the position back from the camera's own inquiry.
`--transport v4l2` exists for cameras whose UVC controls do move the lens.

## Prerequisites

```bash
bin/ptzcam-mcp ptzcam-status
```

Require exit 0 and a `visca_position` object. If `visca_position` carries an
`error` key, fix the serial link first. The operator must be watching the
camera, or a captured frame must be compared before and after, because the
answer is physical direction.

## Probe every control

```bash
bin/ptzcam-mcp ptzcam-calibrate-probe --control pan  --direction 1  --amount 100
bin/ptzcam-mcp ptzcam-calibrate-probe --control pan  --direction -1 --amount 100
bin/ptzcam-mcp ptzcam-calibrate-probe --control tilt --direction 1  --amount 100
bin/ptzcam-mcp ptzcam-calibrate-probe --control tilt --direction -1 --amount 100
bin/ptzcam-mcp ptzcam-calibrate-probe --control zoom --direction 1  --amount 50
bin/ptzcam-mcp ptzcam-calibrate-probe --control zoom --direction -1 --amount 50
```

`--direction -1` needs `allow_hyphen_values`, which the CLI sets; pass it
exactly as written. `--amount` is in V4L2 device units and is scaled to the
camera's own units over VISCA. Increase it if the movement is hard to see.
Add `--speed 1..=24` to change the pan/tilt speed.

Each call prints `start`, `target`, `moved_to` and `returned_to`, and always
returns to origin, so the camera stays put between probes.

When the binary is unavailable, call the same tool through `mcp-call`:

```bash
mcp-call ptzcam-mcp ptzcam_calibrate_probe '{"control":"pan","direction":1}'
```

## Procedure

1. Run `bin/ptzcam-mcp ptzcam-status` and require `visca_position` without an
   `error` key.
2. Run one probe from the block above.
3. Compare `moved_to` with `start` and require the probed axis to differ; a
   probe that reports no change means the move did not reach the lens. Switch
   to `--transport v4l2` only if the camera has no working VISCA path.
4. Ask the operator which physical way the camera moved, or compare frames
   captured before and after with ffmpeg.
5. Record the control and the sign that produced each physical direction.
6. Repeat for all six probes.
7. Write the calibration file in the format below.
8. Verify each direction with `ptzcam-move-dir` and require the camera to move
   the expected way.

## Reading a probe result

| Probe | Reported axis moves | Physical result means |
| --- | --- | --- |
| `--control pan --direction 1` | `moved_to.pan` above `start.pan` | pan + goes that way |
| `--control pan --direction -1` | `moved_to.pan` below `start.pan` | pan - goes that way |
| `--control tilt --direction 1` | `moved_to.tilt` above `start.tilt` | tilt + goes that way |
| `--control tilt --direction -1` | `moved_to.tilt` below `start.tilt` | tilt - goes that way |
| `--control zoom --direction 1` | `moved_to.zoom` above `start.zoom` | zoom + zooms in or out |
| `--control zoom --direction -1` | `moved_to.zoom` below `start.zoom` | zoom - the other way |

The probe reports what the camera did, not what the command asked for. Trust
`moved_to`, and read the position again if `moved_to` looks mid-travel.

## Calibration file

Path: `~/.config/ptzcam-mcp/calibration.json`, overridable with
`PTZCAM_CALIBRATION` or `--calibration`.

```json
{
  "up":       { "control": "tilt", "sign": 1 },
  "down":     { "control": "tilt", "sign": -1 },
  "left":     { "control": "pan",  "sign": -1 },
  "right":    { "control": "pan",  "sign": 1 },
  "zoom_in":  { "control": "zoom", "sign": 1 },
  "zoom_out": { "control": "zoom", "sign": -1 }
}
```

`control` is `pan`, `tilt` or `zoom`; `sign` is `1` or `-1`. One entry per
logical direction: the control and sign whose increase moves that way.

## Verify

```bash
bin/ptzcam-mcp ptzcam-move-dir --direction up    --amount 2000
bin/ptzcam-mcp ptzcam-move-dir --direction down  --amount 2000
bin/ptzcam-mcp ptzcam-move-dir --direction left  --amount 2000
bin/ptzcam-mcp ptzcam-move-dir --direction right --amount 2000
bin/ptzcam-mcp ptzcam-move-dir --direction zoom_in  --amount 200
bin/ptzcam-mcp ptzcam-move-dir --direction zoom_out --amount 200
```

Require exit 0 and a `position` object whose moved axis changed in the
expected direction. A missing or uncalibrated direction returns a top-level
`error`.

## Failure handling

| Output | Meaning | Next action |
| --- | --- | --- |
| `read calibration <path>: No such file or directory` | no file at the default or `--calibration` path | write the file in the format above |
| `direction '<name>' is not calibrated; run the ptzcam-calibrate procedure` | the file lacks that entry | add the entry |
| `calibration for '<direction>' has unknown control '<name>'` | an entry names a control outside pan, tilt, zoom | fix the entry |
| `expected ident at line N column M` | the file is not valid JSON | rewrite it as the object above |
| `open serial port <path>` | no access to the VISCA port | confirm `id -nG` lists `dialout`, re-login after adding the group |
| `no VISCA reply within timeout` | wrong port or baud, camera asleep | retry once, then check power and `PTZCAM_SERIAL_BAUD` |
| probe reports `moved_to` equal to `start`, or the pan probe moves nothing | the move did not reach the lens | the reference camera only pans over VISCA: drop `--transport v4l2` and rerun. On a camera whose V4L2 pan never moves the image, calibrating pan over VISCA is the only correct route |
| probe exits 0 but the reported `zoom` looks mid-travel | the zoom inquiry raced the motor | read `bin/ptzcam-mcp ptzcam-visca-inquiry --kind zoom` again; a repeated value is settled |

## Rules

- Ask the operator, or compare frames. Never infer the mapping from the
  command alone; a wrong mapping makes every later move wrong.
- Trust `moved_to` over `target`; the camera reports the measured position.
- Keep `--amount` small enough that the movement is visible and reversible.
- Re-probe after any change to the camera's mounting or orientation.
- After writing the file, verify with `ptzcam-move-dir`, not by reading the
  file back.

## Routing

- Moving, zooming, focusing, presets, position read-out: the ptzcam-mcp skill.
- One-shot MCP calls without a native CLI: the mcp-call skill.
