//! Native command-line interface.
//!
//! Every MCP tool is also a subcommand: [`CliCommand`] carries the same
//! parameters as the corresponding request struct, the subcommand calls the
//! existing tool handler directly, and the handler's returned JSON string is
//! printed to stdout. Tool logic is not duplicated here; this module only
//! maps arguments and prints.
//!
//! With no subcommand the binary keeps its original behaviour: an MCP server
//! on stdio. `Cli::parse` is therefore called before anything else, and the
//! stdio server runs only when `command` is `None`.
//!
//! Configuration still comes from the environment (`PTZCAM_V4L2_DEVICE`,
//! `PTZCAM_SERIAL_PORT`, `PTZCAM_SERIAL_BAUD`, `PTZCAM_IP_HOST`,
//! `PTZCAM_IP_PORT`, `PTZCAM_CALIBRATION`), exactly as for the stdio server.

use clap::{Parser, Subcommand};

use crate::{
    CalibrateProbeRequest, EmptyRequest, MoveDirRequest, PtzcamServer, V4l2MoveRequest,
    ViscaAddrRequest, ViscaBaseRequest, ViscaDriveRequest, ViscaFocusRequest, ViscaPanTiltRequest,
    ViscaPowerRequest, ViscaPresetRequest, ViscaRawRequest, ViscaZoomRequest,
};
use rmcp::handler::server::wrapper::Parameters;

/// Top-level command line. `command: None` means "serve MCP over stdio".
#[derive(Debug, Parser)]
#[command(
    name = "ptzcam-mcp",
    version,
    about = "PTZ camera control: MCP server on stdio by default, or a one-shot subcommand",
    long_about = "PTZ camera control over V4L2 and Sony VISCA.\n\n\
        With no subcommand the binary serves MCP over stdio, which is how \
        ~/.opengrok/config.toml runs it. Each subcommand below runs one tool \
        once and prints the same JSON the tool returns, without an MCP client."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<CliCommand>,
}

/// Shared VISCA options: every VISCA tool takes a camera address and a
/// transport.
#[derive(Debug, clap::Args)]
pub struct ViscaArgs {
    /// VISCA camera address 1..=7 (default 1)
    #[arg(long)]
    pub address: Option<u8>,
    /// Transport: "serial" (default) or "ip" (requires PTZCAM_IP_HOST)
    #[arg(long)]
    pub transport: Option<String>,
}

/// One subcommand per MCP tool, in the order the tools are declared in
/// `lib.rs`. Names are the tool names with underscores replaced by hyphens.
#[derive(Debug, Subcommand)]
pub enum CliCommand {
    /// Overall state: transports, V4L2 position and ranges
    PtzcamStatus,

    /// Read the V4L2 pan/tilt/zoom position and the device ranges
    PtzcamV4l2Status,

    /// Absolute V4L2 move; provide only the axes to change
    PtzcamV4l2Move {
        /// Absolute pan position in V4L2 units (e.g. -612000..612000)
        #[arg(long, allow_hyphen_values = true)]
        pan: Option<i64>,
        /// Absolute tilt position in V4L2 units (e.g. -324000..324000)
        #[arg(long, allow_hyphen_values = true)]
        tilt: Option<i64>,
        /// Absolute zoom position in V4L2 units (e.g. 5..750)
        #[arg(long)]
        zoom: Option<i64>,
        /// Pan speed 1..=24
        #[arg(long)]
        pan_speed: Option<i64>,
        /// Tilt speed 1..=24
        #[arg(long)]
        tilt_speed: Option<i64>,
    },

    /// Read-only VISCA inquiry: power, zoom, pan_tilt or version
    PtzcamViscaInquiry {
        /// Inquiry kind: power, zoom, pan_tilt, version
        #[arg(long)]
        kind: String,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// VISCA pan/tilt move, absolute (default) or relative
    PtzcamViscaPanTilt {
        /// 16-bit signed pan target (absolute) or offset (relative)
        #[arg(long, allow_hyphen_values = true)]
        pan: i16,
        /// 16-bit signed tilt target (absolute) or offset (relative)
        #[arg(long, allow_hyphen_values = true)]
        tilt: i16,
        /// Move mode: "absolute" (default) or "relative"
        #[arg(long)]
        mode: Option<String>,
        /// Pan speed 1..=24 (default 12)
        #[arg(long)]
        pan_speed: Option<u8>,
        /// Tilt speed 1..=24 (default 12)
        #[arg(long)]
        tilt_speed: Option<u8>,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// VISCA zoom: absolute (20-bit), tele, wide or stop
    PtzcamViscaZoom {
        /// Zoom mode: "absolute", "tele", "wide", or "stop"
        #[arg(long)]
        mode: String,
        /// 20-bit zoom position, required for mode "absolute"
        #[arg(long)]
        zoom: Option<u32>,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Send the camera to its pan/tilt home position
    PtzcamViscaHome {
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Manage VISCA presets: set, recall or clear
    PtzcamViscaPreset {
        /// Operation: "set", "recall", or "clear"
        #[arg(long)]
        op: String,
        /// Preset number 0..=255 (camera-dependent)
        #[arg(long)]
        preset: u8,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Camera power over VISCA: on, off or status (default)
    PtzcamViscaPower {
        /// Action: "on", "off", or "status" (default status)
        #[arg(long)]
        action: Option<String>,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Send a raw VISCA frame as hex (without the 0xFF terminator)
    PtzcamViscaRaw {
        /// Hex frame, e.g. "81010604" for pan-tilt home
        #[arg(long)]
        frame: String,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Continuous directional drive, like the remote's arrow buttons
    PtzcamViscaDrive {
        /// up, down, left, right, a diagonal, or "stop"
        #[arg(long)]
        direction: String,
        /// Pan speed 1..=24 (default 12)
        #[arg(long)]
        pan_speed: Option<u8>,
        /// Tilt speed 1..=24 (default 12)
        #[arg(long)]
        tilt_speed: Option<u8>,
        /// Hold time in milliseconds (default 300, capped at 5000)
        #[arg(long)]
        duration_ms: Option<u64>,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Focus over VISCA: far, near, stop, auto, manual or absolute
    PtzcamViscaFocus {
        /// far, near, stop, auto, manual, or absolute
        #[arg(long)]
        action: String,
        /// 20-bit focus position, required for action "absolute"
        #[arg(long)]
        focus: Option<u32>,
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Send the camera's pan-tilt reset command
    PtzcamViscaReset {
        #[command(flatten)]
        visca: ViscaArgs,
    },

    /// Calibration helper: move one control, report, and return to origin
    PtzcamCalibrateProbe {
        /// Control to probe: pan, tilt, or zoom
        #[arg(long)]
        control: String,
        /// Direction: 1 (increase the value) or -1 (decrease it)
        #[arg(long, allow_hyphen_values = true)]
        direction: i64,
        /// Distance in device units (default 200 pan/tilt, 100 zoom)
        #[arg(long)]
        amount: Option<i64>,
        /// Pan/tilt speed 1..=24 (default 12)
        #[arg(long)]
        speed: Option<i64>,
        /// Transport: "visca" (default) or "v4l2"
        #[arg(long)]
        transport: Option<String>,
        /// VISCA camera address 1..=7 (default 1)
        #[arg(long)]
        address: Option<u8>,
    },

    /// Move in a logical direction through the calibration file
    PtzcamMoveDir {
        /// up, down, left, right, zoom_in, zoom_out, or a diagonal
        #[arg(long)]
        direction: String,
        /// Distance in device units (default 80000 pan/tilt, 50 zoom)
        #[arg(long)]
        amount: Option<i64>,
        /// Pan/tilt speed 1..=24 (default 12)
        #[arg(long)]
        speed: Option<i64>,
        /// Calibration file path (default $HOME/.config/ptzcam-mcp/calibration.json)
        #[arg(long)]
        calibration: Option<String>,
        /// Transport: "visca" (default) or "v4l2"
        #[arg(long)]
        transport: Option<String>,
        /// VISCA camera address 1..=7 (default 1)
        #[arg(long)]
        address: Option<u8>,
    },
}

/// Run one subcommand against a fresh server and print the handler's JSON.
///
/// Returns `Err` when the handler's JSON carries a top-level `error` field.
/// The JSON has already been printed at that point, so the caller should
/// only translate the error into a non-zero exit status, not print it again.
pub async fn run(command: CliCommand) -> anyhow::Result<()> {
    let server = PtzcamServer::new();
    let out = match command {
        CliCommand::PtzcamStatus => server.ptzcam_status(Parameters(EmptyRequest {})).await,
        CliCommand::PtzcamV4l2Status => {
            server.ptzcam_v4l2_status(Parameters(EmptyRequest {})).await
        }
        CliCommand::PtzcamV4l2Move {
            pan,
            tilt,
            zoom,
            pan_speed,
            tilt_speed,
        } => {
            server
                .ptzcam_v4l2_move(Parameters(V4l2MoveRequest {
                    pan,
                    tilt,
                    zoom,
                    pan_speed,
                    tilt_speed,
                }))
                .await
        }
        CliCommand::PtzcamViscaInquiry { kind, visca } => {
            server
                .ptzcam_visca_inquiry(Parameters(ViscaBaseRequest {
                    kind,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaPanTilt {
            pan,
            tilt,
            mode,
            pan_speed,
            tilt_speed,
            visca,
        } => {
            server
                .ptzcam_visca_pan_tilt(Parameters(ViscaPanTiltRequest {
                    mode,
                    pan_speed,
                    tilt_speed,
                    pan,
                    tilt,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaZoom { mode, zoom, visca } => {
            server
                .ptzcam_visca_zoom(Parameters(ViscaZoomRequest {
                    mode,
                    zoom,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaHome { visca } => {
            server
                .ptzcam_visca_home(Parameters(ViscaAddrRequest {
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaPreset { op, preset, visca } => {
            server
                .ptzcam_visca_preset(Parameters(ViscaPresetRequest {
                    op,
                    preset,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaPower { action, visca } => {
            server
                .ptzcam_visca_power(Parameters(ViscaPowerRequest {
                    action,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaRaw { frame, visca } => {
            server
                .ptzcam_visca_raw(Parameters(ViscaRawRequest {
                    frame,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaDrive {
            direction,
            pan_speed,
            tilt_speed,
            duration_ms,
            visca,
        } => {
            server
                .ptzcam_visca_drive(Parameters(ViscaDriveRequest {
                    direction,
                    pan_speed,
                    tilt_speed,
                    duration_ms,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaFocus {
            action,
            focus,
            visca,
        } => {
            server
                .ptzcam_visca_focus(Parameters(ViscaFocusRequest {
                    action,
                    focus,
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamViscaReset { visca } => {
            server
                .ptzcam_visca_reset(Parameters(ViscaAddrRequest {
                    address: visca.address,
                    transport: visca.transport,
                }))
                .await
        }
        CliCommand::PtzcamCalibrateProbe {
            control,
            direction,
            amount,
            speed,
            transport,
            address,
        } => {
            server
                .ptzcam_calibrate_probe(Parameters(CalibrateProbeRequest {
                    control,
                    direction,
                    amount,
                    speed,
                    transport,
                    address,
                }))
                .await
        }
        CliCommand::PtzcamMoveDir {
            direction,
            amount,
            speed,
            calibration,
            transport,
            address,
        } => {
            server
                .ptzcam_move_dir(Parameters(MoveDirRequest {
                    direction,
                    amount,
                    speed,
                    calibration,
                    transport,
                    address,
                }))
                .await
        }
    };

    println!("{out}");
    if tool_error(&out).is_some() {
        anyhow::bail!("the tool reported an error");
    }
    Ok(())
}

/// The top-level `error` field of a handler's JSON reply, if there is one.
///
/// Only a parsed object with an `error` key counts: `ptzcam-status` reports
/// `v4l2_open_error` as a normal field and must not be treated as a failure.
fn tool_error(reply: &str) -> Option<String> {
    match serde_json::from_str::<serde_json::Value>(reply) {
        Ok(serde_json::Value::Object(map)) => map
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// clap's own consistency check: unique names, valid arg shapes.
    #[test]
    fn cli_is_well_formed() {
        Cli::command().debug_assert();
    }

    /// Every MCP tool must have a subcommand. The tool names come from the
    /// `#[tool]` handlers in lib.rs; the count is asserted there as well so a
    /// new tool cannot be added without a subcommand here.
    #[test]
    fn every_tool_has_a_subcommand() {
        let cli = Cli::command();
        let names: Vec<String> = cli
            .get_subcommands()
            .map(|c| c.get_name().to_string())
            .collect();
        let expected = [
            "ptzcam-status",
            "ptzcam-v4l2-status",
            "ptzcam-v4l2-move",
            "ptzcam-visca-inquiry",
            "ptzcam-visca-pan-tilt",
            "ptzcam-visca-zoom",
            "ptzcam-visca-home",
            "ptzcam-visca-preset",
            "ptzcam-visca-power",
            "ptzcam-visca-raw",
            "ptzcam-visca-drive",
            "ptzcam-visca-focus",
            "ptzcam-visca-reset",
            "ptzcam-calibrate-probe",
            "ptzcam-move-dir",
        ];
        assert_eq!(names.len(), expected.len(), "subcommands: {names:?}");
        for name in expected {
            assert!(names.iter().any(|n| n == name), "missing subcommand {name}");
        }
    }

    /// A tool error is the top-level `error` key, not any field that happens
    /// to mention an error.
    #[test]
    fn tool_error_detects_only_the_error_key() {
        assert_eq!(
            tool_error(r#"{"error":"open /dev/video2: no such device"}"#).as_deref(),
            Some("open /dev/video2: no such device")
        );
        assert_eq!(
            tool_error(r#"{"v4l2_device":"/dev/video2","v4l2_open_error":null}"#),
            None
        );
        assert_eq!(tool_error("not json"), None);
    }

    /// The parser accepts the no-subcommand form, which the stdio server
    /// relies on.
    #[test]
    fn no_arguments_means_stdio() {
        let cli = Cli::try_parse_from(["ptzcam-mcp"]).expect("parses with no arguments");
        assert!(cli.command.is_none());
    }

    /// Negative axis values are ordinary values, not flags. Without
    /// allow_hyphen_values clap rejects "-612000" as an unknown argument,
    /// which would make every left/down move unusable from the shell.
    #[test]
    fn negative_positions_parse() {
        let cli = Cli::try_parse_from([
            "ptzcam-mcp",
            "ptzcam-v4l2-move",
            "--pan",
            "-612000",
            "--tilt",
            "-324000",
        ])
        .expect("negative V4L2 positions parse");
        match cli.command {
            Some(CliCommand::PtzcamV4l2Move { pan, tilt, .. }) => {
                assert_eq!(pan, Some(-612000));
                assert_eq!(tilt, Some(-324000));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let cli = Cli::try_parse_from([
            "ptzcam-mcp",
            "ptzcam-visca-pan-tilt",
            "--pan",
            "-1000",
            "--tilt",
            "500",
        ])
        .expect("negative VISCA pan parses");
        match cli.command {
            Some(CliCommand::PtzcamViscaPanTilt { pan, tilt, .. }) => {
                assert_eq!(pan, -1000);
                assert_eq!(tilt, 500);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
