---
name: ptzcam-mcp
description: >
  PTZ camera control through the ptzcam-mcp MCP server: pan, tilt and zoom
  over V4L2 on the video node, or Sony VISCA over serial / IP. Covers the
  camera remote vocabulary: home, reset, arrow keys, zoom +/-, focus
  far/near/auto, and presets.
argument-hint: "[tool-name] [arguments]"
when-to-use: ptz camera, ptzcam, visca, pan tilt zoom, move camera, camera control, /ptzcam-mcp
user-invocable: true
---

# ptzcam-mcp — PTZ camera control

The ptzcam-mcp server drives a Sony-VISCA-compatible PTZ camera over two
transports:

- V4L2 controls on the video node (on this machine: /dev/video2, pan
  -612000..612000, tilt -324000..324000, zoom 5..750).
- Sony VISCA over serial (this machine: /dev/ttyUSB0 at 9600 8N1, the
  camera's CH341 dongle) and VISCA-over-IP (set PTZCAM_IP_HOST when the
  camera is on Ethernet; default port 52381).

## Running one tool from the shell (native CLI)

The ptzcam-mcp binary is also a CLI: one subcommand per tool, named after
the tool with hyphens. It needs no MCP client and loads nothing into a
session. Prefer it for one-off calls; `mcp-call` is the fallback when the
binary is not on the machine.

    ptzcam-mcp --help
    ptzcam-mcp ptzcam-status
    ptzcam-mcp ptzcam-v4l2-status
    ptzcam-mcp ptzcam-v4l2-move --pan 0 --tilt 0 --zoom 5
    ptzcam-mcp ptzcam-visca-inquiry --kind pan_tilt
    ptzcam-mcp ptzcam-visca-drive --direction left --duration-ms 300
    ptzcam-mcp ptzcam-visca-zoom --mode tele
    ptzcam-mcp ptzcam-calibrate-probe --control pan --direction 1
    ptzcam-mcp ptzcam-move-dir --direction up

Every VISCA subcommand takes `--address 1..=7` and `--transport
serial|ip`. Arguments are long flags mirroring the tool parameters. The
JSON printed is the tool's own reply, and the exit status is non-zero
when that reply carries an `error` field. With no subcommand the binary
serves MCP over stdio, which is how the registration runs it.

mcp-call fallback:

    mcp-call ptzcam-mcp --list
    mcp-call ptzcam-mcp ptzcam_v4l2_status '{}'

## When to use

- Move the camera: pan, tilt, zoom in/out, home, reset, presets.
- Read the camera state: current pan/tilt/zoom, power, focus.
- Anything that maps to the camera remote: Home, Reset, arrows, Zoom +/-, 
  Far/Near/Auto.

## Tools

V4L2 (video node):

- `ptzcam-status` — overall state: configured transports, current position,
  ranges, whether the serial port exists. Call this first.
- `ptzcam-v4l2-status` — current pan/tilt/zoom and device ranges in V4L2
  units (the canonical position source).
- `ptzcam-v4l2-move` — absolute pan/tilt/zoom move, any subset of axes,
  values clamped to the device range; optional pan/tilt speed (1..=24).
- `ptzcam-calibrate-probe` — calibration helper: move one control by a
  given amount and automatically return to origin (see the
  ptzcam-calibrate skill).
- `ptzcam-move-dir` — move in a logical direction (up/down/left/right/
  zoom_in/zoom_out, or diagonals) using the calibration file, so "up"
  moves up even on cameras with swapped or inverted axes.

VISCA (serial or IP; every tool takes optional `address` 1..=7 and
`transport` "serial" (default) or "ip"):

- `ptzcam-visca-inquiry` — read-only: kind `power`, `zoom`, `pan_tilt`, or
  `version`. Returns the parsed value plus the raw response hex.
- `ptzcam-visca-pan-tilt` — absolute or relative pan/tilt move, 16-bit
  signed values, speeds 1..=24.
- `ptzcam-visca-drive` — continuous directional movement (the arrow keys):
  up/down/left/right and diagonals, for a duration in ms (default 300),
  then auto-stop.
- `ptzcam-visca-zoom` — absolute zoom (20-bit) or `tele` / `wide` / `stop`.
- `ptzcam-visca-focus` — `far` / `near` / `stop` / `auto` / `manual` /
  `absolute`.
- `ptzcam-visca-home` — pan/tilt home (center).
- `ptzcam-visca-reset` — pan/tilt reset (mechanical center).
- `ptzcam-visca-preset` — `set` / `recall` / `clear` a preset number.
- `ptzcam-visca-power` — `on` / `off` / `status`.
- `ptzcam-visca-raw` — raw VISCA frame as hex, for anything uncovered.

## Remote control reference

The camera remote maps onto the tools like this:

| Remote button | Meaning | Tool call |
| --- | --- | --- |
| Home | return to center | ptzcam-visca-home |
| Reset | mechanical center | ptzcam-visca-reset |
| Left / Right | pan direction | ptzcam-visca-drive direction left/right |
| Up / Down | tilt direction | ptzcam-visca-drive direction up/down |
| Zoom + | zoom in | ptzcam-visca-zoom mode tele |
| Zoom - | zoom out | ptzcam-visca-zoom mode wide |
| Far | focus far | ptzcam-visca-focus action far |
| Near | focus near | ptzcam-visca-focus action near |
| Auto | autofocus on | ptzcam-visca-focus action auto |
| Preset 1..N | store / go to | ptzcam-visca-preset op set/recall |

## Typical workflow

1. `ptzcam-status` — confirm transports and current position.
2. `ptzcam-visca-inquiry` kind `pan_tilt` (or `ptzcam-v4l2-status`) — read
   where the camera is.
3. Move: `ptzcam-visca-pan-tilt` for an exact position, `ptzcam-visca-drive`
   for arrow-style nudging, `ptzcam-visca-zoom` for the lens.
4. Confirm with the same inquiry; capture the frame in OBS
   (`obs-save-source-screenshot`) to verify visually.

## Rules

- Use the V4L2 tools as the canonical position source and the primary
  movement path; on this camera V4L2 pan/tilt/zoom writes move the motor
  (verified live) and the position reads reflect the actual values.
- When a logical direction ("up", "left") does not match the physical
  movement, run the ptzcam-calibrate skill: it probes each axis, records
  the mapping to the calibration file, and then `ptzcam-move-dir` uses it.
- VISCA inquiries and home are verified over the camera's USB serial
  dongle; parameterized VISCA pan/tilt commands (drive, relative,
  absolute) require the VISCA cable — some cameras reject them over the
  USB dongle with a syntax error, so fall back to V4L2 moves.
- Directional drives auto-stop after `duration_ms`; the camera keeps moving
  until a stop is sent, so never leave a drive running.
- VISCA over serial can return an empty reply on the first contact after
  the port opens; retry once after a short delay.
- The V4L2 device can be open by OBS while the server reads/writes controls;
  control access does not conflict with streaming.
- All movements are physical: confirm the intended direction and duration,
  and prefer small relative moves or short drives when aiming.

## Worked example

Zoom in one step and check the new zoom value:

1. `ptzcam-visca-zoom` with mode `tele`.
2. `ptzcam-visca-inquiry` with kind `zoom` — read the new position.
3. Optionally `ptzcam-v4l2-status` for the position in V4L2 units.
