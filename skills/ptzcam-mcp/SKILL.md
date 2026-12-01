---
name: ptzcam-mcp
description: >
  PTZ camera control over V4L2 and Sony VISCA, one native subcommand per MCP
  tool, with mcp-call as the fallback. Use when the task is to pan, tilt,
  zoom, focus, set or recall a preset, power, home, reset, or read the
  position of a PTZ camera.
argument-hint: "[subcommand] [--flags]"
when-to-use: ptz camera, ptzcam, visca, pan tilt zoom, move camera, camera control, camera position, ptzcam-mcp subcommand, /ptzcam-mcp
user-invocable: true
---

# ptzcam-mcp - PTZ camera control

The binary `<project-root>/bin/ptzcam-mcp` drives a Sony-VISCA-compatible PTZ
camera over V4L2 controls on the video node and over VISCA serial or IP; one
subcommand exists per MCP tool, named after the tool with hyphens, and each
runs that tool once and prints the tool's JSON.

## Commands

Run from the project root, or use the absolute path of the installed binary.

```bash
bin/ptzcam-mcp --help
bin/ptzcam-mcp --version
bin/ptzcam-mcp ptzcam-status
bin/ptzcam-mcp ptzcam-v4l2-status
bin/ptzcam-mcp ptzcam-v4l2-move --pan 0 --tilt 0 --zoom 5
bin/ptzcam-mcp ptzcam-visca-inquiry --kind pan_tilt
bin/ptzcam-mcp ptzcam-visca-pan-tilt --pan 1000 --tilt 500 --mode relative
bin/ptzcam-mcp ptzcam-visca-zoom --mode tele
bin/ptzcam-mcp ptzcam-visca-focus --action auto
bin/ptzcam-mcp ptzcam-visca-home
bin/ptzcam-mcp ptzcam-visca-reset
bin/ptzcam-mcp ptzcam-visca-preset --op recall --preset 1
bin/ptzcam-mcp ptzcam-visca-power --action status
bin/ptzcam-mcp ptzcam-visca-raw --frame 010604
bin/ptzcam-mcp ptzcam-visca-drive --direction left --duration-ms 300
bin/ptzcam-mcp ptzcam-calibrate-probe --control pan --direction 1
bin/ptzcam-mcp ptzcam-move-dir --direction up
```

Every VISCA subcommand accepts `--address 1..=7` (default 1) and
`--transport serial|ip` (default serial; `ip` requires `PTZCAM_IP_HOST`).

With no subcommand the binary serves MCP over stdio, which is the default
mode; a shell call therefore always names a subcommand. `mcp-call` is the
fallback when the binary is not available:

```bash
mcp-call ptzcam-mcp --list
mcp-call ptzcam-mcp ptzcam_v4l2_status '{}'
mcp-call ptzcam-mcp ptzcam_calibrate_probe '{"control":"pan","direction":1}'
```

## Subcommand arguments

| Subcommand | Required flags | Values |
| --- | --- | --- |
| ptzcam-v4l2-move | none | `--pan`, `--tilt`, `--zoom` absolute; `--pan-speed`, `--tilt-speed` 1..=24 |
| ptzcam-visca-inquiry | `--kind` | power, zoom, pan_tilt, version |
| ptzcam-visca-pan-tilt | `--pan`, `--tilt` | 16-bit signed; `--mode` absolute (default) or relative; speeds 1..=24, default 12 |
| ptzcam-visca-zoom | `--mode` | absolute (needs `--zoom` 20-bit), tele, wide, stop |
| ptzcam-visca-focus | `--action` | far, near, stop, auto, manual, absolute (needs `--focus` 20-bit) |
| ptzcam-visca-preset | `--op`, `--preset` | set, recall, clear; preset 0..=255, camera-dependent |
| ptzcam-visca-power | none | `--action` on, off, status (default) |
| ptzcam-visca-raw | `--frame` | command bytes after the address byte, no 0xFF; 1..=16 bytes of hex |
| ptzcam-visca-drive | `--direction` | up, down, left, right, upleft, upright, downleft, downright, stop; `--duration-ms` default 300, capped 5000 |
| ptzcam-calibrate-probe | `--control`, `--direction` | control pan, tilt, zoom; direction 1 or -1; `--amount`, `--speed` |
| ptzcam-move-dir | `--direction` | up, down, left, right, zoom_in, zoom_out, diagonals; `--amount` (default 80000 for every direction), `--speed`, `--calibration` |

The raw frame is wrapped with the address byte and the 0xFF terminator, so
`--frame 010604` sends `81 01 06 04 FF` (pan-tilt home) at address 1; the
`--frame` help example `81010604` includes the address byte and would send it
twice.

`ptzcam-move-dir` uses 80000 for every direction, including zoom; pass
`--amount 50` for `zoom_in` and `zoom_out` or the zoom target lands far past
the device maximum and clamps.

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

## Procedure

1. Confirm the binary and the subcommand set: `bin/ptzcam-mcp --help`.
   Expect 15 `ptzcam-*` subcommands.
2. Read the configured transports and the current position:
   `bin/ptzcam-mcp ptzcam-status`. A null `v4l2_open_error` means the video
   node opened and `position` is present.
3. Read the position in V4L2 units before a move:
   `bin/ptzcam-mcp ptzcam-v4l2-status`. Treat this as the canonical position
   source.
4. Move over V4L2 with absolute values, naming only the axes to change:
   `bin/ptzcam-mcp ptzcam-v4l2-move --pan 0 --tilt 0 --zoom 5`. Values are
   clamped to the device range. Negative positions are ordinary values and
   need no `--` guard.
5. Move in a logical direction through the calibration file when a physical
   axis may be swapped or inverted: `bin/ptzcam-mcp ptzcam-move-dir
   --direction up`. A missing file or an uncalibrated direction returns an
   error; run the ptzcam-calibrate skill.
6. Read VISCA state when the serial or IP path is configured:
   `bin/ptzcam-mcp ptzcam-visca-inquiry --kind pan_tilt`. The reply carries
   `raw_hex` plus `parsed`.
7. Send a VISCA absolute or relative pan/tilt move:
   `bin/ptzcam-mcp ptzcam-visca-pan-tilt --pan 1000 --tilt 500 --mode
   relative`.
8. Nudge with the arrow-key equivalent:
   `bin/ptzcam-mcp ptzcam-visca-drive --direction left --duration-ms 300`.
   The subcommand sends stop after `duration_ms`; `--direction stop` halts an
   in-progress drive.
9. Confirm every move with a fresh read: `bin/ptzcam-mcp ptzcam-v4l2-status`
   or `bin/ptzcam-mcp ptzcam-visca-inquiry --kind pan_tilt`.

## Remote vocabulary

| Remote button | Tool call |
| --- | --- |
| Home | `bin/ptzcam-mcp ptzcam-visca-home` |
| Reset | `bin/ptzcam-mcp ptzcam-visca-reset` |
| Left / Right / Up / Down | `bin/ptzcam-mcp ptzcam-visca-drive --direction left` |
| Zoom + / Zoom - | `bin/ptzcam-mcp ptzcam-visca-zoom --mode tele` / `--mode wide` |
| Far / Near / Auto | `bin/ptzcam-mcp ptzcam-visca-focus --action far` / `near` / `auto` |
| Preset 1..N | `bin/ptzcam-mcp ptzcam-visca-preset --op set` / `recall` |

## Verification

Run `bin/ptzcam-mcp ptzcam-v4l2-status` and require exit 0, a JSON object
carrying `device`, `position` with pan, tilt and zoom, and `ranges`, and no
top-level `error` key. Position values depend on the camera state.

Run `bin/ptzcam-mcp --help | grep -c '^  ptzcam-'` and require `15`.

Verify the stdio default without starting a server session:

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}' | timeout 5 bin/ptzcam-mcp
```

Success is exit 0 and a JSON line with `"result"` and `"serverInfo"`.

For a visual check after a move, capture one frame from the same video node
through the rustcv-mcp CLI route (`capture-frame --device-index 2
--output-path <file>.jpg`) as the rustcv-mcp skill documents, then read the
image. The V4L2 control reads in this skill stay authoritative for position.

## Failure handling

The tool JSON goes to stdout and the summary line `Error: the tool reported an
error` goes to stderr. Exit status: 0 success, 1 tool error (the JSON is still
printed), 2 clap usage error.

| Output | Meaning | Next action |
| --- | --- | --- |
| `open serial port <path>` | the serial port is missing, not permitted, or held by another process | check `PTZCAM_SERIAL_PORT`, confirm membership of the `dialout` group with `id -nG`, close other holders |
| `VISCA over IP not configured; set PTZCAM_IP_HOST` | `--transport ip` without a host | set `PTZCAM_IP_HOST`, and `PTZCAM_IP_PORT` when not 52381 |
| `no VISCA reply within timeout` | wrong port or baud, camera asleep, or an empty first reply after the port opens | retry once, then check power, wiring, baud |
| `VISCA error: syntax error` or `VISCA error: command not executable` | the camera rejected the frame; parameterized VISCA pan/tilt is rejected over some USB dongles | use a V4L2 move for pan/tilt, power the camera on, then retry |
| `read calibration <path>: No such file or directory` | no calibration file at the default or `--calibration` path | run the ptzcam-calibrate skill, or pass `--calibration` |
| `direction '<name>' is not calibrated; run the ptzcam-calibrate procedure` | the file exists but lacks that direction | add the entry, then verify with a move |
| `calibration for '<direction>' has unknown control '<name>'` | a calibration entry names a control other than pan, tilt or zoom | fix the entry to pan, tilt or zoom |
| `expected ident at line N column M` | the calibration file is not valid JSON | rewrite it as the JSON object the ptzcam-calibrate skill documents |
| `mode 'absolute' requires a zoom value` or `action 'absolute' requires a focus value` | absolute mode without its position | add `--zoom` or `--focus` |
| `unknown <field> '<value>'; use ...` | a value outside the accepted set | use the values named in the message |
| `open /dev/videoN: ...` | the video node is absent or not permitted | set `PTZCAM_V4L2_DEVICE`, confirm access to the node, replug the camera |
| `hex string must have an even number of digits` or `frame must be 1..=16 bytes of hex` | malformed `--frame` | fix the hex; the address byte and the 0xFF terminator are added by the tool |
| `invalid hex byte '<pair>'` | non-hex characters inside `--frame` | keep `--frame` to hex digits and optional whitespace |
| `error: the following required arguments were not provided` with exit 2 | a required flag is missing | run `bin/ptzcam-mcp <subcommand> --help` |
| `Error: connection closed: initialize request` with exit 1 | the binary was started with no subcommand on empty stdin, so the stdio server got EOF during the handshake | send an initialize request as in Verification, or name a subcommand |

`ptzcam-status` reports a failed video node as the normal field
`v4l2_open_error` and still exits 0; any other subcommand that needs the node
returns a top-level `error`.

Rows reproduced on this machine: serial open failure, missing `PTZCAM_IP_HOST`,
missing calibration file, an uncalibrated direction, an unknown calibration
control, malformed calibration JSON, the `unknown ...` validation messages, the
absolute mode checks, the hex checks, the missing-device error, and the clap
usage error. Rows taken from src/transport.rs without a live serial port: `no
VISCA reply within timeout`, `VISCA error: syntax error`, and `VISCA error:
command not executable`. The check that settles them is a working VISCA link,
then `bin/ptzcam-mcp ptzcam-visca-inquiry --kind power`.

## Rules

- All movement is physical. Use small absolute values or short drives,
  confirm the intended direction, and read the position after each move.
- `ptzcam-visca-drive` sends its own stop after `duration_ms`; the stop frame
  goes out after the sleep, so a process killed during the sleep leaves the
  camera moving. Send `--direction stop` after an interrupted drive.
- Read ranges with `bin/ptzcam-mcp ptzcam-v4l2-status` instead of assuming a
  fixed range; V4L2 clamps every value to the device range.
- README.md records that the reference camera rejects parameterized VISCA
  pan/tilt over the USB dongle while inquiries, home and focus work, so V4L2
  is the verified movement path for pan/tilt. Unverified here: /dev/ttyUSB0 is
  root:dialout and the account is not in that group. The check is
  `bin/ptzcam-mcp ptzcam-visca-pan-tilt --pan 1000 --tilt 500` after joining
  dialout.
- tests/live.rs retries the first serial exchange because the camera can
  return an empty reply when the port opens; retry once after a short delay.
- The V4L2 device can be open by a streaming application while the CLI reads
  and writes controls; control access does not conflict with streaming.
- No MCP client or registration is needed for these commands; the CLI exit
  status is the testable result.

## Routing

- Axis calibration (swapped or inverted directions, probe interpretation,
  calibration file format): the ptzcam-calibrate skill.
- One-shot calls to a server without a native CLI, or `--list` and
  `--describe`: the mcp-call skill.
- Release binary in `bin/`: the rust-build skill.
