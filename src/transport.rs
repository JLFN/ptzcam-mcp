//! VISCA transports: serial (RS-232 via ttyUSB) and VISCA-over-IP (TCP).
//!
//! A transport sends one command frame and waits for the camera's reply
//! frames. Commands are acknowledged with `0x90 0x4x` (ACK) and completed
//! with `0x90 0x5x`; inquiries answer directly with `0x90 0x50 + data`.
//! Some cameras emit the completion frame twice, so after a completion we
//! drain briefly to swallow the duplicate before returning, keeping the
//! line clean for the next exchange.
//!
//! The [`ViscaTransport`] trait is mocked in tests.

use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::visca::{self, ResponseKind};

/// How long to wait for the camera's reply to a command or inquiry.
///
/// An ACK arrives within milliseconds, but a position move does not complete
/// until the lens arrives: on the reference camera an absolute sweep from home
/// to pan +2127 took 4.3..8.3 s before the completion frame arrived (measured
/// with a held-open port). A 1500 ms budget reported "no VISCA completion
/// received" for moves that had in fact succeeded, so the budget has to cover
/// a full-travel move.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(12);
/// Drain window after a completion, to swallow duplicate completion frames.
const DRAIN_WINDOW: Duration = Duration::from_millis(80);

/// A command exchange: write `frame`, read reply frames, return the data
/// bytes of the completion/inquiry frame (empty for plain commands).
///
/// Boxed-future form so the trait stays dyn-compatible (async fn in traits
/// is not object-safe).
pub trait ViscaTransport {
    fn command<'a>(
        &'a mut self,
        frame: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>>> + Send + 'a>>;
}

/// Serial transport over a tty device (the camera's VISCA dongle).
pub struct SerialTransport {
    port: tokio_serial::SerialStream,
}

impl SerialTransport {
    /// Open a serial port at the given baud rate (8N1, no flow control).
    pub fn open(path: &str, baud: u32) -> Result<Self> {
        let builder = tokio_serial::new(path, baud);
        let port = tokio_serial::SerialStream::open(&builder)
            .with_context(|| format!("open serial port {path}"))?;
        Ok(Self { port })
    }
}

impl ViscaTransport for SerialTransport {
    fn command<'a>(
        &'a mut self,
        frame: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(async move {
            self.port
                .write_all(frame)
                .await
                .context("write VISCA frame to serial")?;
            self.port.flush().await.ok();
            read_reply(&mut self.port).await
        })
    }
}

/// VISCA-over-IP transport (TCP; the de-facto default port is 52381).
pub struct IpTransport {
    stream: tokio::net::TcpStream,
}

impl IpTransport {
    pub async fn connect(host: &str, port: u16) -> Result<Self> {
        let stream = tokio::net::TcpStream::connect((host, port))
            .await
            .with_context(|| format!("connect VISCA over IP to {host}:{port}"))?;
        Ok(Self { stream })
    }
}

impl ViscaTransport for IpTransport {
    fn command<'a>(
        &'a mut self,
        frame: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(async move {
            self.stream
                .write_all(frame)
                .await
                .context("write VISCA frame to socket")?;
            read_reply(&mut self.stream).await
        })
    }
}

/// Walk the accumulated frames: return the last completion's data, or an
/// error when the camera reported one. ACK frames are ignored.
fn finalize(buf: &[u8]) -> Result<Vec<u8>> {
    let (frames, _) = visca::split_frames(buf);
    let mut last_data: Option<Vec<u8>> = None;
    let mut last_error: Option<u8> = None;
    for f in &frames {
        match visca::classify(f) {
            ResponseKind::Ack | ResponseKind::Other(_) => {}
            ResponseKind::Completion(data) => last_data = Some(data),
            ResponseKind::Error(code) => last_error = Some(code),
        }
    }
    if let Some(code) = last_error {
        return Err(anyhow::anyhow!("VISCA error: {}", visca::error_text(code)));
    }
    last_data.ok_or_else(|| anyhow::anyhow!("no VISCA completion received"))
}

/// Shared reply-reading logic. Reads until a completion/error frame arrives
/// (then drains briefly for duplicates) or the timeout elapses.
async fn read_reply<S>(stream: &mut S) -> Result<Vec<u8>>
where
    S: AsyncReadExt + Unpin,
{
    let mut buf = Vec::new();
    let mut tmp = [0u8; 256];
    let deadline = tokio::time::Instant::now() + RESPONSE_TIMEOUT;

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            if !buf.is_empty() {
                return finalize(&buf);
            }
            return Err(anyhow::anyhow!("no VISCA reply within timeout"));
        }
        let read_res = tokio::time::timeout(remaining, stream.read(&mut tmp)).await;
        match read_res {
            Ok(Ok(0)) => break, // EOF: whatever we have is the answer
            Ok(Ok(n)) => {
                buf.extend_from_slice(&tmp[..n]);
                let (frames, _) = visca::split_frames(&buf);
                let completed = frames.iter().any(|f| {
                    matches!(
                        visca::classify(f),
                        ResponseKind::Completion(_) | ResponseKind::Error(_)
                    )
                });
                if completed {
                    // Drain the duplicate completion (this camera sends two).
                    let _ = tokio::time::timeout(DRAIN_WINDOW, async {
                        loop {
                            match stream.read(&mut tmp).await {
                                Ok(0) | Err(_) => break,
                                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                            }
                        }
                    })
                    .await;
                    break;
                }
            }
            Ok(Err(_)) => break,
            Err(_) => {} // outer deadline hit next iteration
        }
    }
    finalize(&buf)
}

#[cfg(test)]
pub mod mock {
    use super::*;

    /// Scripted transport for tests: maps request frames to canned replies.
    pub struct MockTransport {
        pub replies: Vec<(Vec<u8>, Vec<u8>)>,
        pub sent: Vec<Vec<u8>>,
        pub default: Vec<u8>,
    }

    impl MockTransport {
        pub fn new(default: Vec<u8>) -> Self {
            Self {
                replies: Vec::new(),
                sent: Vec::new(),
                default,
            }
        }

        pub fn reply(mut self, request: Vec<u8>, reply: Vec<u8>) -> Self {
            self.replies.push((request, reply));
            self
        }
    }

    impl ViscaTransport for MockTransport {
        fn command<'a>(
            &'a mut self,
            frame: &'a [u8],
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>>> + Send + 'a>> {
            Box::pin(async move {
                self.sent.push(frame.to_vec());
                let reply = self
                    .replies
                    .iter()
                    .find(|(req, _)| req == frame)
                    .map(|(_, rep)| rep.clone())
                    .unwrap_or_else(|| self.default.clone());
                // Simulate the real camera: ACK + completion (twice).
                let mut stream = vec![0x90, 0x41, 0xFF];
                stream.extend_from_slice(&reply);
                stream.extend_from_slice(&[0xFF]);
                stream.extend_from_slice(&reply);
                stream.extend_from_slice(&[0xFF]);
                finalize(&stream)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::mock::MockTransport;
    use crate::visca;

    #[tokio::test]
    async fn mock_transport_returns_completion_data() {
        let mut t = MockTransport::new(vec![])
            .reply(visca::inq_zoom(1), vec![0x90, 0x50, 0x00, 0x08, 0x03, 0x04]);
        let data = t.command(&visca::inq_zoom(1)).await.unwrap();
        assert_eq!(data, vec![0x00, 0x08, 0x03, 0x04]);
        assert_eq!(t.sent, vec![visca::inq_zoom(1)]);
    }

    #[tokio::test]
    async fn mock_transport_handles_plain_command() {
        let mut t = MockTransport::new(vec![0x90, 0x51]);
        let data = t.command(&visca::pan_tilt_home(1)).await.unwrap();
        assert!(data.is_empty());
    }

    #[tokio::test]
    async fn mock_transport_reports_error() {
        let mut t = MockTransport::new(vec![]).reply(
            visca::pan_tilt_absolute(1, 24, 24, 0, 0),
            vec![0x90, 0x60, 0x05],
        );
        let err = t.command(&visca::pan_tilt_absolute(1, 24, 24, 0, 0)).await.unwrap_err();
        assert!(err.to_string().contains("command not executable"));
    }

    #[tokio::test]
    async fn read_reply_parses_ack_then_completion() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&[0x90, 0x41, 0xFF, 0x90, 0x51, 0xFF]).await.unwrap();
        a.shutdown().await.unwrap();
        let data = read_reply(&mut b).await.unwrap();
        assert!(data.is_empty());
    }

    #[tokio::test]
    async fn read_reply_returns_inquiry_data() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&[0x90, 0x50, 0x00, 0x08, 0x03, 0x04, 0xFF]).await.unwrap();
        a.shutdown().await.unwrap();
        let data = read_reply(&mut b).await.unwrap();
        assert_eq!(data, vec![0x00, 0x08, 0x03, 0x04]);
    }

    #[tokio::test]
    async fn read_reply_reports_visca_error() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&[0x90, 0x60, 0x05, 0xFF]).await.unwrap();
        a.shutdown().await.unwrap();
        let err = read_reply(&mut b).await.unwrap_err();
        assert!(err.to_string().contains("command not executable"));
    }

    #[tokio::test]
    async fn read_reply_times_out_without_reply() {
        let (_a, mut b) = tokio::io::duplex(64);
        // Never write anything. The read must give up at the reply budget
        // rather than hang; pause time so the test does not wait it out.
        tokio::time::pause();
        let start = tokio::time::Instant::now();
        let err = read_reply(&mut b).await.unwrap_err();
        assert!(err.to_string().contains("no VISCA reply"));
        assert!(start.elapsed() >= RESPONSE_TIMEOUT);
        assert!(start.elapsed() < RESPONSE_TIMEOUT + Duration::from_secs(1));
    }
}
