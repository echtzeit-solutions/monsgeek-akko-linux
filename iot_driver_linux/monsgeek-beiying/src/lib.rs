//! Shenzhen Beiying / BYTech (`Report ID 0x09`) keyboard backend.
//!
//! Phase 1 of `docs/BACKENDS.md`: the read-only getters whose request and reply
//! are captured in `tests/fixtures/` (`get_version`, `get_profile`,
//! `get_polling_rate`). Everything else returns [`KeyboardError::NotSupported`].
//!
//! "Frame N" below is the Wireshark frame number in the named capture under
//! `tests/fixtures/`.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};
use monsgeek_keyboard::{FirmwareVersion, Keyboard, KeyboardError, SleepTimeSettings};
use monsgeek_transport::protocol::Profile;
use monsgeek_transport::{TransportDeviceInfo, TransportError};

/// Vendor reports on interface 2: `85 09` in the report descriptor
/// (`monsgeek-transport/tests/fixtures/beiying_tac75_if2.hex`).
const REPORT_ID: u8 = 0x09;

/// Report ID plus the 63-byte report body (`95 3F 75 08` in the same descriptor).
pub const REPORT_LEN: usize = 64;

/// Every report in `beiying-connect.pcapng` is laid out as
/// `[0x09, cmd, sub, 0, packet count, packet index, payload len, payload.., checksum]`.
const HEADER_LEN: usize = 7;
const CHECKSUM_INDEX: usize = REPORT_LEN - 1;

/// `0x82 0x01`: device UUID (`beiying-connect.pcapng` Frames 7 and 9).
const CMD_DEVICE_QUERY: u8 = 0x82;
const SUB_UUID: u8 = 0x01;
const UUID_LEN: usize = 6;
/// `0x82 0x02`: firmware version, little-endian; Frame 13's `08 01` equals
/// `bcdDevice` in Frame 1.
const SUB_FIRMWARE_VERSION: u8 = 0x02;

/// `0x84 0x17`: polling-rate code (`get-polling-rate.pcapng` Frames 15 and 17).
const CMD_SYSTEM_PARAM_QUERY: u8 = 0x84;
const PARAM_POLLING_RATE: u8 = 0x17;

/// `0x90 0x00`: 0-based active profile (`get-profile.pcapng` Frames 11 and 13,
/// `get-profile-p2.pcapng` Frames 9 and 11).
const CMD_PROFILE_QUERY: u8 = 0x90;
const SUB_ACTIVE_PROFILE: u8 = 0x00;

/// `0x84 0x17` reply code to Hz. `get-polling-rate-codes.pcapng` holds one
/// reply per code (Frames 11, 23, 35, 47, 59, 71 and 83); the rate each was
/// read at, 125 to 8000 Hz in that order, is the contributor's label from the
/// vendor tool, not something the capture shows.
const POLLING_RATES: [(u8, u16); 7] = [
    (0x00, 1000),
    (0x01, 500),
    (0x02, 250),
    (0x03, 125),
    (0x04, 8000),
    (0x05, 4000),
    (0x06, 2000),
];

const REPLY_TIMEOUT: Duration = Duration::from_millis(300);
const MAX_DRAIN_REPORTS: usize = 32;

/// Trailer checksum `!sum(report[..63])`; holds for every report in the fixtures.
fn checksum(report: &[u8]) -> u8 {
    !report[..CHECKSUM_INDEX]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b))
}

/// Single-packet query without payload, byte for byte as the vendor tool sends
/// it (e.g. `beiying-connect.pcapng` Frames 7 and 11).
fn query_request(cmd: u8, sub: u8) -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[..5].copy_from_slice(&[REPORT_ID, cmd, sub, 0, 1]);
    report[CHECKSUM_INDEX] = checksum(&report);
    report
}

fn unexpected(cmd: u8, sub: u8, what: impl std::fmt::Display) -> KeyboardError {
    KeyboardError::UnexpectedResponse(format!("Beiying {cmd:02X} {sub:02X} reply: {what}"))
}

/// Raw 64-byte report I/O, so replay tests drive the real backend without a device.
pub trait ReportIo: Send + Sync {
    fn write_report(&self, report: &[u8; REPORT_LEN]) -> Result<(), KeyboardError>;

    /// Read one Input report; returns 0 on timeout.
    fn read_report(
        &self,
        buf: &mut [u8; REPORT_LEN],
        timeout_ms: i32,
    ) -> Result<usize, KeyboardError>;
}

/// [`ReportIo`] over an opened hidapi device.
pub struct HidApiIo {
    // `HidDevice` is not `Sync`, and `Keyboard` requires it.
    device: Mutex<HidDevice>,
}

impl HidApiIo {
    fn device(&self) -> Result<MutexGuard<'_, HidDevice>, KeyboardError> {
        self.device
            .lock()
            .map_err(|_| KeyboardError::Transport(TransportError::Disconnected))
    }
}

impl ReportIo for HidApiIo {
    fn write_report(&self, report: &[u8; REPORT_LEN]) -> Result<(), KeyboardError> {
        let written = self.device()?.write(report).map_err(TransportError::from)?;
        if written != REPORT_LEN {
            return Err(KeyboardError::Transport(TransportError::HidError(format!(
                "Short Beiying HID write: {written} of {REPORT_LEN} bytes"
            ))));
        }
        Ok(())
    }

    fn read_report(
        &self,
        buf: &mut [u8; REPORT_LEN],
        timeout_ms: i32,
    ) -> Result<usize, KeyboardError> {
        Ok(self
            .device()?
            .read_timeout(buf, timeout_ms)
            .map_err(TransportError::from)?)
    }
}

/// Discard Input reports queued before we opened the device, so the first
/// query does not read a stale reply.
fn drain(dev: &HidDevice) {
    let mut discard = [0u8; REPORT_LEN];
    for _ in 0..MAX_DRAIN_REPORTS {
        if !matches!(dev.read_timeout(&mut discard, 0), Ok(n) if n > 0) {
            break;
        }
    }
}

/// Read-only backend for Shenzhen Beiying / BYTech (`Report ID 0x09`) keyboards.
pub struct BeiyingKeyboard<I: ReportIo = HidApiIo> {
    info: TransportDeviceInfo,
    io: I,
    uuid: [u8; UUID_LEN],
}

impl BeiyingKeyboard<HidApiIo> {
    /// Open the interface discovery found and run the `0x82 0x01` handshake.
    pub fn open(info: TransportDeviceInfo) -> Result<Self, KeyboardError> {
        let api = HidApi::new().map_err(TransportError::from)?;
        let device = api
            .device_list()
            .find(|d| d.path().to_string_lossy() == info.device_path)
            .ok_or_else(|| {
                KeyboardError::NotFound(format!("Beiying interface {}", info.device_path))
            })?
            .open_device(&api)
            .map_err(TransportError::from)?;
        drain(&device);
        Self::connect(
            info,
            HidApiIo {
                device: Mutex::new(device),
            },
        )
    }
}

impl<I: ReportIo> BeiyingKeyboard<I> {
    /// Run the `0x82 0x01` handshake the vendor tool opens with.
    pub fn connect(info: TransportDeviceInfo, io: I) -> Result<Self, KeyboardError> {
        let mut kb = Self {
            info,
            io,
            uuid: [0; UUID_LEN],
        };
        let reply = kb.query(CMD_DEVICE_QUERY, SUB_UUID)?;
        if usize::from(reply[6]) != UUID_LEN {
            return Err(unexpected(
                CMD_DEVICE_QUERY,
                SUB_UUID,
                format_args!("payload length {}, expected {UUID_LEN}", reply[6]),
            ));
        }
        kb.uuid
            .copy_from_slice(&reply[HEADER_LEN..HEADER_LEN + UUID_LEN]);
        Ok(kb)
    }

    /// Device UUID from the connect handshake.
    pub fn uuid(&self) -> &[u8; UUID_LEN] {
        &self.uuid
    }

    /// Send a query and return its single-packet, checksum-valid reply. Reports
    /// for other commands (e.g. a reply to an earlier query) are skipped.
    fn query(&self, cmd: u8, sub: u8) -> Result<[u8; REPORT_LEN], KeyboardError> {
        self.io.write_report(&query_request(cmd, sub))?;

        let deadline = Instant::now() + REPLY_TIMEOUT;
        let mut reply = [0u8; REPORT_LEN];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let timeout_ms = i32::try_from(remaining.as_millis()).unwrap_or(i32::MAX);
            if timeout_ms == 0 {
                return Err(KeyboardError::Timeout);
            }
            reply.fill(0);
            match self.io.read_report(&mut reply, timeout_ms)? {
                0 => return Err(KeyboardError::Timeout),
                REPORT_LEN if reply[..3] == [REPORT_ID, cmd, sub] => break,
                _ => continue,
            }
        }
        if reply[CHECKSUM_INDEX] != checksum(&reply) {
            return Err(KeyboardError::Transport(TransportError::ChecksumError));
        }
        if reply[4] != 1 || reply[5] != 0 {
            return Err(unexpected(
                cmd,
                sub,
                format_args!("multi-packet framing {}/{}", reply[5], reply[4]),
            ));
        }
        Ok(reply)
    }
}

impl<I: ReportIo + 'static> Keyboard for BeiyingKeyboard<I> {
    fn device_info(&self) -> &TransportDeviceInfo {
        &self.info
    }

    /// The captured reply leaves the length byte at 0 (`beiying-connect.pcapng`
    /// Frame 13), so the version is read from `pkt[7..9]` without consulting it.
    fn get_version(&self) -> Result<FirmwareVersion, KeyboardError> {
        let reply = self.query(CMD_DEVICE_QUERY, SUB_FIRMWARE_VERSION)?;
        Ok(FirmwareVersion::new(u16::from_le_bytes([
            reply[HEADER_LEN],
            reply[HEADER_LEN + 1],
        ])))
    }

    /// The captured replies leave the length byte at 0, so the slot is read
    /// from `pkt[7]` without consulting it.
    fn get_profile(&self) -> Result<Profile, KeyboardError> {
        let reply = self.query(CMD_PROFILE_QUERY, SUB_ACTIVE_PROFILE)?;
        Profile::try_from(reply[HEADER_LEN])
            .map_err(|e| unexpected(CMD_PROFILE_QUERY, SUB_ACTIVE_PROFILE, e))
    }

    fn set_profile(&self, _profile: Profile) -> Result<(), KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying profile write is out of scope for Phase 1".into(),
        ))
    }

    fn get_polling_rate(&self) -> Result<u16, KeyboardError> {
        let reply = self.query(CMD_SYSTEM_PARAM_QUERY, PARAM_POLLING_RATE)?;
        let unexpected =
            |what: String| unexpected(CMD_SYSTEM_PARAM_QUERY, PARAM_POLLING_RATE, what);
        if reply[6] != 1 {
            return Err(unexpected(format!(
                "payload length {}, expected 1",
                reply[6]
            )));
        }
        let code = reply[HEADER_LEN];
        POLLING_RATES
            .iter()
            .find_map(|&(c, hz)| (c == code).then_some(hz))
            .ok_or_else(|| unexpected(format!("uncaptured polling-rate code 0x{code:02X}")))
    }

    fn set_polling_rate(&self, _hz: u16) -> Result<(), KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying polling rate write is out of scope for Phase 1".into(),
        ))
    }

    fn get_debounce(&self) -> Result<u8, KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying debounce is not mapped yet: the captured 0x84 0x1E reply carries no payload"
                .into(),
        ))
    }

    fn set_debounce(&self, _ms: u8) -> Result<(), KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying debounce write is out of scope for Phase 1".into(),
        ))
    }

    fn get_sleep_time(&self) -> Result<SleepTimeSettings, KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying sleep timeout is not mapped yet: the 2-byte 0x84 0x13 reply is not decoded"
                .into(),
        ))
    }

    fn set_sleep_time(&self, _settings: &SleepTimeSettings) -> Result<(), KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying sleep timeout write is out of scope for Phase 1".into(),
        ))
    }

    fn reset(&self) -> Result<(), KeyboardError> {
        Err(KeyboardError::NotSupported(
            "Beiying factory reset is out of scope for Phase 1".into(),
        ))
    }
}
