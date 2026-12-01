---
name: ptzcam-mcp
description: >
  Drive a Sony-VISCA PTZ camera from the shell through bin/ptzcam-mcp, one
  subcommand per MCP tool. Use when the task is to move, aim, zoom, focus,
  preset, power or read the position of a PTZ camera.
argument-hint: "[subcommand] [--flags]"
when-to-use: ptz camera, ptzcam, visca, pan tilt zoom, move camera, aim camera, camera control, camera position, where is the camera, ptzcam-mcp subcommand, /ptzcam-mcp
user-invocable: true
---

# ptzcam-mcp

`bin/ptzcam-mcp` reaches a PTZ camera over VISCA serial or VISCA-over-IP, and
over V4L2 controls on the video node. Each MCP tool has one subcommand of the
same name with hyphens instead of underscores; the subcommand runs that tool
once and prints its JSON.

Read position from `visca_position`. On the reference camera the V4L2
pan/tilt/zoom registers echo whatever was written and do not measure the lens.

## Run from the project root

```bash
bin/ptzcam-mcp --help
bin/ptzcam-mcp --version
bin/ptzcam-mcp ptzcam-status
bin/ptzcam-mcp ptzcam-visca-inquiry --kind pan_tilt
bin/ptzcam-mcp ptzcam-visca-inquiry --kind zoom
bin/ptzcam-mcp ptzcam-visca-pan-tilt --pan 300 --tilt 100
bin/ptzcam-mcp ptzcam-visca-pan-tilt --pan 100 --tilt 50 --mode relative
bin/ptzcam-mcp ptzcam-visca-drive --direction left --duration-ms 300
bin/ptzcam-mcp ptzcam-visca-drive --direction stop
bin/ptzcam-mcp ptzcam-visca-zoom --mode absolute --zoom 200
bin/ptzcam-mcp ptzcam-visca-zoom --mode tele
bin/ptzcam-mcp ptzcam-visca-zoom --mode stop
bin/ptzcam-mcp ptzcam-visca-focus --action auto
bin/ptzcam-mcp ptzcam-visca-focus --action absolute --focus 150
bin/ptzcam-mcp ptzcam-visca-home
bin/ptzcam-mcp ptzcam-visca-reset
bin/ptzcam-mcp ptzcam-visca-preset --op set --preset 0
bin/ptzcam-mcp ptzcam-visca-preset --op recall --preset 0
bin/ptzcam-mcp ptzcam-visca-power --action status
bin/ptzcam-mcp ptzcam-visca-raw --frame 81010604
bin/ptzcam-mcp ptzcam-move-dir --direction right --amount 2000
bin/ptzcam-mcp ptzcam-calibrate-probe --control pan --direction 1 --amount 100
bin/ptzcam-mcp ptzcam-v4l2-status
```

The binary is not on `PATH`; always name `bin/ptzcam-mcp` from the project
root or the installed absolute path. With no subcommand the binary serves MCP
over stdio, so a shell call always names a subcommand.

When the binary is unavailable, call the same tools through `mcp-call`:

```bash
mcp-call ptzcam-mcp --list
mcp-call ptzcam-mcp --describe ptzcam_visca_pan_tilt
mcp-call ptzcam-mcp ptzcam_status '{}'
mcp-call ptzcam-mcp ptzcam_visca_inquiry '{"kind":"pan_tilt"}'
```

Fallback only: the native subcommand is the primary route and the same
process.

## Subcommand arguments

| Subcommand | Required flags | Values |
| --- | --- | --- |
| ptzcam-status | none | reports `visca_position`, `v4l2_position`, `v4l2_ranges`, transport fields |
| ptzcam-v4l2-status | none | V4L2 register values and ranges; not a position source on the reference camera |
| ptzcam-v4l2-move | none | `--pan`, `--tilt`, `--zoom`; `--pan-speed`, `--tilt-speed` 0..=4 on the reference camera |
| ptzcam-visca-inquiry | `--kind` | power, zoom, pan_tilt, version |
| ptzcam-visca-pan-tilt | `--pan`, `--tilt` | signed 16-bit absolute (default) or relative; `--pan-speed`, `--tilt-speed` 1..=24, default 12 |
| ptzcam-visca-drive | `--direction` | up, down, left, right, upleft, upright, downleft, downright, stop; `--duration-ms` default 300, capped 5000 |
| ptzcam-visca-zoom | `--mode` | absolute (needs `--zoom`), tele, wide, stop |
| ptzcam-visca-focus | `--action` | far, near, stop, auto, manual, absolute (needs `--focus`) |
| ptzcam-visca-home | none | pan/tilt home |
| ptzcam-visca-reset | none | pan/tilt reset |
| ptzcam-visca-preset | `--op`, `--preset` | set, recall, clear; preset 0..=255, camera-dependent |
| ptzcam-visca-power | none | `--action` on, off, status (default) |
| ptzcam-visca-raw | `--frame` | hex, 1..=16 bytes |
| ptzcam-calibrate-probe | `--control`, `--direction` | control pan, tilt, zoom; direction 1 or -1; `--amount`, `--speed`, `--transport visca|v4l2`, `--address` |
| ptzcam-move-dir | `--direction` | up, down, left, right, zoom_in, zoom_out, upleft, upright, downleft, downright; `--amount`, `--speed`, `--calibration`, `--transport visca|v4l2`, `--address` |

Every VISCA subcommand also takes `--address 1..=7` (default 1) and
`--transport serial|ip` (default serial; `ip` needs `PTZCAM_IP_HOST`).
`ptzcam-calibrate-probe` and `ptzcam-move-dir` take `--transport visca|v4l2`
(default visca) instead.

`--frame` accepts both forms. A frame starting with an address byte (`0x8x`)
is sent as given: `--frame 81010604` sends `81 01 06 04 FF`. A frame without
the header is addressed from `--address`: `--frame 01010604` sends the same
bytes. The `0xFF` terminator is optional.

## Configuration

Environment variables, read by both the CLI and the stdio server:

| Variable | Default | Purpose |
| --- | --- | --- |
| `PTZCAM_V4L2_DEVICE` | `/dev/video2` | video node for V4L2 controls |
| `PTZCAM_SERIAL_PORT` | `/dev/ttyUSB0` | VISCA serial port |
| `PTZCAM_SERIAL_BAUD` | `9600` | serial baud rate, 8N1 |
| `PTZCAM_IP_HOST` | unset | VISCA-over-IP host |
| `PTZCAM_IP_PORT` | `52381` | VISCA-over-IP TCP port |
| `PTZCAM_CALIBRATION` | `$HOME/.config/ptzcam-mcp/calibration.json` | axis calibration file |

## Position and distance

- `ptzcam-status` returns `visca_position` with the measured `pan`, `tilt` and
  `zoom`. Treat it as the camera's own position report and the authoritative
  source.
- `ptzcam-visca-inquiry` returns the same readings with `raw_hex` when the raw
  reply is needed.
- `v4l2_position` is a separate field and, on the reference camera, only
  echoes the last written registers. Do not read it as position.
- Pan reads signed 16-bit; the reference camera's travel is about pan
  -2127..2127, tilt -358..404.
- Zoom reads 20-bit. On the reference camera wide settles at 105 and full
  tele at 200070; values in between scale linearly.
- `--amount` on `ptzcam-move-dir` and `ptzcam-calibrate-probe` is in V4L2
  device units (default 80000 for pan/tilt, 50 for zoom). Over VISCA the tool
  scales it to the camera's own units: 80000 becomes about 278 pan units or 94
  tilt units, and 50 becomes about 13400 zoom units.

## Procedure

1. Run `bin/ptzcam-mcp ptzcam-status` and require exit 0.
2. Read `visca_position` for the current position. If it carries an `error`
   key, fix the serial link before moving.
3. Choose the move: `ptzcam-visca-pan-tilt` for an absolute goal,
   `ptzcam-visca-drive` for a short nudge, `ptzcam-move-dir` for a logical
   direction through the calibration file.
4. Read the 16-bit value the camera will accept before an absolute move: keep
   pan within -2127..2127 and tilt within -358..404 on this camera.
5. Send the move and require exit 0.
6. Read `visca_position` again and compare with the requested position.
7. Report the measured position, not the requested one, when they differ.
8. For a visual check, capture one frame from `/dev/video2` and read the
   image:

```bash
ffmpeg -hide_banner -loglevel error -f v4l2 -i /dev/video2 -frames:v 1 -y /tmp/ptz-frame.png
```

## Verification

Run and require exit 0 plus a JSON object with a `visca_position` object
holding `pan`, `tilt` and `zoom`:

```bash
bin/ptzcam-mcp ptzcam-status
```

Run and require `15`:

```bash
bin/ptzcam-mcp --help | grep -c '^  ptzcam-'
```

Verify a move was physical by reading the position before and after; require
the reported value to change on the moved axis. A V4L2-only move can report
success without moving the lens.

Verify the stdio default without starting a server session:

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}' | timeout 5 bin/ptzcam-mcp
```

Require exit 0 and a JSON line carrying `"result"` and `"serverInfo"`.

## Failure handling

The tool JSON goes to stdout; the summary line `Error: the tool reported an
error` goes to stderr. Exit status: 0 success, 1 tool error (the JSON is still
printed), 2 clap usage error.

| Output | Meaning | Next action |
| --- | --- | --- |
| `open serial port <path>` | port missing, not permitted, or held by another process | check `PTZCAM_SERIAL_PORT`, confirm `id -nG` lists `dialout`, close other holders, re-login after adding the group |
| `no VISCA reply within timeout` | wrong port or baud, camera asleep, or an empty first reply | retry once, then check power, wiring, `PTZCAM_SERIAL_BAUD` |
| `no VISCA completion received` | the camera answered nothing before the 12 s budget | retry once; a long move can need the full budget |
| `VISCA over IP not configured; set PTZCAM_IP_HOST` | `--transport ip` without a host | set `PTZCAM_IP_HOST`, and `PTZCAM_IP_PORT` when not 52381 |
| `VISCA error: syntax error` | the camera rejected the frame layout | use the bundled subcommand rather than a hand-built `--frame` |
| `VISCA error: command not executable` | the camera cannot run the command now | power the camera on, then retry |
| `read calibration <path>: No such file or directory` | no calibration file at the default or `--calibration` path | run the ptzcam-calibrate skill, or pass `--calibration` |
| `direction '<name>' is not calibrated; run the ptzcam-calibrate procedure` | the file lacks that direction | add the entry, then verify with a move |
| `calibration for '<direction>' has unknown control '<name>'` | an entry names a control other than pan, tilt or zoom | fix the entry |
| `expected ident at line N column M` | the calibration file is not valid JSON | rewrite it as the ptzcam-calibrate skill documents |
| `mode 'absolute' requires a zoom value` / `action 'absolute' requires a focus value` | absolute mode without its position | add `--zoom` or `--focus` |
| `unknown <field> '<value>'; use ...` | value outside the accepted set | use the values named in the message |
| `open /dev/videoN: ...` | the video node is absent or not permitted | set `PTZCAM_V4L2_DEVICE`, confirm access, replug the camera |
| `frame must be 1..=16 bytes of hex` or `hex string must have an even number of digits` | malformed `--frame` | fix the hex |
| `invalid hex byte '<pair>'` | non-hex characters in `--frame` | keep it to hex digits and whitespace |
| required-argument error with exit 2 | a required flag is missing | run `bin/ptzcam-mcp <subcommand> --help` |
| `Error: connection closed: initialize request` with exit 1 | no subcommand on empty stdin, so the stdio server hit EOF in the handshake | send an initialize request as in Verification, or name a subcommand |

`ptzcam-status` reports a failed video node as the normal field
`v4l2_open_error` and still exits 0. Any other subcommand that needs the node
returns a top-level `error`.

## Camera-specific limits

These are measured on the reference camera and are camera behaviour, not tool
defects. Check them before treating an odd result as a bug.

- V4L2 pan/tilt/zoom controls echo writes without moving the lens. Use VISCA
  for movement and `visca_position` for position.
- Preset recall is coarse: a stored pan of 1500 can come back near 834.
  Verify a recall with `--kind pan_tilt`.
- Preset clear returns `VISCA error: syntax error`.
- `--kind version` draws no completion frame. Power, zoom and pan_tilt
  inquiries do answer.
- A zoom inquiry sent while the lens is crossing ranges can return a short
  reply (`raw_hex` of `00` or `03`, `parsed.zoom` null) or a mid-travel value.
  Read it again after the lens settles; a repeated identical value is settled.

## Rules

- Move only as far as the task requires. Send an absolute position when the
  goal is known, a short drive otherwise.
- Read `visca_position` after every move and report the measured value.
- Send `--direction stop` after an interrupted drive. `ptzcam-visca-drive`
  sends its own stop after `duration_ms`, but a process killed during the sleep
  leaves the camera moving.
- Pass `--amount` explicitly on `ptzcam-move-dir` when a repeatable distance
  matters; the default is a small fraction of travel, not a fixed step.
- Read `v4l2_ranges` before a V4L2 move instead of assuming a range.

## Routing

- Axis mapping, a camera that moves the wrong way, calibration file format:
  the ptzcam-calibrate skill.
- One-shot MCP calls without a native CLI: the mcp-call skill.
- Rebuild `bin/ptzcam-mcp`: the rust-build skill.
