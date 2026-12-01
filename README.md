# ptzcam-mcp — PTZ camera control MCP server

[![crates.io](https://img.shields.io/crates/v/ptzcam-mcp.svg)](https://crates.io/crates/ptzcam-mcp)
[![docs.rs](https://img.shields.io/docsrs/ptzcam-mcp.svg)](https://docs.rs/ptzcam-mcp)
[![github](https://img.shields.io/badge/github-JLFN_ptzcam_mcp-181717)](https://github.com/JLFN/ptzcam-mcp)
[![license](https://img.shields.io/badge/license-MIT_OR_Apache_2.0-blue)](https://github.com/JLFN/ptzcam-mcp)

An MCP server for PTZ camera control in Rust (rmcp 3.1). It drives a
Sony-VISCA-compatible camera over two transports: V4L2 pan/tilt/zoom
controls on the video node, and VISCA over serial (RS-232 via a ttyUSB
dongle) or VISCA-over-IP (TCP). The camera remote's vocabulary — Home,
Reset, arrow keys, Zoom +/-, focus Far/Near/Auto, presets — is mapped
onto the tools, and a calibration flow makes logical directions (up,
down, left, right, zoom) work even on cameras with swapped or inverted
axes.

The server ships two agent-facing skills: ptzcam-mcp (control and the
remote reference) and ptzcam-calibrate (the guided axis calibration
procedure).

## Features

- V4L2 backend: absolute pan/tilt/zoom with range clamping and speed
  controls, kernel struct layouts matched byte-for-byte (a `repr(C)`
  `i64` in `v4l2_ext_control` silently zeroes every read and write).
- VISCA codec: framing, command builders and inquiry parsers (power,
  zoom, pan/tilt, version, presets, focus, drive), pure Rust and unit
  tested.
- Serial transport (ttyUSB, 9600 8N1) and VISCA-over-IP client (TCP,
  port 52381); one shared serial connection behind a mutex so
  concurrent tool calls cannot collide on the port.
- 15 MCP tools returning JSON: status, position, absolute moves,
  directional drive, zoom, focus, home, reset, presets, power, raw
  frames, calibration probe and logical-direction moves.
- Native CLI: one subcommand per tool, so any tool runs once from the
  shell with no MCP client; no subcommand still serves MCP over stdio.
- Calibration: records which control and sign produce each physical
  direction, so "up" moves up even on swapped-axis cameras.
- 38 unit tests plus live integration tests gated behind an env flag.

## Installation

Build with the canonical builder (produces `bin/ptzcam-mcp`, removes
`target/` afterwards):

```bash
bash build/linux/build.sh          # from the repo root
cp bin/ptzcam-mcp ~/.local/bin/
```

Or from the shared builder: `bash /data/build/linux/build.sh -p /data/ptzcam-mcp-rs`.

## CLI

The binary is both an MCP server and a native CLI. With no arguments it
serves MCP over stdio, exactly as before, so existing registrations keep
working. With a subcommand it runs that one tool once, prints the same
JSON the tool returns, and exits. One subcommand exists per tool, named
after the tool with hyphens:

```bash
ptzcam-mcp                                   # MCP server on stdio (default)
ptzcam-mcp --help                            # every subcommand
ptzcam-mcp ptzcam-status                     # transports, position, ranges
ptzcam-mcp ptzcam-v4l2-status                # position and ranges
ptzcam-mcp ptzcam-v4l2-move --pan 0 --tilt 0 --zoom 5
ptzcam-mcp ptzcam-visca-inquiry --kind power
ptzcam-mcp ptzcam-visca-drive --direction left --duration-ms 300
ptzcam-mcp ptzcam-visca-zoom --mode tele
ptzcam-mcp ptzcam-calibrate-probe --control pan --direction 1
ptzcam-mcp ptzcam-move-dir --direction up
```

VISCA subcommands also take `--address 1..=7` and `--transport serial|ip`.
Configuration stays in the environment (the table above), so the CLI and
the server always agree. The exit status is 0 when the tool succeeded and
non-zero when its JSON carries an `error` field, so a shell can test the
result directly.

## Configuration

Environment variables (with defaults):

| Variable | Default | Purpose |
| --- | --- | --- |
| `PTZCAM_V4L2_DEVICE` | `/dev/video2` | video node for V4L2 controls |
| `PTZCAM_SERIAL_PORT` | `/dev/ttyUSB0` | VISCA serial port |
| `PTZCAM_SERIAL_BAUD` | `9600` | serial baud rate |
| `PTZCAM_IP_HOST` | unset | VISCA-over-IP host when on Ethernet |
| `PTZCAM_IP_PORT` | `52381` | VISCA-over-IP TCP port |
| `PTZCAM_CALIBRATION` | `~/.config/ptzcam-mcp/calibration.json` | axis calibration file |

MCP client wiring (`~/.opengrok/config.toml`):

```toml
[mcp_servers.ptzcam-mcp]
command = "/home/leandro/.local/bin/ptzcam-mcp"
enabled = true

[mcp_servers.ptzcam-mcp.env]
PTZCAM_V4L2_DEVICE = "/dev/video2"
PTZCAM_SERIAL_PORT = "/dev/ttyUSB0"
PTZCAM_SERIAL_BAUD = "9600"
```

## Architecture

- `src/visca.rs` — VISCA protocol codec (frames, commands, inquiries,
  response classification), no I/O.
- `src/v4l2.rs` — V4L2 controls behind the `ControlBackend` trait
  (mockable); range clamping and move logic.
- `src/transport.rs` — `ViscaTransport` trait (dyn-safe), serial and
  TCP transports, reply reader with duplicate-completion draining.
- `src/calibration.rs` — axis calibration model and target computation.
- `src/lib.rs` — `PtzcamServer` with the 15 tools; `src/cli.rs` maps each
  tool to a subcommand; `src/main.rs` is the entry point: stdio MCP when
  no subcommand is given, one tool otherwise.

## Testing

```bash
cargo test          # 38 unit tests, no hardware needed
PTZCAM_LIVE=1 cargo test --test live -- --ignored --nocapture
```

The live tests exercise the real camera: V4L2 position/ranges and a
no-op move, plus VISCA power/zoom/pan-tilt inquiries, home and focus
auto. They retry the first serial exchange, because real cameras can
return an empty reply on first contact after the port opens.

## Live test (verified on hardware)

On the reference camera (USB2.0 Camera on /dev/video2, VISCA dongle on
/dev/ttyUSB0): V4L2 pan/tilt/zoom writes move the motor and position
read-backs match the requests; VISCA inquiries and home work over the
USB serial dongle; the calibration probe moves an axis and returns to
origin. Parameterized VISCA pan/tilt commands require the VISCA cable.

## Project layout

- `src/` — server, codec, backends, calibration, transports
- `tests/live.rs` — live integration tests (ignored by default)
- `skills/` — agent-facing skills (ptzcam-mcp, ptzcam-calibrate)
- `docs/` — setup and verification guide
- `build/` — embedded canonical builder (linux/macos/windows)

## Documentation

- `docs/SETUP.md` — hardware setup, registration, troubleshooting
- `skills/ptzcam-mcp/SKILL.md` — tool reference and remote vocabulary
- `skills/ptzcam-calibrate/SKILL.md` — axis calibration procedure

## Known limitations

- The reference camera's UVC pan/tilt/zoom controls are write-only registers:
  they accept and echo any value in range without moving the lens. Use the
  VISCA path for movement, and read position with the VISCA inquiries
  (`ptzcam-visca-inquiry --kind pan_tilt|zoom`); `ptzcam-status` reports both
  sources side by side as `v4l2_position` and `visca_position`.
- Preset recall is coarse on the reference camera (a stored pan of 1500 came
  back as 834) and preset clear is rejected with a syntax error; the version
  inquiry draws no reply. Power, zoom and pan_tilt inquiries do answer.
- VISCA-over-IP is implemented but not yet exercised on a live network
  camera (the reference camera is USB-only).

## License

MIT OR Apache-2.0
