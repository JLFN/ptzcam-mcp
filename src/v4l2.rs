//! V4L2 pan/tilt/zoom backend.
//!
//! PTZ-capable UVC cameras expose pan, tilt and zoom as V4L2 controls on the
//! video node. This module reads and writes those controls via the
//! `VIDIOC_G_EXT_CTRLS` / `VIDIOC_S_EXT_CTRLS` ioctls, querying each
//! control's min/max range first and clamping requested values.
//!
//! All hardware access sits behind the [`ControlBackend`] trait so the move
//! logic is unit-testable with an in-memory mock.

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;

/// V4L2 camera-class control ids.
pub const CID_PAN: u32 = 0x009a0908;
pub const CID_TILT: u32 = 0x009a0909;
pub const CID_ZOOM: u32 = 0x009a090d;
pub const CID_PAN_SPEED: u32 = 0x009a0920;
pub const CID_TILT_SPEED: u32 = 0x009a0921;

// ioctl numbers: _IOWR('V', 71/72, struct v4l2_ext_controls). The struct is
// 32 bytes (three u32s + two i32 reserved + an 8-byte pointer with padding),
// so the size field is 0x20; a wrong size makes the kernel reject with
// ENOTTY. Verified against a C program compiled with the kernel headers.
const VIDIOC_G_EXT_CTRLS: libc::c_ulong = 0xc0205647;
const VIDIOC_S_EXT_CTRLS: libc::c_ulong = 0xc0205648;
// _IOWR('V', 103, struct v4l2_query_ext_ctrl) — 232 bytes on modern kernels
// (fields up to dims[V4L2_CTRL_MAX_DIMS] and reserved[32]).
const VIDIOC_QUERY_EXT_CTRL: libc::c_ulong = 0xc0e85667;

/// Mirrors the kernel's `struct v4l2_ext_control` byte-for-byte: 20 bytes
/// with the value union at offset 12. The kernel header packs the union
/// (__s32 value / __s64 value64 / pointer) with no 8-byte padding, so a
/// plain `#[repr(C)]` struct with an `i64` would misplace it (Rust would
/// pad to offset 16). We split value64 into two i32 halves to match.
#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2ExtControl {
    id: u32,
    size: u32,
    reserved2: u32,
    /// Low 32 bits of the value union (__s32 value; the kernel writes the
    /// control value here for 32-bit controls).
    value: i32,
    /// High 32 bits of value64 (offset 16; only meaningful for 64-bit
    /// controls and when set via S_EXT_CTRLS).
    value64_hi: i32,
}

impl V4l2ExtControl {
    fn new(id: u32) -> Self {
        Self {
            id,
            size: 0,
            reserved2: 0,
            value: 0,
            value64_hi: 0,
        }
    }

    /// Read the value the kernel returned (32-bit controls populate `value`).
    fn get_value(&self) -> i64 {
        self.value as i64
    }

    /// Set the value, writing both halves so 32-bit and 64-bit controls work.
    fn set_value(&mut self, v: i64) {
        self.value = v as i32;
        self.value64_hi = (v >> 32) as i32;
    }
}

#[repr(C)]
struct V4l2ExtControls {
    which: u32,
    count: u32,
    error_idx: u32,
    reserved: [i32; 2],
    controls: *mut V4l2ExtControl,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2QueryExtCtrl {
    id: u32,
    type_: u32,
    name: [u8; 32],
    minimum: i64,
    maximum: i64,
    step: u64,
    default_value: i64,
    flags: u32,
    elem_size: u32,
    elems: u32,
    nr_of_dims: u32,
    dims: [u32; 4],
    reserved: [u32; 32],
}

impl V4l2QueryExtCtrl {
    fn new(id: u32) -> Self {
        Self {
            id,
            type_: 0,
            name: [0; 32],
            minimum: 0,
            maximum: 0,
            step: 0,
            default_value: 0,
            flags: 0,
            elem_size: 0,
            elems: 0,
            nr_of_dims: 0,
            dims: [0; 4],
            reserved: [0; 32],
        }
    }
}

/// A control's range, queried from the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlRange {
    pub min: i64,
    pub max: i64,
}

/// Current PTZ position snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct PanTiltZoom {
    pub pan: i64,
    pub tilt: i64,
    pub zoom: i64,
}

/// Backend that reads and writes V4L2 controls. Mocked in tests.
pub trait ControlBackend {
    fn get(&mut self, id: u32) -> io::Result<i64>;
    fn set(&mut self, id: u32, value: i64) -> io::Result<()>;
    fn range(&mut self, id: u32) -> io::Result<ControlRange>;
}

/// Real backend talking to a V4L2 device node via ioctls.
pub struct V4l2Backend {
    file: File,
}

impl V4l2Backend {
    /// Open a video node (e.g. /dev/video2) read-write. The handle is kept
    /// alive for the lifetime of the backend so the fd stays valid.
    pub fn open(device: &str) -> io::Result<Self> {
        let file = File::options().read(true).write(true).open(device)?;
        Ok(Self { file })
    }

    fn query(&self, id: u32) -> io::Result<V4l2QueryExtCtrl> {
        let mut q = V4l2QueryExtCtrl::new(id);
        let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), VIDIOC_QUERY_EXT_CTRL, &mut q as *mut _ as *mut libc::c_void) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(q)
    }
}

impl ControlBackend for V4l2Backend {
    fn get(&mut self, id: u32) -> io::Result<i64> {
        let mut ctrl = V4l2ExtControl::new(id);
        let mut ctrls = V4l2ExtControls {
            which: 0,
            count: 1,
            error_idx: u32::MAX,
            reserved: [0; 2],
            controls: &mut ctrl as *mut V4l2ExtControl,
        };
        let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), VIDIOC_G_EXT_CTRLS, &mut ctrls as *mut _ as *mut libc::c_void) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(ctrl.get_value())
    }

    fn set(&mut self, id: u32, value: i64) -> io::Result<()> {
        let mut ctrl = V4l2ExtControl::new(id);
        ctrl.set_value(value);
        let mut ctrls = V4l2ExtControls {
            which: 0,
            count: 1,
            error_idx: u32::MAX,
            reserved: [0; 2],
            controls: &mut ctrl as *mut V4l2ExtControl,
        };
        let rc = unsafe { libc::ioctl(self.file.as_raw_fd(), VIDIOC_S_EXT_CTRLS, &mut ctrls as *mut _ as *mut libc::c_void) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn range(&mut self, id: u32) -> io::Result<ControlRange> {
        let q = self.query(id)?;
        Ok(ControlRange {
            min: q.minimum,
            max: q.maximum,
        })
    }
}

/// Read the current pan/tilt/zoom via a backend.
///
/// Treat the result as a register read, not as a position measurement. On the
/// UVC camera this project was verified against (Huawei `12d1:4321`), the pan,
/// tilt and zoom controls accept and echo any value in their declared range
/// without moving the lens: writing pan 612000, -612000, tilt 324000, -324000,
/// zoom 750 and zoom 5 left the camera's own VISCA pan/tilt inquiry at 0/0 and
/// its zoom inquiry unchanged, and the captured frames were unchanged apart
/// from sensor noise. The VISCA inquiry is the authoritative position source on
/// that hardware; see `PtzcamServer::read_visca_position`.
pub fn read_position(b: &mut dyn ControlBackend) -> io::Result<PanTiltZoom> {
    Ok(PanTiltZoom {
        pan: b.get(CID_PAN)?,
        tilt: b.get(CID_TILT)?,
        zoom: b.get(CID_ZOOM)?,
    })
}

/// Clamp a value into a range.
pub fn clamp(v: i64, r: ControlRange) -> i64 {
    v.clamp(r.min, r.max)
}

/// Apply an absolute move request: set any of pan/tilt/zoom (with optional
/// pan/tilt speed), clamping each value to the device range. Returns the
/// resulting position read back from the device.
///
/// `pan_speed` / `tilt_speed` are 1..=24 V4L2 pan/tilt speed values; when
/// None the current speed control is left untouched.
pub fn move_absolute(
    b: &mut dyn ControlBackend,
    pan: Option<i64>,
    tilt: Option<i64>,
    zoom: Option<i64>,
    pan_speed: Option<i64>,
    tilt_speed: Option<i64>,
) -> io::Result<PanTiltZoom> {
    if let Some(s) = pan_speed {
        b.set(CID_PAN_SPEED, s)?;
    }
    if let Some(s) = tilt_speed {
        b.set(CID_TILT_SPEED, s)?;
    }
    if let Some(v) = pan {
        let r = b.range(CID_PAN)?;
        b.set(CID_PAN, clamp(v, r))?;
    }
    if let Some(v) = tilt {
        let r = b.range(CID_TILT)?;
        b.set(CID_TILT, clamp(v, r))?;
    }
    if let Some(v) = zoom {
        let r = b.range(CID_ZOOM)?;
        b.set(CID_ZOOM, clamp(v, r))?;
    }
    read_position(b)
}

/// Ranges of the three main controls, for reporting.
pub fn read_ranges(b: &mut dyn ControlBackend) -> io::Result<serde_json::Value> {
    Ok(serde_json::json!({
        "pan":  range_json(b, CID_PAN)?,
        "tilt": range_json(b, CID_TILT)?,
        "zoom": range_json(b, CID_ZOOM)?,
    }))
}

fn range_json(b: &mut dyn ControlBackend, id: u32) -> io::Result<serde_json::Value> {
    let r = b.range(id)?;
    Ok(serde_json::json!({ "min": r.min, "max": r.max }))
}

#[cfg(test)]
pub mod mock {
    use super::*;
    use std::collections::HashMap;

    /// In-memory backend for tests.
    pub struct MockBackend {
        pub values: HashMap<u32, i64>,
        pub ranges: HashMap<u32, ControlRange>,
        pub writes: Vec<(u32, i64)>,
    }

    impl MockBackend {
        pub fn new() -> Self {
            Self {
                values: HashMap::new(),
                ranges: HashMap::from([
                    (CID_PAN, ControlRange { min: -612000, max: 612000 }),
                    (CID_TILT, ControlRange { min: -324000, max: 324000 }),
                    (CID_ZOOM, ControlRange { min: 5, max: 750 }),
                    (CID_PAN_SPEED, ControlRange { min: 0, max: 24 }),
                    (CID_TILT_SPEED, ControlRange { min: 0, max: 24 }),
                ]),
                writes: Vec::new(),
            }
        }

        pub fn at(&mut self, pan: i64, tilt: i64, zoom: i64) -> &mut Self {
            self.values.insert(CID_PAN, pan);
            self.values.insert(CID_TILT, tilt);
            self.values.insert(CID_ZOOM, zoom);
            self
        }
    }

    impl ControlBackend for MockBackend {
        fn get(&mut self, id: u32) -> io::Result<i64> {
            Ok(self.values.get(&id).copied().unwrap_or(0))
        }
        fn set(&mut self, id: u32, value: i64) -> io::Result<()> {
            self.writes.push((id, value));
            self.values.insert(id, value);
            Ok(())
        }
        fn range(&mut self, id: u32) -> io::Result<ControlRange> {
            self.ranges.get(&id).copied().ok_or_else(|| io::Error::new(io::ErrorKind::Other, "no range"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::mock::MockBackend;

    #[test]
    fn clamp_bounds_values() {
        let r = ControlRange { min: -100, max: 100 };
        assert_eq!(clamp(-500, r), -100);
        assert_eq!(clamp(500, r), 100);
        assert_eq!(clamp(42, r), 42);
    }

    #[test]
    fn move_absolute_sets_and_clamps() {
        let mut b = MockBackend::new();
        b.at(0, 0, 100);
        let pos = move_absolute(&mut b, Some(999999), Some(-999999), Some(9999), Some(24), Some(12)).unwrap();
        assert_eq!(pos.pan, 612000);
        assert_eq!(pos.tilt, -324000);
        assert_eq!(pos.zoom, 750);
        // speed controls written first
        assert_eq!(b.writes[0], (CID_PAN_SPEED, 24));
        assert_eq!(b.writes[1], (CID_TILT_SPEED, 12));
    }

    #[test]
    fn move_absolute_partial_update_keeps_others() {
        let mut b = MockBackend::new();
        b.at(100, -50, 200);
        let pos = move_absolute(&mut b, None, None, Some(300), None, None).unwrap();
        assert_eq!(pos.pan, 100);
        assert_eq!(pos.tilt, -50);
        assert_eq!(pos.zoom, 300);
        assert_eq!(b.writes.len(), 1);
        assert_eq!(b.writes[0], (CID_ZOOM, 300));
    }

    #[test]
    fn read_position_snapshots_all_three() {
        let mut b = MockBackend::new();
        b.at(1, 2, 3);
        assert_eq!(read_position(&mut b).unwrap(), PanTiltZoom { pan: 1, tilt: 2, zoom: 3 });
    }

    /// Kernel struct layouts are load-bearing: an `#[repr(C)]` `i64` would
    /// pad `v4l2_ext_control` to 24 bytes and misplace the value union, which
    /// makes every control read/write silently wrong (values of 0). Pin the
    /// exact sizes and offsets here; verified against a C program compiled
    /// with the kernel headers.
    #[test]
    fn v4l2_struct_layouts_match_kernel() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<V4l2ExtControl>(), 20);
        assert_eq!(offset_of!(V4l2ExtControl, id), 0);
        assert_eq!(offset_of!(V4l2ExtControl, size), 4);
        assert_eq!(offset_of!(V4l2ExtControl, value), 12);
        assert_eq!(offset_of!(V4l2ExtControl, value64_hi), 16);

        assert_eq!(size_of::<V4l2ExtControls>(), 32);
        assert_eq!(offset_of!(V4l2ExtControls, controls), 24);

        assert_eq!(size_of::<V4l2QueryExtCtrl>(), 232);
        assert_eq!(offset_of!(V4l2QueryExtCtrl, minimum), 40);
    }

    #[test]
    fn ext_control_value_roundtrip() {
        let mut c = V4l2ExtControl::new(0x009a0908);
        c.set_value(150000);
        assert_eq!(c.value, 150000);
        assert_eq!(c.get_value(), 150000);
        c.set_value(-324000);
        assert_eq!(c.get_value(), -324000);
        // 64-bit value low/high halves
        c.set_value(0x1_2345_6789);
        assert_eq!(c.value, 0x2345_6789);
        assert_eq!(c.value64_hi, 1);
    }
}
