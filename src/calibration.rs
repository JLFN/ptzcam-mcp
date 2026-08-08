//! Camera axis calibration.
//!
//! Cheap PTZ cameras do not always honor the standard V4L2 axis convention
//! (pan + = right, tilt + = up): some swap axes or invert signs, so a
//! "tilt up" command can pan the camera. Calibration records which control
//! and sign actually produce each logical direction, after the user
//! confirms the physical movement.
//!
//! The mapping lives in a JSON file (default
//! `~/.config/ptzcam-mcp/calibration.json`, overridable with
//! `PTZCAM_CALIBRATION`):
//!
//! ```json
//! {
//!   "up":     { "control": "tilt", "sign": 1 },
//!   "down":   { "control": "tilt", "sign": -1 },
//!   "left":   { "control": "pan",  "sign": -1 },
//!   "right":  { "control": "pan",  "sign": 1 },
//!   "zoom_in":  { "control": "zoom", "sign": 1 },
//!   "zoom_out": { "control": "zoom", "sign": -1 }
//! }
//! ```

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// One logical direction mapped to a control and sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirCalibration {
    /// "pan", "tilt" or "zoom".
    pub control: String,
    /// +1 or -1: which way to move the control value.
    pub sign: i64,
}

/// The full mapping of logical directions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Calibration {
    pub up: Option<DirCalibration>,
    pub down: Option<DirCalibration>,
    pub left: Option<DirCalibration>,
    pub right: Option<DirCalibration>,
    pub zoom_in: Option<DirCalibration>,
    pub zoom_out: Option<DirCalibration>,
}

impl Calibration {
    /// Load from a JSON file; errors if the file is missing or malformed.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("read calibration {}: {e}", path.display()))?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Save to a JSON file, creating parent directories.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Look up one logical direction.
    pub fn entry(&self, direction: &str) -> Result<DirCalibration> {
        let e = match direction {
            "up" => &self.up,
            "down" => &self.down,
            "left" => &self.left,
            "right" => &self.right,
            "zoom_in" => &self.zoom_in,
            "zoom_out" => &self.zoom_out,
            other => return Err(anyhow::anyhow!("unknown direction '{other}'")),
        };
        e.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "direction '{direction}' is not calibrated; run the ptzcam-calibrate procedure"
            )
        })
    }

    /// Compute the target position for a logical direction (or diagonal)
    /// from the current position. `amount` is in device units.
    pub fn target(&self, direction: &str, amount: i64, cur: crate::v4l2::PanTiltZoom) -> Result<crate::v4l2::PanTiltZoom> {
        let dirs: Vec<&str> = match direction {
            "upleft" => vec!["up", "left"],
            "upright" => vec!["up", "right"],
            "downleft" => vec!["down", "left"],
            "downright" => vec!["down", "right"],
            d => vec![d],
        };
        let mut target = cur;
        for d in dirs {
            let e = self.entry(d)?;
            let a = if e.control == "zoom" { amount.max(1) } else { amount };
            match e.control.as_str() {
                "pan" => target.pan += e.sign * a,
                "tilt" => target.tilt += e.sign * a,
                "zoom" => target.zoom += e.sign * a,
                other => return Err(anyhow::anyhow!("calibration for '{d}' has unknown control '{other}'")),
            }
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4l2::PanTiltZoom;

    fn sample() -> Calibration {
        serde_json::from_str(
            r#"{
              "up":     { "control": "tilt", "sign": 1 },
              "down":   { "control": "tilt", "sign": -1 },
              "left":   { "control": "pan",  "sign": -1 },
              "right":  { "control": "pan",  "sign": 1 },
              "zoom_in":  { "control": "zoom", "sign": 1 },
              "zoom_out": { "control": "zoom", "sign": -1 }
            }"#,
        )
        .unwrap()
    }

    /// This camera is swapped: "up" actually pans (tilt + moves horizontally
    /// per the user's observation). The calibration records the truth.
    fn swapped() -> Calibration {
        serde_json::from_str(
            r#"{
              "up":     { "control": "pan",  "sign": -1 },
              "down":   { "control": "pan",  "sign": 1 },
              "left":   { "control": "tilt", "sign": 1 },
              "right":  { "control": "tilt", "sign": -1 },
              "zoom_in":  { "control": "zoom", "sign": 1 },
              "zoom_out": { "control": "zoom", "sign": -1 }
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ptzcam-cal-test-{}", std::process::id()));
        let path = dir.join("calibration.json");
        sample().save(&path).unwrap();
        let loaded = Calibration::load(&path).unwrap();
        assert_eq!(loaded, sample());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_errors() {
        assert!(Calibration::load(Path::new("/nonexistent/cal.json")).is_err());
    }

    #[test]
    fn entry_errors_when_uncalibrated() {
        let cal = Calibration::default();
        assert!(cal.entry("up").is_err());
        assert!(cal.entry("sideways").is_err());
    }

    #[test]
    fn target_uses_standard_mapping() {
        let cal = sample();
        let cur = PanTiltZoom { pan: 0, tilt: 0, zoom: 5 };
        let t = cal.target("up", 1000, cur).unwrap();
        assert_eq!(t, PanTiltZoom { pan: 0, tilt: 1000, zoom: 5 });
        let t = cal.target("left", 1000, cur).unwrap();
        assert_eq!(t, PanTiltZoom { pan: -1000, tilt: 0, zoom: 5 });
        let t = cal.target("zoom_in", 50, cur).unwrap();
        assert_eq!(t, PanTiltZoom { pan: 0, tilt: 0, zoom: 55 });
    }

    #[test]
    fn target_uses_swapped_mapping() {
        // The user observed "up" pans: the calibration maps up -> pan -1.
        let cal = swapped();
        let cur = PanTiltZoom { pan: 0, tilt: 0, zoom: 5 };
        let t = cal.target("up", 80000, cur).unwrap();
        assert_eq!(t.pan, -80000);
        assert_eq!(t.tilt, 0);
    }

    #[test]
    fn target_diagonals_compose() {
        let cal = sample();
        let cur = PanTiltZoom { pan: 0, tilt: 0, zoom: 5 };
        let t = cal.target("upleft", 1000, cur).unwrap();
        assert_eq!(t, PanTiltZoom { pan: -1000, tilt: 1000, zoom: 5 });
    }
}
