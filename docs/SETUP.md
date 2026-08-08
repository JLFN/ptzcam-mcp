# Setup Guide

## Prerequisites

- Rust 1.88 or newer (the floor imposed by rmcp 3.1).
- A Sony-VISCA-compatible PTZ camera:
  - video node exposing V4L2 pan/tilt/zoom controls (UVC cameras do), and
  - either a serial dongle (CH341 or similar) for VISCA over RS-232, or
    an Ethernet connection for VISCA-over-IP (TCP 52381).
- The user needs read-write access to the video node (group `video`) and
  the serial port (group `dialout`).

## Build

Use the canonical shared builder (produces `bin/ptzcam-mcp` and removes
`target/` afterwards):

```bash
bash build/linux/build.sh            # embedded copy, run from the repo
# or the shared copy:
bash /data/build/linux/build.sh -p /data/ptzcam-mcp-rs
```

Install on PATH:

```bash
cp bin/ptzcam-mcp ~/.local/bin/
```

For iterative development, `cargo build` and `cargo test` keep the
incremental cache alive.

## Hardware verification

1. Confirm the camera is on the video node and answers V4L2:
   `v4l2-ctl --list-devices` (or check `/sys/class/video4linux/video*/name`).
2. Confirm VISCA answers on the serial port: the camera replies to a zoom
   inquiry (0x81 0x09 0x04 0x47 0xFF) with a 0x90 0x50 ... 0xFF frame.
3. For VISCA over IP, set `PTZCAM_IP_HOST` to the camera's address and
   confirm TCP 52381 is reachable.

## Environment variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `PTZCAM_V4L2_DEVICE` | `/dev/video2` | Video node for V4L2 pan/tilt/zoom |
| `PTZCAM_SERIAL_PORT` | `/dev/ttyUSB0` | VISCA serial port |
| `PTZCAM_SERIAL_BAUD` | `9600` | Serial baud rate (VISCA default) |
| `PTZCAM_IP_HOST` | unset | VISCA-over-IP host |
| `PTZCAM_IP_PORT` | `52381` | VISCA-over-IP TCP port |

## Open Grok registration

In `~/.opengrok/config.toml`:

```toml
[mcp_servers.ptzcam-mcp]
command = "/home/leandro/.local/bin/ptzcam-mcp"
enabled = true

[mcp_servers.ptzcam-mcp.env]
PTZCAM_V4L2_DEVICE = "/dev/video2"
PTZCAM_SERIAL_PORT = "/dev/ttyUSB0"
PTZCAM_SERIAL_BAUD = "9600"
```

Verify with:

```bash
open-grok mcp doctor ptzcam-mcp
```

Then refresh the MCP list in the TUI (press `r`) or restart the session.

## Testing

```bash
cargo test          # unit tests, no hardware needed
PTZCAM_LIVE=1 cargo test --test live -- --ignored --nocapture
```

The live tests exercise the real camera: V4L2 position/ranges and a no-op
move, plus VISCA power/zoom/pan-tilt inquiries, home and focus auto. They
retry the first serial exchange, because real cameras can return an empty
reply on first contact after the port opens.

## Troubleshooting

- "open /dev/video2: Permission denied" — add the user to the `video`
  group (and `dialout` for the serial port), then re-login.
- "no VISCA reply within timeout" — wrong port, wrong baud, or the camera
  needs a moment after power-on; retry once.
- VISCA error 0x05 "command not executable" — the command is not supported
  or the camera is busy; power on first, then retry.
- `ptzcam-visca-drive` — the camera moves until a stop is sent; the tool
  sends stop automatically after `duration_ms`, never leave it running.
