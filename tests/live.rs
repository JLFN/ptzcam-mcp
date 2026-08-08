//! Live integration tests against the real camera.
//!
//! These are ignored by default and need actual hardware plus the serial
//! dongle. Run with:
//!
//!     PTZCAM_LIVE=1 cargo test --test live -- --ignored --nocapture
//!
//! Env overrides (matching the server's config):
//!   PTZCAM_V4L2_DEVICE   default /dev/video2
//!   PTZCAM_SERIAL_PORT   default /dev/ttyUSB0
//!   PTZCAM_SERIAL_BAUD   default 9600

use ptzcam_mcp::{v4l2, transport::SerialTransport, visca};
use ptzcam_mcp::transport::ViscaTransport;

fn v4l2_device() -> String {
    std::env::var("PTZCAM_V4L2_DEVICE").unwrap_or_else(|_| "/dev/video2".into())
}
fn serial_port() -> String {
    std::env::var("PTZCAM_SERIAL_PORT").unwrap_or_else(|_| "/dev/ttyUSB0".into())
}
fn serial_baud() -> u32 {
    std::env::var("PTZCAM_SERIAL_BAUD").ok().and_then(|s| s.parse().ok()).unwrap_or(9600)
}

fn live() -> bool {
    std::env::var("PTZCAM_LIVE").map(|v| v == "1").unwrap_or(false)
}

#[tokio::test]
#[ignore]
async fn live_v4l2_read_and_noop_move() {
    if !live() {
        return;
    }
    let dev = v4l2_device();
    let mut b = v4l2::V4l2Backend::open(&dev).expect("open v4l2 device");
    let pos = v4l2::read_position(&mut b).expect("read position");
    println!("v4l2 position: {pos:?}");
    let ranges = v4l2::read_ranges(&mut b).expect("read ranges");
    println!("v4l2 ranges: {ranges}");
    // No-op move: set zoom to its current value; must succeed.
    let after = v4l2::move_absolute(&mut b, None, None, Some(pos.zoom), None, None)
        .expect("no-op zoom write");
    assert_eq!(after.zoom, pos.zoom);
    println!("v4l2 no-op move ok: {after:?}");
}

#[tokio::test]
#[ignore]
async fn live_visca_inquiries_and_home() {
    if !live() {
        return;
    }
    let mut t = SerialTransport::open(&serial_port(), serial_baud()).expect("open serial");
    let addr = 1;

    // Real cameras can reply with an empty/garbled frame on the first
    // contact after the port opens; retry with a settle delay.
    async fn inq(
        t: &mut SerialTransport,
        frame: &[u8],
        check: impl Fn(&[u8]) -> bool,
    ) -> Vec<u8> {
        for attempt in 1..=3 {
            if let Ok(data) = t.command(frame).await {
                if check(&data) {
                    return data;
                }
            }
            println!("  (retry {attempt} after empty reply)");
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        panic!("inquiry did not return a parseable reply after 3 attempts");
    }

    let data = inq(&mut t, &visca::inq_power(addr), |d| visca::parse_power(d).is_some()).await;
    let power = visca::parse_power(&data);
    println!("visca power: {power:?} (raw {})", hex(&data));

    let data = inq(&mut t, &visca::inq_zoom(addr), |d| visca::parse_zoom20(d).is_some()).await;
    let zoom = visca::parse_zoom20(&data);
    println!("visca zoom: {zoom:?} (raw {})", hex(&data));

    let data = inq(&mut t, &visca::inq_pan_tilt(addr), |d| visca::parse_pan_tilt(d).is_some()).await;
    let pt = visca::parse_pan_tilt(&data);
    println!("visca pan/tilt: {pt:?} (raw {})", hex(&data));

    // Home is a physical move; the camera returns to center.
    t.command(&visca::pan_tilt_home(addr)).await.expect("home command");
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let data = inq(&mut t, &visca::inq_pan_tilt(addr), |d| visca::parse_pan_tilt(d).is_some()).await;
    let pt2 = visca::parse_pan_tilt(&data);
    println!("visca pan/tilt after home: {pt2:?} (raw {})", hex(&data));

    // Focus auto on (safe, non-moving).
    t.command(&visca::focus_auto_manual(addr, true)).await.expect("focus auto");
    println!("visca focus auto ok");
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
