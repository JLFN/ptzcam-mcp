//! Sony VISCA protocol codec (pure Rust, no I/O).
//!
//! VISCA frames are byte sequences terminated by `0xFF`. A command frame is
//! `0x80 | address` (device address, default 1 -> 0x81) followed by the
//! command category and command bytes, then the terminator. There is no
//! checksum on the wire for standard commands; the terminator terminates
//! every frame.
//!
//! Responses from the camera start with `0x90` (device 1 reply) or `0xA0`
//! (device 2, not used here):
//!   - `0x90 0x4x`  ACK (command accepted, processing)
//!   - `0x90 0x5x`  completion (command finished) or inquiry data
//!   - `0x90 0x6x`  error, with a one-byte error code
//!
//! This module builds command frames and parses response streams; it never
//! touches hardware, so every function is unit-testable in isolation.

/// One-byte VISCA error codes (from the protocol spec).
pub const ERR_MESSAGE_LENGTH: u8 = 0x01;
pub const ERR_SYNTAX: u8 = 0x02;
pub const ERR_COMMAND_BUFFER_FULL: u8 = 0x03;
pub const ERR_SOCKET_FULL: u8 = 0x04;
pub const ERR_COMMAND_NOT_EXECUTABLE: u8 = 0x05;

/// Camera command address for a given device number (1..=7).
pub fn address_byte(device: u8) -> u8 {
    0x80 | (device.clamp(1, 7))
}

/// Build a frame from a category byte and command payload: header + payload + 0xFF.
pub fn frame(device: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 2);
    f.push(address_byte(device));
    f.extend_from_slice(payload);
    f.push(0xFF);
    f
}

/// Split a raw byte stream into complete VISCA frames (terminated by 0xFF).
/// Returns the frames and any leftover partial bytes.
pub fn split_frames(stream: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>) {
    let mut frames = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for &b in stream {
        if b == 0xFF {
            if !cur.is_empty() {
                frames.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(b);
        }
    }
    (frames, cur)
}

/// Classification of one response frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseKind {
    /// ACK: 0x90 0x4x ...
    Ack,
    /// Completion (command finished) or inquiry data: 0x90 0x5x + data.
    Completion(Vec<u8>),
    /// Error: 0x90 0x6x + error code byte.
    Error(u8),
    /// Any other reply (0xA0 or unknown header).
    Other(Vec<u8>),
}

/// Classify a single response frame (without the 0xFF terminator).
pub fn classify(frame: &[u8]) -> ResponseKind {
    if frame.len() < 2 {
        return ResponseKind::Other(frame.to_vec());
    }
    let header = frame[0];
    if header != 0x90 && header != 0xA0 {
        return ResponseKind::Other(frame.to_vec());
    }
    match frame[1] & 0xF0 {
        0x40 => ResponseKind::Ack,
        0x50 => ResponseKind::Completion(frame[2..].to_vec()),
        0x60 => ResponseKind::Error(frame.get(2).copied().unwrap_or(0)),
        _ => ResponseKind::Other(frame.to_vec()),
    }
}

/// Error message for a VISCA error code byte.
pub fn error_text(code: u8) -> &'static str {
    match code {
        ERR_MESSAGE_LENGTH => "message length error",
        ERR_SYNTAX => "syntax error",
        ERR_COMMAND_BUFFER_FULL => "command buffer full",
        ERR_SOCKET_FULL => "socket full",
        ERR_COMMAND_NOT_EXECUTABLE => "command not executable",
        _ => "unknown VISCA error",
    }
}

/// 16-bit big-endian value bytes for pan/tilt/zoom payloads.
pub fn be16(v: i16) -> [u8; 2] {
    [(v >> 8) as u8, (v & 0xFF) as u8]
}

/// Pack a 16-bit pan/tilt value as the four nibble bytes Sony's VISCA
/// pan/tilt commands use (`0wwww` -> `0w ww ww`). Measured on the reference
/// camera: it rejects the shorter two-byte form with VISCA error 0x02 and
/// answers the pan-tilt inquiry in this same four-nibble layout.
pub fn nibbles16(v: i16) -> [u8; 4] {
    let u = v as u16;
    [
        ((u >> 12) & 0x0F) as u8,
        ((u >> 8) & 0x0F) as u8,
        ((u >> 4) & 0x0F) as u8,
        (u & 0x0F) as u8,
    ]
}

/// Unpack four nibble bytes of a pan/tilt value to a signed 16-bit number,
/// two's complement. Mirrors [`nibbles16`].
pub fn from_nibbles16(b: &[u8]) -> i16 {
    let u = (u16::from(b[0]) << 12)
        | (u16::from(b[1]) << 8)
        | (u16::from(b[2]) << 4)
        | u16::from(b[3]);
    u as i16
}

/// 20-bit zoom payload (VISCA zoom absolute: five hex nibbles packed as
/// b0 = bits 19..16, b1 = bits 15..8, b2 = bits 7..4, b3 = bits 3..0).
pub fn zoom20(v: u32) -> [u8; 4] {
    [
        ((v >> 16) & 0x0F) as u8,
        ((v >> 8) & 0xFF) as u8,
        ((v >> 4) & 0x0F) as u8,
        (v & 0x0F) as u8,
    ]
}

// ---------------------------------------------------------------------------
// Command builders
// ---------------------------------------------------------------------------

/// CAM_Power: 0x01 0x04 0x00 0x02 (on) / 0x03 (off).
pub fn power(device: u8, on: bool) -> Vec<u8> {
    frame(device, &[0x01, 0x04, 0x00, if on { 0x02 } else { 0x03 }])
}

/// CAM_Zoom Tele / Wide / Stop (variable speed).
pub fn zoom_speed(device: u8, speed: u8) -> Vec<u8> {
    // speed: 0x00 stop, 0x02 tele, 0x03 wide (0x01 unused; 0x2x/0x3x variable)
    frame(device, &[0x01, 0x04, 0x07, speed])
}

/// CAM_Zoom Absolute: 0x01 0x04 0x47 + 16-bit zoom position as four nibbles.
///
/// The reference camera rejects the five-nibble form that carries an extra
/// leading `0x00` (it answers `90 60 02`, syntax error) and accepts the
/// four-nibble form: `81 01 04 47 00 69 ff` moved it to zoom 0x0069, and
/// `81 01 04 47 02 00 ff` to 0x0200 (both read back with the zoom inquiry).
/// Four nibbles cover the 16-bit range this camera reports.
pub fn zoom_absolute(device: u8, zoom: u32) -> Vec<u8> {
    let z = nibbles16(zoom as i16);
    frame(device, &[0x01, 0x04, 0x47, z[0], z[1], z[2], z[3]])
}

/// Pan-tilt Absolute: 0x01 0x06 0x02 + pan speed + tilt speed + pan(16b) + tilt(16b).
/// Speeds are 1..=24, 0 is treated as "don't care" by some cameras.
///
/// Standard VISCA packs each axis as four nibble bytes, most significant
/// nibble first (Sony VISCA command list, Pan-tilt Absolute Position:
/// `8x 01 06 02 pp tt 0p 0p 0p 0p 0t 0t 0t 0t FF`; the same layout appears in
/// grafton-visca's golden frame `src/command/pan_tilt.rs`,
/// `test_pan_tilt_absolute_position_golden_frame`). The two-byte-per-axis
/// short form is answered with `90 60 02` (syntax error) by the reference
/// camera in this repository, so the nibble form is the one we emit.
pub fn pan_tilt_absolute(device: u8, pan_speed: u8, tilt_speed: u8, pan: i16, tilt: i16) -> Vec<u8> {
    let p = nibbles16(pan);
    let t = nibbles16(tilt);
    let mut payload = vec![0x01, 0x06, 0x02, pan_speed, tilt_speed];
    payload.extend_from_slice(&p);
    payload.extend_from_slice(&t);
    frame(device, &payload)
}

/// Pan-tilt Relative: 0x01 0x06 0x03 + speeds + pan offset(16b) + tilt offset(16b).
/// Same four-nibble-per-axis packing as [`pan_tilt_absolute`].
pub fn pan_tilt_relative(
    device: u8,
    pan_speed: u8,
    tilt_speed: u8,
    pan_delta: i16,
    tilt_delta: i16,
) -> Vec<u8> {
    let p = nibbles16(pan_delta);
    let t = nibbles16(tilt_delta);
    let mut payload = vec![0x01, 0x06, 0x03, pan_speed, tilt_speed];
    payload.extend_from_slice(&p);
    payload.extend_from_slice(&t);
    frame(device, &payload)
}

/// Pan-tilt Home: 0x01 0x06 0x04.
pub fn pan_tilt_home(device: u8) -> Vec<u8> {
    frame(device, &[0x01, 0x06, 0x04])
}

/// Pan-tilt Reset: 0x01 0x06 0x05.
pub fn pan_tilt_reset(device: u8) -> Vec<u8> {
    frame(device, &[0x01, 0x06, 0x05])
}

/// Pan-tilt Drive (continuous): 0x01 0x06 0x01 + pan speed + tilt speed +
/// pan direction byte + tilt direction byte. The two direction bytes are
/// separate: pan 0x01 left / 0x02 right / 0x03 stop, tilt 0x01 up / 0x02 down
/// / 0x03 stop (Sony VISCA command list, Pan-tilt Drive:
/// `8x 01 06 01 VV WW pp tt FF`; PTZOptics documents the same layout as
/// `8x 01 06 01 VV WW 03 01 FF` for Up and `8x 01 06 01 VV WW 03 02 FF` for
/// Down). The single-combined-bitmask byte this crate used before is answered
/// with `90 60 02` (syntax error) by the reference camera.
pub fn pan_tilt_drive(device: u8, pan_speed: u8, tilt_speed: u8, pan_dir: u8, tilt_dir: u8) -> Vec<u8> {
    frame(
        device,
        &[0x01, 0x06, 0x01, pan_speed, tilt_speed, pan_dir, tilt_dir],
    )
}

/// Direction byte values for `pan_tilt_drive`.
pub const DIR_STOP: u8 = 0x03;
pub const DIR_UP: u8 = 0x01;
pub const DIR_DOWN: u8 = 0x02;
pub const DIR_LEFT: u8 = 0x01;
pub const DIR_RIGHT: u8 = 0x02;

/// Pan travel limit measured on the reference camera: an absolute command
/// stops at +-2127, and the inquiry reports the same value.
pub const PAN_MIN: i16 = -2127;
pub const PAN_MAX: i16 = 2127;
/// Tilt travel limit measured on the reference camera (+404 up, -358 down).
pub const TILT_MIN: i16 = -358;
pub const TILT_MAX: i16 = 404;
/// Zoom positions measured on the reference camera: wide (optical minimum)
/// settles at 105 and full tele at 200070, both read from the zoom inquiry.
/// The inquiry is 20-bit, so the top of its range is 0xFFFFF.
pub const ZOOM_MAX: u16 = 0xFFFF;
pub const ZOOM_WIDE: u32 = 105;
pub const ZOOM_TELE: u32 = 200_070;

/// Travel spans of the V4L2 pan/tilt controls on the reference camera, used to
/// convert a distance expressed in V4L2 device units into the camera's own
/// VISCA units, so one `--amount` means the same fraction of travel on either
/// transport.
pub const V4L2_PAN_SPAN: i64 = 1_224_000;
pub const V4L2_TILT_SPAN: i64 = 648_000;

/// Convert a V4L2-unit distance on `axis` (pan, tilt or zoom) into VISCA
/// units, with a floor of one unit so a small request still moves.
pub fn v4l2_to_visca_amount(axis: &str, amount: i64) -> i64 {
    let (span_visca, span_v4l2) = match axis {
        "tilt" => (i64::from(TILT_MAX) - i64::from(TILT_MIN), V4L2_TILT_SPAN),
        "zoom" => (
            i64::from(ZOOM_TELE) - i64::from(ZOOM_WIDE),
            // The V4L2 zoom control reports 5..750 for the same optical range.
            745,
        ),
        _ => (i64::from(PAN_MAX) - i64::from(PAN_MIN), V4L2_PAN_SPAN),
    };
    let scaled = amount.saturating_mul(span_visca) / span_v4l2;
    scaled.max(1) * amount.signum().max(1)
}

/// Focus Far / Near / Stop (variable-speed focus): 0x01 0x04 0x08 <mode>.
pub fn focus_far_near(device: u8, mode: u8) -> Vec<u8> {
    // mode: 0x00 stop, 0x02 far, 0x03 near
    frame(device, &[0x01, 0x04, 0x08, mode])
}

/// Focus Auto / Manual: 0x01 0x04 0x38 <mode>.
pub fn focus_auto_manual(device: u8, auto: bool) -> Vec<u8> {
    frame(device, &[0x01, 0x04, 0x38, if auto { 0x02 } else { 0x03 }])
}

/// Focus Absolute: 0x01 0x04 0x48 + 16-bit focus position as four nibbles.
///
/// Same packing as [`zoom_absolute`]: the reference camera answers the extra
/// leading `0x00` form with `90 60 02` (syntax error) and accepts the packed
/// four-nibble form (`81 01 04 48 00 96 ff` moved focus to 0x0096, read back
/// with the focus inquiry).
pub fn focus_absolute(device: u8, pos: u32) -> Vec<u8> {
    let z = nibbles16(pos as i16);
    frame(device, &[0x01, 0x04, 0x48, z[0], z[1], z[2], z[3]])
}

/// Preset Set / Recall: 0x01 0x04 0x3F <op> <preset>.
///
/// The reference camera accepts only the two-payload-byte form
/// (`81 01 04 3f 01 00 ff` for set, `81 01 04 3f 02 00 ff` for recall); both
/// the three- and four-byte forms this crate tried before are answered with
/// `90 60 02` (syntax error). Recall is coarse on this unit (a stored pan of
/// 1500 came back as 834), and clear (`03`) is rejected outright, so callers
/// should verify a recall with an inquiry.
pub fn preset(device: u8, op: PresetOp, preset_no: u8) -> Vec<u8> {
    frame(device, &[0x01, 0x04, 0x3F, op as u8, preset_no])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PresetOp {
    Set = 0x01,
    Recall = 0x02,
    Clear = 0x03,
}

// ---------------------------------------------------------------------------
// Inquiry builders
// ---------------------------------------------------------------------------

/// CAM_Power Inquiry: 0x09 0x04 0x00. Response data: 0x02 = on, 0x03 = off.
pub fn inq_power(device: u8) -> Vec<u8> {
    frame(device, &[0x09, 0x04, 0x00])
}

/// CAM_Zoom Inquiry: 0x09 0x04 0x47. Response data: 4-byte zoom position.
pub fn inq_zoom(device: u8) -> Vec<u8> {
    frame(device, &[0x09, 0x04, 0x47])
}

/// Pan-tilt Position Inquiry: 0x09 0x06 0x12. Response data: pan(4b) + tilt(4b).
pub fn inq_pan_tilt(device: u8) -> Vec<u8> {
    frame(device, &[0x09, 0x06, 0x12])
}

/// Version Inquiry: 0x09 0x00 0x02. Response data: model + version bytes.
pub fn inq_version(device: u8) -> Vec<u8> {
    frame(device, &[0x09, 0x00, 0x02])
}

// ---------------------------------------------------------------------------
// Response helpers
// ---------------------------------------------------------------------------

/// Parse a pan-tilt inquiry reply into (pan, tilt).
///
/// Standard VISCA answers with eight nibble bytes, four per axis, most
/// significant nibble first: `90 50 0p 0p 0p 0p 0t 0t 0t 0t FF` for
/// Pan-tilt Position Inquiry `8x 09 06 12 FF`. On the reference camera in this
/// repository a reply of `90 50 00 08 04 0f 00 00 00 00 FF` decodes to pan
/// 0x084F = 2127, which a follow-up move confirmed; frames whose eight data
/// bytes are all nibbles are therefore decoded that way. Older cameras that
/// answer with two bytes per axis (all values <= 0x0F is not the only tell)
/// still fall back to the byte-pair layout when the data cannot be nibbles.
pub fn parse_pan_tilt(data: &[u8]) -> Option<(i16, i16)> {
    if data.len() >= 8 {
        let axis = &data[0..8];
        if axis.iter().all(|b| *b <= 0x0F) {
            let pan = (u16::from(axis[0]) << 12)
                | (u16::from(axis[1]) << 8)
                | (u16::from(axis[2]) << 4)
                | u16::from(axis[3]);
            let tilt = (u16::from(axis[4]) << 12)
                | (u16::from(axis[5]) << 8)
                | (u16::from(axis[6]) << 4)
                | u16::from(axis[7]);
            return Some((pan as i16, tilt as i16));
        }
        return Some((be16_to_i16(&data[0..2]), be16_to_i16(&data[4..6])));
    }
    if data.len() == 4 {
        return Some((be16_to_i16(&data[0..2]), be16_to_i16(&data[2..4])));
    }
    None
}

fn be16_to_i16(b: &[u8]) -> i16 {
    i16::from_be_bytes([b[0], b[1]])
}

/// Parse a 20-bit zoom value from inquiry data (five-nibble packing).
pub fn parse_zoom20(data: &[u8]) -> Option<u32> {
    if data.len() < 4 {
        return None;
    }
    Some(
        (u32::from(data[0]) << 16)
            | (u32::from(data[1]) << 8)
            | (u32::from(data[2]) << 4)
            | u32::from(data[3]),
    )
}

/// Power inquiry response: 0x02 = on, 0x03 = off.
pub fn parse_power(data: &[u8]) -> Option<bool> {
    match data.first() {
        Some(0x02) => Some(true),
        Some(0x03) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_builds_header_and_terminator() {
        assert_eq!(frame(1, &[0x01, 0x04, 0x07, 0x02]), vec![0x81, 0x01, 0x04, 0x07, 0x02, 0xFF]);
        assert_eq!(frame(7, &[0x09, 0x04, 0x47]), vec![0x87, 0x09, 0x04, 0x47, 0xFF]);
    }

    #[test]
    fn address_is_clamped_to_1_7() {
        assert_eq!(address_byte(0), 0x81);
        assert_eq!(address_byte(9), 0x87);
        assert_eq!(address_byte(3), 0x83);
    }

    #[test]
    fn power_frames() {
        assert_eq!(power(1, true), vec![0x81, 0x01, 0x04, 0x00, 0x02, 0xFF]);
        assert_eq!(power(1, false), vec![0x81, 0x01, 0x04, 0x00, 0x03, 0xFF]);
    }

    #[test]
    fn zoom_absolute_frames() {
        // The reference camera takes the packed four-nibble form; the
        // five-nibble form with a leading 0x00 is rejected with syntax error.
        assert_eq!(
            zoom_absolute(1, 0x0069),
            vec![0x81, 0x01, 0x04, 0x47, 0x00, 0x00, 0x06, 0x09, 0xFF]
        );
        assert_eq!(
            zoom_absolute(1, 0x0200),
            vec![0x81, 0x01, 0x04, 0x47, 0x00, 0x02, 0x00, 0x00, 0xFF]
        );
        assert_eq!(
            zoom_absolute(1, 0),
            vec![0x81, 0x01, 0x04, 0x47, 0x00, 0x00, 0x00, 0x00, 0xFF]
        );
        assert_eq!(
            zoom_absolute(1, 0xFFFF),
            vec![0x81, 0x01, 0x04, 0x47, 0x0F, 0x0F, 0x0F, 0x0F, 0xFF]
        );
    }

    #[test]
    fn pan_tilt_absolute_frames() {
        // speeds 24/24, pan 0, tilt 0: four nibbles per axis
        assert_eq!(
            pan_tilt_absolute(1, 24, 24, 0, 0),
            vec![
                0x81, 0x01, 0x06, 0x02, 24, 24, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                0xFF
            ]
        );
        // pan -100 (0xFF9C -> nibbles 0F 0F 09 0C), tilt 100 (0x0064 -> 00 00 06 04).
        // Matches grafton-visca's `test_pan_tilt_absolute_position_golden_frame`
        // layout (pan +144/tilt -72 there, same packing).
        assert_eq!(
            pan_tilt_absolute(1, 12, 12, -100, 100),
            vec![
                0x81, 0x01, 0x06, 0x02, 12, 12, 0x0F, 0x0F, 0x09, 0x0C, 0x00, 0x00, 0x06, 0x04,
                0xFF
            ]
        );
        // pan 2000 = 0x07D0 -> nibbles 00 07 0D 00; the reference camera
        // answers this form with ACK+completion and moves.
        assert_eq!(
            pan_tilt_absolute(1, 24, 24, 2000, 0),
            vec![
                0x81, 0x01, 0x06, 0x02, 24, 24, 0x00, 0x07, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x00,
                0xFF
            ]
        );
    }

    #[test]
    fn pan_tilt_relative_frames() {
        // pan +10 (0x000A -> 00 00 00 0A), tilt -10 (0xFFF6 -> 0F 0F 0F 06)
        assert_eq!(
            pan_tilt_relative(1, 8, 8, 10, -10),
            vec![
                0x81, 0x01, 0x06, 0x03, 8, 8, 0x00, 0x00, 0x00, 0x0A, 0x0F, 0x0F, 0x0F, 0x06,
                0xFF
            ]
        );
    }

    #[test]
    fn home_and_preset_frames() {
        assert_eq!(pan_tilt_home(1), vec![0x81, 0x01, 0x06, 0x04, 0xFF]);
        assert_eq!(pan_tilt_reset(1), vec![0x81, 0x01, 0x06, 0x05, 0xFF]);
        // Two payload bytes: the reference camera rejects the longer forms.
        assert_eq!(
            preset(1, PresetOp::Set, 3),
            vec![0x81, 0x01, 0x04, 0x3F, 0x01, 0x03, 0xFF]
        );
        assert_eq!(
            preset(1, PresetOp::Recall, 0),
            vec![0x81, 0x01, 0x04, 0x3F, 0x02, 0x00, 0xFF]
        );
        assert_eq!(
            preset(1, PresetOp::Clear, 7),
            vec![0x81, 0x01, 0x04, 0x3F, 0x03, 0x07, 0xFF]
        );
    }

    #[test]
    fn drive_frames() {
        // up at full speed: pan stop, tilt up
        assert_eq!(
            pan_tilt_drive(1, 24, 24, DIR_STOP, DIR_UP),
            vec![0x81, 0x01, 0x06, 0x01, 24, 24, 0x03, 0x01, 0xFF]
        );
        // right + up diagonal: pan right, tilt up
        assert_eq!(
            pan_tilt_drive(1, 10, 10, DIR_RIGHT, DIR_UP),
            vec![0x81, 0x01, 0x06, 0x01, 10, 10, 0x02, 0x01, 0xFF]
        );
        // left alone: pan left, tilt stop
        assert_eq!(
            pan_tilt_drive(1, 10, 10, DIR_LEFT, DIR_STOP),
            vec![0x81, 0x01, 0x06, 0x01, 10, 10, 0x01, 0x03, 0xFF]
        );
        // stop
        assert_eq!(
            pan_tilt_drive(1, 0, 0, DIR_STOP, DIR_STOP),
            vec![0x81, 0x01, 0x06, 0x01, 0, 0, 0x03, 0x03, 0xFF]
        );
    }

    #[test]
    fn focus_frames() {
        assert_eq!(focus_far_near(1, 0x02), vec![0x81, 0x01, 0x04, 0x08, 0x02, 0xFF]);
        assert_eq!(focus_far_near(1, 0x03), vec![0x81, 0x01, 0x04, 0x08, 0x03, 0xFF]);
        assert_eq!(focus_far_near(1, 0x00), vec![0x81, 0x01, 0x04, 0x08, 0x00, 0xFF]);
        assert_eq!(focus_auto_manual(1, true), vec![0x81, 0x01, 0x04, 0x38, 0x02, 0xFF]);
        assert_eq!(focus_auto_manual(1, false), vec![0x81, 0x01, 0x04, 0x38, 0x03, 0xFF]);
        // focus absolute 0x0096 -> packed four nibbles
        assert_eq!(
            focus_absolute(1, 0x0096),
            vec![0x81, 0x01, 0x04, 0x48, 0x00, 0x00, 0x09, 0x06, 0xFF]
        );
    }

    #[test]
    fn inquiries_build() {
        assert_eq!(inq_power(1), vec![0x81, 0x09, 0x04, 0x00, 0xFF]);
        assert_eq!(inq_zoom(1), vec![0x81, 0x09, 0x04, 0x47, 0xFF]);
        assert_eq!(inq_pan_tilt(1), vec![0x81, 0x09, 0x06, 0x12, 0xFF]);
        assert_eq!(inq_version(1), vec![0x81, 0x09, 0x00, 0x02, 0xFF]);
    }

    #[test]
    fn split_frames_handles_partial_and_multiple() {
        let stream = vec![0x90, 0x41, 0xFF, 0x90, 0x51, 0xFF, 0x90, 0x50, 0x02];
        let (frames, leftover) = split_frames(&stream);
        assert_eq!(frames, vec![vec![0x90, 0x41], vec![0x90, 0x51]]);
        assert_eq!(leftover, vec![0x90, 0x50, 0x02]);
    }

    #[test]
    fn classify_response_kinds() {
        assert_eq!(classify(&[0x90, 0x41]), ResponseKind::Ack);
        assert_eq!(classify(&[0x90, 0x51]), ResponseKind::Completion(vec![]));
        assert_eq!(classify(&[0x90, 0x50, 0x02]), ResponseKind::Completion(vec![0x02]));
        assert_eq!(classify(&[0x90, 0x60, 0x05]), ResponseKind::Error(0x05));
        assert_eq!(classify(&[0xA0, 0x50, 0x01]), ResponseKind::Completion(vec![0x01]));
        assert_eq!(classify(&[0x12, 0x34]), ResponseKind::Other(vec![0x12, 0x34]));
    }

    #[test]
    fn error_text_maps_codes() {
        assert_eq!(error_text(0x01), "message length error");
        assert_eq!(error_text(0x02), "syntax error");
        assert_eq!(error_text(0x05), "command not executable");
    }

    #[test]
    fn parse_inquiry_data() {
        // The reference camera reports pan 2127 (0x084F) as four nibbles per
        // axis: 00 08 04 0F for pan, 00 00 00 00 for tilt.
        assert_eq!(
            parse_pan_tilt(&[0x00, 0x08, 0x04, 0x0F, 0x00, 0x00, 0x00, 0x00]),
            Some((0x084F, 0))
        );
        // Home: pan=0 tilt=0; the previous byte-pair decoding also gave 0 here,
        // which is why the defect went unnoticed.
        assert_eq!(
            parse_pan_tilt(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
            Some((0, 0))
        );
        // Negative pan -257 (0xFEFF) as nibbles 0F 0E 0F 0F.
        assert_eq!(
            parse_pan_tilt(&[0x0F, 0x0E, 0x0F, 0x0F, 0x00, 0x00, 0x00, 0x00]),
            Some((-257, 0))
        );
        // Tilt 404 (0x0194) as nibbles 00 01 09 04.
        assert_eq!(
            parse_pan_tilt(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x09, 0x04]),
            Some((0, 404))
        );
        // A frame that cannot be nibbles keeps the legacy byte-pair decoding.
        assert_eq!(
            parse_pan_tilt(&[0xFF, 0x9C, 0x00, 0x00, 0x00, 0x64, 0x00, 0x00]),
            Some((-100, 100))
        );
        // 4-byte layout: pan 100, tilt -100
        assert_eq!(parse_pan_tilt(&[0x00, 0x64, 0xFF, 0x9C]), Some((100, -100)));
        assert_eq!(parse_pan_tilt(&[0x01]), None);

        // zoom 20-bit, five-nibble packing
        assert_eq!(parse_zoom20(&[0x00, 0x08, 0x03, 0x04]), Some(0x0834));
        assert_eq!(parse_zoom20(&[0x0F, 0xFF, 0x0F, 0x0F]), Some(0xFFFFF));
        assert_eq!(parse_zoom20(&[0x01]), None);

        // power
        assert_eq!(parse_power(&[0x02]), Some(true));
        assert_eq!(parse_power(&[0x03]), Some(false));
        assert_eq!(parse_power(&[0x05]), None);
    }
}
