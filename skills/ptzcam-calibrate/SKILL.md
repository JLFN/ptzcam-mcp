---
name: ptzcam-calibrate
description: >
  Calibrate a PTZ camera's axis mapping so logical directions (up, down,
  left, right, zoom in/out) map to the correct controls and signs. Use when
  a camera moves the wrong way — for example "up" pans, or left/right are
  swapped — and when setting up a new camera for the first time.
argument-hint: "run the guided calibration procedure"
when-to-use: calibrate camera, camera axis wrong, up pans, directions swapped, inverted axis, camera calibration, ptzcam-calibrate, ptzcam_calibrate_probe, ptzcam_move_dir
user-invocable: true
---

# ptzcam-calibrate — axis calibration for PTZ cameras

Cheap PTZ cameras do not always honor the standard V4L2 axis convention
(pan + = right, tilt + = up): axes can be swapped or signs inverted, so a
"tilt up" command can pan the camera. This procedure determines the real
mapping by probing each control and asking the user to confirm the physical
movement, then records it in a calibration file that `ptzcam-move-dir`
uses.

## Prerequisites

- The ptzcam-mcp server is running and `ptzcam-status` reports the camera.
- The user can see the camera and will watch it during the probes.
- The camera should start near center (run `ptzcam-v4l2-move` with
  pan=0, tilt=0, zoom=5 first if needed).

## Calibration file

Path: `~/.config/ptzcam-mcp/calibration.json` (override with
`PTZCAM_CALIBRATION`). Format:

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

`control` is pan, tilt or zoom; `sign` is +1 or -1. The entries describe
which control value change produces each physical direction.

## Procedure

For each probe below:

1. Call `ptzcam-calibrate-probe` with the control and direction, a visible
   amount (pan/tilt 100000, zoom 100 is a good default; increase if the
   move is hard to see).
2. Ask the user: which physical way did the camera move? (up / down /
   left / right, or in / out for zoom).
3. Record the answer: the control and the sign that produced that
   direction. The probe always returns to its starting position, so the
   camera stays put between probes.

Probe all six:

| Probe | ptzcam-calibrate-probe call | Typical physical result |
| --- | --- | --- |
| pan + | control pan, direction 1 | right |
| pan - | control pan, direction -1 | left |
| tilt + | control tilt, direction 1 | up |
| tilt - | control tilt, direction -1 | down |
| zoom + | control zoom, direction 1 | zoom in |
| zoom - | control zoom, direction -1 | zoom out |

Then write the calibration file: for each logical direction, use the
control and sign that produced it. For example, if tilt + moved the camera
left, then `"left": { "control": "tilt", "sign": 1 }`.

Verify: call `ptzcam-move-dir` with direction `up`, then `down`, `left`,
`right`, `zoom_in`, `zoom_out`, and ask the user to confirm each moves the
expected way. If any is still wrong, fix the entry and re-verify.

## Rules

- Always ask the user what they saw — never guess the mapping.
- The probe returns to origin automatically; if a probe is interrupted,
  re-center with `ptzcam-v4l2-move` (pan=0, tilt=0) before continuing.
- Keep moves small and visible; all movement is physical.
- After writing the file, verify with `ptzcam-move-dir`, not by reading
  the file back.

## Worked example (swapped camera)

The user says "up" pans the camera.

1. `ptzcam-calibrate-probe` control tilt, direction 1 -> user says it
   moved left.
2. `ptzcam-calibrate-probe` control pan, direction -1 -> user says it
   moved up.
3. Continue for the rest, then write:
   `{ "up": {"control":"pan","sign":-1}, "down": {"control":"pan","sign":1},
      "left": {"control":"tilt","sign":1}, "right": {"control":"tilt","sign":-1},
      "zoom_in": {"control":"zoom","sign":1}, "zoom_out": {"control":"zoom","sign":-1} }`
4. Verify with `ptzcam-move-dir` up / left / zoom_in.
