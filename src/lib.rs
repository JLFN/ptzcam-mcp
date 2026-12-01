//! ptzcam-mcp — PTZ camera control MCP server.
//!
//! Drives a PTZ camera over two transports:
//!   - V4L2 pan/tilt/zoom controls on the video node (e.g. /dev/video2)
//!   - Sony VISCA over serial (ttyUSB) or VISCA-over-IP (TCP)
//!
//! Tools:
//!   - ptzcam_status                  overall state: transports, position, ranges
//!   - ptzcam_v4l2_status             V4L2 position + ranges for one device
//!   - ptzcam_v4l2_move               absolute pan/tilt/zoom over V4L2
//!   - ptzcam_visca_inquiry           power / zoom / pan-tilt / version
//!   - ptzcam_visca_pan_tilt          absolute or relative pan-tilt move
//!   - ptzcam_visca_drive             continuous directional drive (arrow keys)
//!   - ptzcam_visca_zoom              absolute zoom or tele/wide/stop
//!   - ptzcam_visca_focus             far / near / auto / manual / absolute
//!   - ptzcam_visca_home              go home
//!   - ptzcam_visca_reset             pan-tilt reset
//!   - ptzcam_visca_preset            set / recall / clear a preset
//!   - ptzcam_visca_power             power on / off / status
//!   - ptzcam_visca_raw               raw VISCA frame exchange
//!   - ptzcam_calibrate_probe         calibration: probe one axis and return
//!   - ptzcam_move_dir                logical move (up/down/left/right/zoom) via calibration

pub mod calibration;
pub mod cli;
pub mod transport;
pub mod v4l2;
pub mod visca;

pub use transport::ViscaTransport;

use std::sync::Arc;

use anyhow::Result;
use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{ServerCapabilities, ServerInfo},
    schemars, tool, tool_handler, tool_router,
};
use crate::v4l2::ControlBackend;
use serde::{Deserialize, Serialize};

/// Server configuration, from environment with sensible defaults.
#[derive(Debug, Clone)]
struct Config {
    v4l2_device: String,
    serial_port: String,
    serial_baud: u32,
    ip_host: Option<String>,
    ip_port: u16,
    calibration_path: std::path::PathBuf,
}

impl Config {
    fn from_env() -> Self {
        Self {
            v4l2_device: std::env::var("PTZCAM_V4L2_DEVICE").unwrap_or_else(|_| "/dev/video2".into()),
            serial_port: std::env::var("PTZCAM_SERIAL_PORT").unwrap_or_else(|_| "/dev/ttyUSB0".into()),
            serial_baud: std::env::var("PTZCAM_SERIAL_BAUD").ok().and_then(|s| s.parse().ok()).unwrap_or(9600),
            ip_host: std::env::var("PTZCAM_IP_HOST").ok().filter(|s| !s.is_empty()),
            ip_port: std::env::var("PTZCAM_IP_PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(52381),
            calibration_path: std::env::var("PTZCAM_CALIBRATION")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| {
                    std::env::var("HOME")
                        .map(|h| std::path::PathBuf::from(h).join(".config/ptzcam-mcp/calibration.json"))
                        .unwrap_or_else(|_| std::path::PathBuf::from("calibration.json"))
                }),
        }
    }
}

pub struct PtzcamServer {
    #[allow(dead_code)] // read by the rmcp tool router at serve time
    tool_router: ToolRouter<Self>,
    config: Config,
    /// One shared serial connection, opened lazily on first use. VISCA tools
    /// multiplex through it under a mutex: the camera's CH341 dongle cannot
    /// cope with concurrent opens, so per-call connections collide.
    serial: Arc<tokio::sync::Mutex<Option<transport::SerialTransport>>>,
}

impl PtzcamServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            config: Config::from_env(),
            serial: Arc::new(tokio::sync::Mutex::new(None)),
        }
    }

    /// Open the V4L2 backend for the configured device.
    fn v4l2(&self) -> anyhow::Result<v4l2::V4l2Backend> {
        v4l2::V4l2Backend::open(&self.config.v4l2_device)
            .map_err(|e| anyhow::anyhow!("open {}: {e}", self.config.v4l2_device))
    }

    /// Send one VISCA frame and return the reply data. Serial connections are
    /// reused via the shared mutex (opened lazily); IP connections are made
    /// per call.
    async fn visca_cmd(&self, transport: &str, frame: &[u8]) -> anyhow::Result<Vec<u8>> {
        match transport {
            "ip" => {
                let host = self
                    .config
                    .ip_host
                    .clone()
                    .ok_or_else(|| anyhow::anyhow!("VISCA over IP not configured; set PTZCAM_IP_HOST"))?;
                let mut t = transport::IpTransport::connect(&host, self.config.ip_port).await?;
                t.command(frame).await
            }
            _ => {
                let mut guard = self.serial.lock().await;
                if guard.is_none() {
                    *guard = Some(transport::SerialTransport::open(
                        &self.config.serial_port,
                        self.config.serial_baud,
                    )?);
                }
                guard.as_mut().unwrap().command(frame).await
            }
        }
    }
}

fn err_json(e: &anyhow::Error) -> String {
    serde_json::json!({ "error": e.to_string() }).to_string()
}

// ---------------------------------------------------------------------------
// Tool input types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct EmptyRequest {}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct V4l2MoveRequest {
    /// Absolute pan position in V4L2 units (device range, e.g. -612000..612000). Omit to leave unchanged.
    pan: Option<i64>,
    /// Absolute tilt position in V4L2 units (e.g. -324000..324000). Omit to leave unchanged.
    tilt: Option<i64>,
    /// Absolute zoom position in V4L2 units (e.g. 5..750). Omit to leave unchanged.
    zoom: Option<i64>,
    /// Pan speed (1..=24, V4L2 pan speed control). Optional.
    pan_speed: Option<i64>,
    /// Tilt speed (1..=24, V4L2 tilt speed control). Optional.
    tilt_speed: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaBaseRequest {
    /// Which inquiry to run: power, zoom, pan_tilt, or version.
    kind: String,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip" (requires PTZCAM_IP_HOST).
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaPanTiltRequest {
    /// Move mode: "absolute" (default) or "relative".
    mode: Option<String>,
    /// Pan speed 1..=24 (default 12).
    pan_speed: Option<u8>,
    /// Tilt speed 1..=24 (default 12).
    tilt_speed: Option<u8>,
    /// Target pan position (absolute) or offset (relative), 16-bit signed.
    pan: i16,
    /// Target tilt position (absolute) or offset (relative), 16-bit signed.
    tilt: i16,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaZoomRequest {
    /// Zoom mode: "absolute" (20-bit value), "tele", "wide", or "stop".
    mode: String,
    /// Zoom position for mode "absolute" (0..0xFFFFF, camera-dependent scale).
    zoom: Option<u32>,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaPresetRequest {
    /// Operation: "set", "recall", or "clear".
    op: String,
    /// Preset number 0..=255 (most cameras support 0..=5 or 0..=9).
    preset: u8,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaPowerRequest {
    /// "on", "off", or "status" (default status).
    action: Option<String>,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaAddrRequest {
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaDriveRequest {
    /// Direction to move: "up", "down", "left", "right", or a diagonal
    /// "upleft", "upright", "downleft", "downright"; "stop" halts immediately.
    direction: String,
    /// Pan speed 1..=24 (default 12).
    pan_speed: Option<u8>,
    /// Tilt speed 1..=24 (default 12).
    tilt_speed: Option<u8>,
    /// How long to hold the drive in milliseconds (default 300). The camera
    /// stops automatically afterwards.
    duration_ms: Option<u64>,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaFocusRequest {
    /// Focus action: "far", "near", "stop", "auto", "manual", or "absolute".
    action: String,
    /// Focus position for action "absolute" (20-bit, camera-dependent scale).
    focus: Option<u32>,
    /// VISCA camera address 1..=7 (default 1).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct CalibrateProbeRequest {
    /// Control to probe: "pan", "tilt", or "zoom".
    control: String,
    /// Direction: 1 (increase the control value) or -1 (decrease it).
    direction: i64,
    /// How far to move in device units (default: 100000 for pan/tilt, 100 for zoom).
    amount: Option<i64>,
    /// Pan/tilt speed 1..=24 (default 12).
    speed: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct MoveDirRequest {
    /// Logical direction: up, down, left, right, zoom_in, zoom_out, or a
    /// diagonal (upleft, upright, downleft, downright). Uses the calibration
    /// file to map to the correct control and sign.
    direction: String,
    /// How far to move in device units (default: 80000 for pan/tilt, 50 for zoom).
    amount: Option<i64>,
    /// Pan/tilt speed 1..=24 (default 12).
    speed: Option<i64>,
    /// Calibration file path (default: $HOME/.config/ptzcam-mcp/calibration.json
    /// or the PTZCAM_CALIBRATION env var).
    calibration: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub(crate) struct ViscaRawRequest {
    /// Raw VISCA command frame as hex bytes without the 0xFF terminator,
    /// e.g. "81010604" for pan-tilt home.
    frame: String,
    /// VISCA camera address 1..=7 (default 1; only used when frame has no header).
    address: Option<u8>,
    /// Transport: "serial" (default) or "ip".
    transport: Option<String>,
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

#[tool_router]
impl PtzcamServer {
    /// Overall camera state.
    #[tool(description = "Report the PTZ camera server state: which transports are configured (V4L2 device, VISCA serial port, VISCA over IP), the current V4L2 pan/tilt/zoom position with ranges, and whether the serial port exists. Call this first to learn what is available before issuing move commands.")]
    pub(crate) async fn ptzcam_status(&self, Parameters(_req): Parameters<EmptyRequest>) -> String {
        let mut pos = None;
        let mut ranges = None;
        let mut v4l2_err = None;
        match self.v4l2() {
            Ok(mut b) => {
                pos = v4l2::read_position(&mut b).ok();
                ranges = v4l2::read_ranges(&mut b).ok();
            }
            Err(e) => v4l2_err = Some(e.to_string()),
        }
        serde_json::json!({
            "v4l2_device": self.config.v4l2_device,
            "v4l2_open_error": v4l2_err,
            "position": pos,
            "ranges": ranges,
            "serial_port": self.config.serial_port,
            "serial_baud": self.config.serial_baud,
            "serial_port_exists": std::path::Path::new(&self.config.serial_port).exists(),
            "visca_ip": self.config.ip_host.as_ref().map(|h| format!("{h}:{}", self.config.ip_port)),
        })
        .to_string()
    }

    /// V4L2 position and ranges.
    #[tool(description = "Read the current pan/tilt/zoom position and the device ranges from the V4L2 video node. Values are in V4L2 control units (for this camera: pan roughly -612000..612000, tilt -324000..324000, zoom 5..750). Use for monitoring before deciding a move.")]
    pub(crate) async fn ptzcam_v4l2_status(&self, Parameters(_req): Parameters<EmptyRequest>) -> String {
        let mut b = match self.v4l2() {
            Ok(b) => b,
            Err(e) => return err_json(&e),
        };
        match v4l2::read_position(&mut b) {
            Ok(pos) => {
                let ranges = v4l2::read_ranges(&mut b).unwrap_or(serde_json::json!({}));
                serde_json::json!({ "device": self.config.v4l2_device, "position": pos, "ranges": ranges }).to_string()
            }
            Err(e) => err_json(&anyhow::anyhow!("read V4L2 position: {e}")),
        }
    }

    /// Absolute V4L2 move.
    #[tool(description = "Move the camera to an absolute pan/tilt/zoom position over V4L2. Provide only the axes to change; each value is clamped to the device range. Optional pan_speed/tilt_speed (1..=24) set the V4L2 speed controls. Waits briefly for the motors to settle, then returns the resulting position read back from the device.")]
    pub(crate) async fn ptzcam_v4l2_move(&self, Parameters(req): Parameters<V4l2MoveRequest>) -> String {
        let mut b = match self.v4l2() {
            Ok(b) => b,
            Err(e) => return err_json(&e),
        };
        let result = v4l2::move_absolute(
            &mut b,
            req.pan,
            req.tilt,
            req.zoom,
            req.pan_speed,
            req.tilt_speed,
        );
        if result.is_err() {
            return err_json(&anyhow::anyhow!("V4L2 move failed: {}", result.unwrap_err()));
        }
        // The pan/tilt motors take a moment to reach the target; the control
        // read-back reflects the current position, so settle before reporting.
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        match v4l2::read_position(&mut b) {
            Ok(pos) => serde_json::json!({ "ok": true, "position": pos }).to_string(),
            Err(e) => err_json(&anyhow::anyhow!("read position after move: {e}")),
        }
    }

    /// VISCA inquiry.
    #[tool(description = "Run a read-only VISCA inquiry over serial or IP. kind: 'power' (on/off), 'zoom' (current zoom position), 'pan_tilt' (current pan/tilt), 'version' (model and version). Returns the parsed value plus the raw response bytes.")]
    pub(crate) async fn ptzcam_visca_inquiry(&self, Parameters(req): Parameters<ViscaBaseRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let frame = match req.kind.as_str() {
            "power" => visca::inq_power(addr),
            "zoom" => visca::inq_zoom(addr),
            "pan_tilt" => visca::inq_pan_tilt(addr),
            "version" => visca::inq_version(addr),
            other => return err_json(&anyhow::anyhow!("unknown inquiry kind '{other}'; use power, zoom, pan_tilt or version")),
        };
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &frame).await {
            Ok(data) => {
                let parsed = match req.kind.as_str() {
                    "power" => serde_json::json!({ "power": visca::parse_power(&data) }),
                    "zoom" => serde_json::json!({ "zoom": visca::parse_zoom20(&data) }),
                    "pan_tilt" => match visca::parse_pan_tilt(&data) {
                        Some((pan, tilt)) => serde_json::json!({ "pan": pan, "tilt": tilt }),
                        None => serde_json::json!({}),
                    },
                    _ => serde_json::json!({}),
                };
                serde_json::json!({
                    "ok": true,
                    "kind": req.kind,
                    "raw_hex": hex(&data),
                    "parsed": parsed,
                })
                .to_string()
            }
            Err(e) => err_json(&e),
        }
    }

    /// VISCA pan-tilt move.
    #[tool(description = "Move pan/tilt over VISCA. mode 'absolute' (default) moves to a position; mode 'relative' applies offsets. pan/tilt are 16-bit signed values; pan_speed/tilt_speed 1..=24 (default 12). Returns the raw completion plus the new position from a follow-up inquiry.")]
    pub(crate) async fn ptzcam_visca_pan_tilt(&self, Parameters(req): Parameters<ViscaPanTiltRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let ps = req.pan_speed.unwrap_or(12).clamp(1, 24);
        let ts = req.tilt_speed.unwrap_or(12).clamp(1, 24);
        let frame = match req.mode.as_deref().unwrap_or("absolute") {
            "absolute" => visca::pan_tilt_absolute(addr, ps, ts, req.pan, req.tilt),
            "relative" => visca::pan_tilt_relative(addr, ps, ts, req.pan, req.tilt),
            other => return err_json(&anyhow::anyhow!("unknown mode '{other}'; use absolute or relative")),
        };
        let transport = req.transport.as_deref().unwrap_or("serial");
        match self.visca_cmd(transport, &frame).await {
            Ok(data) => {
                // confirm with an inquiry
                let inq = match self.visca_cmd(transport, &visca::inq_pan_tilt(addr)).await {
                    Ok(d) => visca::parse_pan_tilt(&d).map(|(p, t)| serde_json::json!({ "pan": p, "tilt": t })),
                    Err(_) => None,
                };
                serde_json::json!({ "ok": true, "completion_hex": hex(&data), "position": inq }).to_string()
            }
            Err(e) => err_json(&e),
        }
    }

    /// VISCA zoom.
    #[tool(description = "Control zoom over VISCA. mode 'absolute' sets a 20-bit zoom position (zoom param); 'tele' zooms in, 'wide' zooms out, 'stop' halts. Returns the raw completion and the current zoom from an inquiry.")]
    pub(crate) async fn ptzcam_visca_zoom(&self, Parameters(req): Parameters<ViscaZoomRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let frame = match req.mode.as_str() {
            "absolute" => match req.zoom {
                Some(z) => visca::zoom_absolute(addr, z & 0xFFFFF),
                None => return err_json(&anyhow::anyhow!("mode 'absolute' requires a zoom value")),
            },
            "tele" => visca::zoom_speed(addr, 0x02),
            "wide" => visca::zoom_speed(addr, 0x03),
            "stop" => visca::zoom_speed(addr, 0x00),
            other => return err_json(&anyhow::anyhow!("unknown mode '{other}'; use absolute, tele, wide or stop")),
        };
        let transport = req.transport.as_deref().unwrap_or("serial");
        match self.visca_cmd(transport, &frame).await {
            Ok(data) => {
                let inq = match self.visca_cmd(transport, &visca::inq_zoom(addr)).await {
                    Ok(d) => visca::parse_zoom20(&d).map(|z| serde_json::json!({ "zoom": z })),
                    Err(_) => None,
                };
                serde_json::json!({ "ok": true, "completion_hex": hex(&data), "zoom": inq }).to_string()
            }
            Err(e) => err_json(&e),
        }
    }

    /// VISCA home.
    #[tool(description = "Send the camera to its home position (pan/tilt center) over VISCA.")]
    pub(crate) async fn ptzcam_visca_home(&self, Parameters(req): Parameters<ViscaAddrRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &visca::pan_tilt_home(addr)).await {
            Ok(data) => serde_json::json!({ "ok": true, "completion_hex": hex(&data) }).to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// VISCA preset.
    #[tool(description = "Manage pan/tilt/zoom presets over VISCA. op 'set' stores the current position, 'recall' moves to a stored preset, 'clear' removes it. preset is the preset number (0..=255; camera-dependent, commonly 0..=5).")]
    pub(crate) async fn ptzcam_visca_preset(&self, Parameters(req): Parameters<ViscaPresetRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let op = match req.op.as_str() {
            "set" => visca::PresetOp::Set,
            "recall" => visca::PresetOp::Recall,
            "clear" => visca::PresetOp::Clear,
            other => return err_json(&anyhow::anyhow!("unknown op '{other}'; use set, recall or clear")),
        };
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &visca::preset(addr, op, req.preset)).await {
            Ok(data) => serde_json::json!({ "ok": true, "op": req.op, "preset": req.preset, "completion_hex": hex(&data) }).to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// VISCA power.
    #[tool(description = "Control camera power over VISCA. action 'on' powers the camera, 'off' powers it down, 'status' (default) reports whether it is on. Returns the power state.")]
    pub(crate) async fn ptzcam_visca_power(&self, Parameters(req): Parameters<ViscaPowerRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let transport = req.transport.as_deref().unwrap_or("serial");
        let action = req.action.as_deref().unwrap_or("status");
        let frame = match action {
            "on" => visca::power(addr, true),
            "off" => visca::power(addr, false),
            "status" => visca::inq_power(addr),
            other => return err_json(&anyhow::anyhow!("unknown action '{other}'; use on, off or status")),
        };
        match self.visca_cmd(transport, &frame).await {
            Ok(data) => {
                let on = visca::parse_power(&data);
                serde_json::json!({ "ok": true, "action": action, "power_on": on, "raw_hex": hex(&data) }).to_string()
            }
            Err(e) => err_json(&e),
        }
    }

    /// VISCA raw frame.
    #[tool(description = "Send a raw VISCA command frame as hex (without the 0xFF terminator) and return the raw completion bytes. Use for commands the structured tools do not cover. Example: '81010604' sends pan-tilt home.")]
    pub(crate) async fn ptzcam_visca_raw(&self, Parameters(req): Parameters<ViscaRawRequest>) -> String {
        let payload = match hex_decode(&req.frame) {
            Ok(b) => b,
            Err(e) => return err_json(&e),
        };
        if payload.is_empty() || payload.len() > 16 {
            return err_json(&anyhow::anyhow!("frame must be 1..=16 bytes of hex"));
        }
        let addr = req.address.unwrap_or(1);
        let frame = visca::frame(addr, &payload);
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &frame).await {
            Ok(data) => serde_json::json!({ "ok": true, "tx_hex": hex(&frame), "completion_hex": hex(&data) }).to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// VISCA pan-tilt drive (remote arrow buttons).
    #[tool(description = "Drive the camera continuously in a direction, like the remote's arrow buttons: up, down, left, right, or a diagonal (upleft, upright, downleft, downright). The camera moves for duration_ms (default 300) at the given speeds and then stops automatically. Pass direction 'stop' to halt an in-progress move immediately.")]
    pub(crate) async fn ptzcam_visca_drive(&self, Parameters(req): Parameters<ViscaDriveRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let ps = req.pan_speed.unwrap_or(12).clamp(1, 24);
        let ts = req.tilt_speed.unwrap_or(12).clamp(1, 24);
        let dir = match req.direction.as_str() {
            "stop" => visca::DIR_STOP,
            "up" => visca::DIR_UP,
            "down" => visca::DIR_DOWN,
            "left" => visca::DIR_LEFT,
            "right" => visca::DIR_RIGHT,
            "upleft" => visca::DIR_UP | visca::DIR_LEFT,
            "upright" => visca::DIR_UP | visca::DIR_RIGHT,
            "downleft" => visca::DIR_DOWN | visca::DIR_LEFT,
            "downright" => visca::DIR_DOWN | visca::DIR_RIGHT,
            other => return err_json(&anyhow::anyhow!("unknown direction '{other}'; use up, down, left, right, diagonals, or stop")),
        };
        let transport = req.transport.as_deref().unwrap_or("serial");
        let start = visca::pan_tilt_drive(addr, ps, ts, dir);
        let stop = visca::pan_tilt_drive(addr, 0, 0, visca::DIR_STOP);
        if let Err(e) = self.visca_cmd(transport, &start).await {
            return err_json(&e);
        }
        let duration = if req.direction == "stop" { 0 } else { req.duration_ms.unwrap_or(300).min(5000) };
        if duration > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(duration)).await;
        }
        match self.visca_cmd(transport, &stop).await {
            Ok(data) => serde_json::json!({
                "ok": true,
                "direction": req.direction,
                "duration_ms": duration,
                "completion_hex": hex(&data),
            })
            .to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// VISCA focus.
    #[tool(description = "Control focus over VISCA, matching the remote's Far/Near/Auto buttons: 'far' moves focus outward, 'near' inward, 'stop' halts, 'auto' enables autofocus, 'manual' disables it, 'absolute' sets a 20-bit focus position (focus param).")]
    pub(crate) async fn ptzcam_visca_focus(&self, Parameters(req): Parameters<ViscaFocusRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        let frame = match req.action.as_str() {
            "far" => visca::focus_far_near(addr, 0x02),
            "near" => visca::focus_far_near(addr, 0x03),
            "stop" => visca::focus_far_near(addr, 0x00),
            "auto" => visca::focus_auto_manual(addr, true),
            "manual" => visca::focus_auto_manual(addr, false),
            "absolute" => match req.focus {
                Some(f) => visca::focus_absolute(addr, f & 0xFFFFF),
                None => return err_json(&anyhow::anyhow!("action 'absolute' requires a focus value")),
            },
            other => return err_json(&anyhow::anyhow!("unknown action '{other}'; use far, near, stop, auto, manual or absolute")),
        };
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &frame).await {
            Ok(data) => serde_json::json!({ "ok": true, "action": req.action, "completion_hex": hex(&data) }).to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// VISCA reset.
    #[tool(description = "Send the camera's pan-tilt reset command, which returns it to the mechanically centered position — the remote's Reset button.")]
    pub(crate) async fn ptzcam_visca_reset(&self, Parameters(req): Parameters<ViscaAddrRequest>) -> String {
        let addr = req.address.unwrap_or(1);
        match self.visca_cmd(req.transport.as_deref().unwrap_or("serial"), &visca::pan_tilt_reset(addr)).await {
            Ok(data) => serde_json::json!({ "ok": true, "completion_hex": hex(&data) }).to_string(),
            Err(e) => err_json(&e),
        }
    }

    /// Calibration probe: move one control and return to origin.
    #[tool(description = "Calibration helper: move ONE control by `direction` * `amount`, wait for the motors to settle, report the position, then return to the starting position. Use this while the user watches the camera: for each of pan/tilt/zoom in both directions, run the probe and ask the user which physical way the camera moved. Record the answers in the calibration file (see the ptzcam-calibrate skill), then use ptzcam-move-dir for logical directions.")]
    pub(crate) async fn ptzcam_calibrate_probe(&self, Parameters(req): Parameters<CalibrateProbeRequest>) -> String {
        let mut b = match self.v4l2() {
            Ok(b) => b,
            Err(e) => return err_json(&e),
        };
        let (id, control) = match req.control.as_str() {
            "pan" => (v4l2::CID_PAN, "pan"),
            "tilt" => (v4l2::CID_TILT, "tilt"),
            "zoom" => (v4l2::CID_ZOOM, "zoom"),
            other => return err_json(&anyhow::anyhow!("unknown control '{other}'; use pan, tilt or zoom")),
        };
        let speed = req.speed.unwrap_or(12).clamp(1, 24);
        let start = match b.get(id) {
            Ok(v) => v,
            Err(e) => return err_json(&anyhow::anyhow!("read {control}: {e}")),
        };
        let amount = req.amount.unwrap_or(if control == "zoom" { 100 } else { 100000 });
        let target = start + req.direction.signum() * amount;

        let moved = match control {
            "pan" => v4l2::move_absolute(&mut b, Some(target), None, None, Some(speed), Some(speed)),
            "tilt" => v4l2::move_absolute(&mut b, None, Some(target), None, Some(speed), Some(speed)),
            _ => v4l2::move_absolute(&mut b, None, None, Some(target), None, None),
        };
        if let Err(e) = moved {
            return err_json(&anyhow::anyhow!("move {control}: {e}"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let moved_to = b.get(id).unwrap_or(target);

        // Return to the starting position.
        let _ = match control {
            "pan" => v4l2::move_absolute(&mut b, Some(start), None, None, Some(speed), Some(speed)),
            "tilt" => v4l2::move_absolute(&mut b, None, Some(start), None, Some(speed), Some(speed)),
            _ => v4l2::move_absolute(&mut b, None, None, Some(start), None, None),
        };
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let returned_to = b.get(id).unwrap_or(start);

        serde_json::json!({
            "ok": true,
            "control": control,
            "direction": req.direction.signum(),
            "start": start,
            "target": target,
            "moved_to": moved_to,
            "returned_to": returned_to,
        })
        .to_string()
    }

    /// Logical-direction move using the calibration file.
    #[tool(description = "Move the camera in a logical direction using the calibration file: up, down, left, right, zoom_in, zoom_out, or diagonals. Maps the direction through the calibration to the correct V4L2 control and sign, so 'up' moves up even on cameras with swapped or inverted axes. If the direction is not calibrated, run the ptzcam-calibrate procedure first.")]
    pub(crate) async fn ptzcam_move_dir(&self, Parameters(req): Parameters<MoveDirRequest>) -> String {
        let cal_path = req
            .calibration
            .as_ref()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| self.config.calibration_path.clone());
        let cal = match calibration::Calibration::load(&cal_path) {
            Ok(c) => c,
            Err(e) => return err_json(&e),
        };
        let mut b = match self.v4l2() {
            Ok(b) => b,
            Err(e) => return err_json(&e),
        };
        let cur = match v4l2::read_position(&mut b) {
            Ok(p) => p,
            Err(e) => return err_json(&anyhow::anyhow!("read position: {e}")),
        };
        let amount = req.amount.unwrap_or(80000);
        let target = match cal.target(&req.direction, amount, cur) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let speed = req.speed.unwrap_or(12).clamp(1, 24);
        if let Err(e) = v4l2::move_absolute(
            &mut b,
            Some(target.pan),
            Some(target.tilt),
            Some(target.zoom),
            Some(speed),
            Some(speed),
        ) {
            return err_json(&anyhow::anyhow!("move: {e}"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        match v4l2::read_position(&mut b) {
            Ok(pos) => serde_json::json!({ "ok": true, "direction": req.direction, "target": target, "position": pos }).to_string(),
            Err(e) => err_json(&anyhow::anyhow!("read position after move: {e}")),
        }
    }
}

#[tool_handler]
impl ServerHandler for PtzcamServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "PTZ camera control server. Two transports: V4L2 controls on the video node \
             (ptzcam_status, ptzcam_v4l2_status, ptzcam_v4l2_move) and Sony VISCA over serial \
             or IP (ptzcam_visca_inquiry, ptzcam_visca_pan_tilt, ptzcam_visca_drive, \
             ptzcam_visca_zoom, ptzcam_visca_focus, ptzcam_visca_home, ptzcam_visca_reset, \
             ptzcam_visca_preset, ptzcam_visca_power, ptzcam_visca_raw). \
             Calibration: ptzcam_calibrate_probe tests one axis (the user confirms the \
             physical direction), and ptzcam_move_dir moves in logical directions \
             (up/down/left/right/zoom) using the calibration file. \
             The VISCA tools mirror the camera remote: Home -> ptzcam_visca_home, Reset -> \
             ptzcam_visca_reset, arrows -> ptzcam_visca_drive, Zoom +/- -> ptzcam_visca_zoom \
             tele/wide, Far/Near/Auto -> ptzcam_visca_focus. \
             Typical flow: ptzcam_status to see what is available, ptzcam_visca_inquiry with \
             kind pan_tilt/zoom to read position, then move and confirm with another inquiry. \
             All values are in camera-specific units; the V4L2 ranges come from the device.",
        )
    }
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(s: &str) -> anyhow::Result<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() % 2 != 0 {
        return Err(anyhow::anyhow!("hex string must have an even number of digits"));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16)
                .map_err(|_| anyhow::anyhow!("invalid hex byte '{}'", &s[i..i + 2]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(hex(&[0x81, 0x01, 0x06, 0x04]), "81010604");
        assert_eq!(hex_decode("81 01 06 04").unwrap(), vec![0x81, 0x01, 0x06, 0x04]);
        assert_eq!(hex_decode("8101").unwrap(), vec![0x81, 0x01]);
        assert!(hex_decode("810").is_err());
        assert!(hex_decode("zz").is_err());
    }
}
