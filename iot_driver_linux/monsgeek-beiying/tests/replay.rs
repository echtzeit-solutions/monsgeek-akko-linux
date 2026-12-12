//! Replay tests driving `BeiyingKeyboard` against the captured USB fixtures.
//!
//! Frames are addressed by their Wireshark frame number, the same numbers the
//! crate's comments cite.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use monsgeek_beiying::{BeiyingKeyboard, REPORT_LEN, ReportIo};
use monsgeek_keyboard::{Keyboard, KeyboardError, SleepTimeSettings};
use monsgeek_transport::protocol::Profile;
use monsgeek_transport::{TransportDeviceInfo, TransportType};
use pcap_parser::pcapng::Block;
use pcap_parser::{PcapBlockOwned, PcapNGSlice};

/// A Linux usbmon capture (`LINKTYPE_USB_LINUX_MMAPPED`).
struct Capture {
    name: &'static str,
    frames: Vec<Frame>,
}

struct Frame {
    number: usize,
    transfer_type: u8,
    data: Vec<u8>,
}

const USBMON_HEADER_LEN: usize = 64;
const USBMON_TRANSFER_INTERRUPT: u8 = 1;
const USBMON_TRANSFER_CONTROL: u8 = 2;

impl Capture {
    fn load(name: &'static str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(format!("{name}.pcapng"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut number = 0;
        let frames = PcapNGSlice::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{name}.pcapng: {e:?}"))
            .filter_map(|block| match block.expect("valid pcapng block") {
                PcapBlockOwned::NG(Block::EnhancedPacket(epb)) => {
                    number += 1;
                    let header = &epb.data[..USBMON_HEADER_LEN];
                    let captured = u32::from_le_bytes(header[36..40].try_into().unwrap()) as usize;
                    Some(Frame {
                        number,
                        transfer_type: header[9],
                        data: epb.data[USBMON_HEADER_LEN..USBMON_HEADER_LEN + captured].to_vec(),
                    })
                }
                _ => None,
            })
            .collect();
        Self { name, frames }
    }

    /// Payload of frame `number`.
    fn frame(&self, number: usize) -> Vec<u8> {
        let frame = self
            .frames
            .iter()
            .find(|f| f.number == number)
            .unwrap_or_else(|| panic!("{} has no Frame {number}", self.name));
        assert!(
            !frame.data.is_empty(),
            "{} Frame {number} carries no data",
            self.name
        );
        frame.data.clone()
    }

    /// Every 0x09 report, both directions, in capture order.
    fn reports(&self) -> impl Iterator<Item = &Frame> {
        self.frames
            .iter()
            .filter(|f| f.transfer_type == USBMON_TRANSFER_INTERRUPT && !f.data.is_empty())
    }
}

const CAPTURES: [&str; 7] = [
    "beiying-connect",
    "get-debounce",
    "get-polling-rate",
    "get-polling-rate-codes",
    "get-profile",
    "get-profile-p2",
    "get-sleep-time",
];

/// Serves canned replies and records what the backend sends. Clones share
/// state, so a test keeps one clone to inspect after handing the other over.
#[derive(Clone, Default)]
struct ReplayIo(Arc<Mutex<ReplayState>>);

#[derive(Default)]
struct ReplayState {
    replies: VecDeque<Vec<u8>>,
    sent: Vec<Vec<u8>>,
}

impl ReplayIo {
    fn new(replies: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self(Arc::new(Mutex::new(ReplayState {
            replies: replies.into_iter().collect(),
            sent: Vec::new(),
        })))
    }

    fn sent(&self) -> Vec<Vec<u8>> {
        self.0.lock().unwrap().sent.clone()
    }
}

impl ReportIo for ReplayIo {
    fn write_report(&self, report: &[u8; REPORT_LEN]) -> Result<(), KeyboardError> {
        self.0.lock().unwrap().sent.push(report.to_vec());
        Ok(())
    }

    fn read_report(&self, buf: &mut [u8; REPORT_LEN], _: i32) -> Result<usize, KeyboardError> {
        let Some(reply) = self.0.lock().unwrap().replies.pop_front() else {
            return Ok(0);
        };
        buf[..reply.len()].copy_from_slice(&reply);
        Ok(reply.len())
    }
}

fn checksum(report: &[u8]) -> u8 {
    !report[..REPORT_LEN - 1]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b))
}

fn device_info() -> TransportDeviceInfo {
    TransportDeviceInfo {
        vid: 0x38EE,
        pid: 0x0016,
        is_dongle: false,
        transport_type: TransportType::HidWired,
        device_path: String::new(),
        serial: None,
        product_name: Some("TAC75 HE".into()),
    }
}

/// Connect with the captured handshake reply, then serve `replies`.
fn connect(
    uuid_reply: Vec<u8>,
    replies: impl IntoIterator<Item = Vec<u8>>,
) -> (BeiyingKeyboard<ReplayIo>, ReplayIo) {
    let io = ReplayIo::new(std::iter::once(uuid_reply).chain(replies));
    let kb = BeiyingKeyboard::connect(device_info(), io.clone()).expect("connect handshake");
    (kb, io)
}

#[test]
fn every_captured_report_is_64_bytes_with_a_valid_checksum() {
    for name in CAPTURES {
        let capture = Capture::load(name);
        let mut count = 0;
        for frame in capture.reports() {
            assert_eq!(
                frame.data.len(),
                REPORT_LEN,
                "{name} Frame {}",
                frame.number
            );
            assert_eq!(frame.data[0], 0x09, "{name} Frame {}", frame.number);
            assert_eq!(
                frame.data[REPORT_LEN - 1],
                checksum(&frame.data),
                "{name} Frame {} checksum",
                frame.number
            );
            count += 1;
        }
        assert!(count >= 4, "{name} holds a handshake and one exchange");
    }
}

#[test]
fn connect_and_get_version_send_the_captured_requests() {
    let capture = Capture::load("beiying-connect");
    let descriptor = capture
        .frames
        .iter()
        .find(|f| f.transfer_type == USBMON_TRANSFER_CONTROL && !f.data.is_empty())
        .expect("device descriptor");
    assert_eq!(descriptor.number, 1);
    let bcd_device = u16::from_le_bytes([descriptor.data[12], descriptor.data[13]]);

    let (kb, io) = connect(capture.frame(9), [capture.frame(13)]);
    assert_eq!(kb.uuid(), &[0x11, 0x00, 0x00, 0x00, 0x00, 0x59]);

    let version = kb.get_version().expect("version");
    assert_eq!(version.raw, bcd_device);
    assert_eq!(version.format(), "v108");

    assert_eq!(io.sent(), [capture.frame(7), capture.frame(11)]);
}

#[test]
fn get_polling_rate_sends_the_captured_request() {
    let capture = Capture::load("get-polling-rate");
    let (kb, io) = connect(capture.frame(9), [capture.frame(17)]);

    assert_eq!(kb.get_polling_rate().expect("polling rate"), 4000);
    assert_eq!(io.sent(), [capture.frame(7), capture.frame(15)]);
}

#[test]
fn every_captured_polling_rate_code_maps_to_its_rate() {
    let capture = Capture::load("get-polling-rate-codes");
    // Reply frame per rate; each request is two frames earlier and the
    // handshake reply four frames earlier.
    for (reply, hz) in [
        (11, 125),
        (23, 250),
        (35, 500),
        (47, 1000),
        (59, 2000),
        (71, 4000),
        (83, 8000),
    ] {
        let (kb, io) = connect(capture.frame(reply - 4), [capture.frame(reply)]);
        assert_eq!(kb.get_polling_rate().expect("polling rate"), hz);
        assert_eq!(io.sent()[1], capture.frame(reply - 2), "{hz} Hz request");
    }
}

#[test]
fn uncaptured_polling_rate_code_is_rejected() {
    let capture = Capture::load("get-polling-rate");
    let mut reply = capture.frame(17);
    reply[7] = 0x07;
    reply[REPORT_LEN - 1] = checksum(&reply);
    let (kb, _) = connect(capture.frame(9), [reply]);

    assert!(matches!(
        kb.get_polling_rate(),
        Err(KeyboardError::UnexpectedResponse(_))
    ));
}

#[test]
fn get_profile_reads_the_captured_slot() {
    let p1 = Capture::load("get-profile");
    let (kb, io) = connect(p1.frame(9), [p1.frame(13)]);
    assert_eq!(kb.get_profile().expect("profile"), Profile::ALL[0]);
    // This capture's handshake request is the vendor tool's heartbeat form,
    // which sets pkt[6] = 6; we send the connect form (get-profile-p2 Frame 5).
    assert_eq!(io.sent()[1], p1.frame(11));

    let p2 = Capture::load("get-profile-p2");
    let (kb, io) = connect(p2.frame(7), [p2.frame(11)]);
    assert_eq!(kb.get_profile().expect("profile"), Profile::ALL[1]);
    assert_eq!(io.sent(), [p2.frame(5), p2.frame(9)]);
}

#[test]
fn reply_to_another_command_is_skipped() {
    let capture = Capture::load("get-polling-rate");
    let stale = capture.frame(9);
    let (kb, _) = connect(capture.frame(9), [stale, capture.frame(17)]);

    assert_eq!(kb.get_polling_rate().expect("polling rate"), 4000);
}

#[test]
fn missing_reply_times_out() {
    let capture = Capture::load("beiying-connect");
    let (kb, _) = connect(capture.frame(9), []);

    assert!(matches!(kb.get_version(), Err(KeyboardError::Timeout)));
}

#[test]
fn unmapped_queries_and_writes_send_nothing() {
    let capture = Capture::load("beiying-connect");
    let (kb, io) = connect(capture.frame(9), []);

    let results = [
        kb.get_debounce().map(drop),
        kb.get_sleep_time().map(drop),
        kb.set_profile(Profile::ALL[0]),
        kb.set_polling_rate(1000),
        kb.set_debounce(5),
        kb.set_sleep_time(&SleepTimeSettings::default()),
        kb.reset(),
    ];
    for result in results {
        assert!(matches!(result, Err(KeyboardError::NotSupported(_))));
    }
    assert_eq!(io.sent().len(), 1, "only the handshake is sent");
}
