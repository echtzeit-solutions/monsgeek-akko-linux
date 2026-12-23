//! Typed key names must resolve on the connected board, not on the generic matrix.
//! Runs against a recording transport; no hardware needed.

use iot_driver::keymap::{self, Layer};
use iot_driver::profile::ProfileRegistry;
use monsgeek_keyboard::{ProtocolFamily, RyKeyboard};
use monsgeek_transport::protocol::{HidUsage, MatrixPos, Profile, cmd, matrix};
use monsgeek_transport::{
    ChecksumType, FlowControlTransport, Transport, TransportDeviceInfo, TransportError,
    TransportType, VendorEvent,
};
use std::sync::{Arc, Mutex};

const FUN60_PRO: i32 = 2305;
const M1_V5_HE: i32 = 2949;

struct Recorder {
    info: TransportDeviceInfo,
    sent: Mutex<Vec<(u8, Vec<u8>)>>,
}

impl Transport for Recorder {
    fn send_report(&self, cmd: u8, data: &[u8], _: ChecksumType) -> Result<(), TransportError> {
        self.sent.lock().unwrap().push((cmd, data.to_vec()));
        Ok(())
    }
    fn read_report(&self) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Disconnected)
    }
    fn read_event(&self, _: u32) -> Result<Option<VendorEvent>, TransportError> {
        Ok(None)
    }
    fn device_info(&self) -> &TransportDeviceInfo {
        &self.info
    }
    fn is_connected(&self) -> bool {
        true
    }
    fn close(&self) -> Result<(), TransportError> {
        Ok(())
    }
    fn get_battery_status(&self) -> Result<(u8, bool, bool), TransportError> {
        Err(TransportError::Disconnected)
    }
}

/// A board with its names and factory keycodes resolved as `open_keyboard` does.
fn board(device_id: Option<i32>, pid: u16) -> (RyKeyboard, Arc<Recorder>) {
    let recorder = Arc::new(Recorder {
        info: TransportDeviceInfo {
            vid: 0x3151,
            pid,
            transport_type: TransportType::HidWired,
            is_dongle: false,
            device_path: String::new(),
            serial: None,
            product_name: None,
        },
        sent: Mutex::default(),
    });
    let mut kb = RyKeyboard::new(
        Arc::new(FlowControlTransport::new(recorder.clone())),
        98,
        true,
        ProtocolFamily::Ry5088,
    );
    if let Some(id) = device_id {
        let registry = ProfileRegistry::with_builtins();
        kb.set_matrix_key_names(
            registry
                .resolve_matrix_key_names(device_id, 0x3151, pid)
                .unwrap(),
        );
        let matrix = registry
            .get_device_matrix(0x3151, pid, id)
            .expect("needs data/device_matrices.json");
        kb.set_matrix_defaults(matrix.matrix.clone());
    }
    kb.set_active_profile(Profile::try_from(2).unwrap());
    (kb, recorder)
}

fn position(kb: &RyKeyboard, name: &str) -> u8 {
    keymap::parse_key_ref(kb, name).unwrap().index.get()
}

#[test]
fn fun60_modifiers_resolve_to_their_own_keys() {
    let (kb, _) = board(Some(FUN60_PRO), 0x502F);
    for (name, expected) in [
        ("LMeta", 17),
        ("Win", 17),
        ("LAlt", 23),
        ("RAlt", 65),
        ("Fn", 71),
        ("Menu", 77),
        ("RCtl", 83),
        ("RCtrl", 83),
        ("caps", 3),
        ("CapsLock", 3),
        ("Backspace", 79),
        ("Return", 81),
        ("Spc", 41),
    ] {
        assert_eq!(position(&kb, name), expected, "{name}");
    }
    let fn_menu = keymap::parse_key_ref(&kb, "Fn+Menu").unwrap();
    assert_eq!((fn_menu.index.get(), fn_menu.layer), (77, Layer::Fn));
    // Positions stay positions, digits included.
    assert_eq!(position(&kb, "#83"), 83);
    assert_eq!(position(&kb, "7"), 7);
    assert!(keymap::parse_key_ref(&kb, "#126").is_err());
    // A key this board does not have is an error, not some other key.
    assert!(keymap::parse_key_ref(&kb, "F12").is_err());
}

/// Every name the generic table offered still means the same key on the M1 V5.
/// The two exceptions are keys the M1 V5 does not have.
#[test]
fn m1_v5_names_are_unchanged() {
    let (kb, _) = board(Some(M1_V5_HE), 0x5030);
    let mut missing = Vec::new();
    for i in 0..matrix::KEY_COUNT {
        let name = matrix::key_name(MatrixPos::new(i));
        if name == "?" || name.parse::<u8>().is_ok() {
            continue;
        }
        match keymap::parse_key_ref(&kb, name) {
            Ok(found) => assert_eq!(found.index.get(), i, "{name}"),
            Err(_) => missing.push(name),
        }
    }
    assert_eq!(missing, ["IntlBs", "IntlRo"]);
}

#[test]
fn unknown_board_keeps_the_generic_names() {
    let (kb, _) = board(None, 0x5030);
    assert_eq!(position(&kb, "LAlt"), 17);
    assert_eq!(position(&kb, "F12"), 72);
}

#[test]
fn fn_is_a_remap_everywhere_but_on_the_fn_key() {
    let (kb, _) = board(Some(FUN60_PRO), 0x502F);
    let fn_action = [10, 1, 0, 0];
    let default_at = |i| keymap::device_default_keycode(&kb, MatrixPos::new(i));
    assert_eq!(default_at(71), HidUsage::NONE);
    assert!(!keymap::is_user_remap(&fn_action, default_at(71)));
    assert!(keymap::is_user_remap(&fn_action, default_at(77)));
}

#[test]
fn resetting_the_fn_key_restores_fn() {
    let (kb, recorder) = board(Some(FUN60_PRO), 0x502F);
    keymap::reset_key(&kb, MatrixPos::new(71), Layer::Base).unwrap();
    let sent = recorder.sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, cmd::SET_KEYMATRIX);
    assert_eq!(sent[0].1[..2], [2, 71]);
    assert_eq!(sent[0].1[7..11], [10, 1, 0, 0]);
}

#[test]
fn swap_moves_whole_entries() {
    let (kb, recorder) = board(Some(FUN60_PRO), 0x502F);
    let fn_key = [10, 1, 0, 0];
    let combo = [0, 1, 6, 0];
    kb.swap_keys(kb.active_profile(), 71, fn_key, 77, combo)
        .unwrap();
    let sent = recorder.sent.lock().unwrap();
    let written: Vec<_> = sent
        .iter()
        .map(|(_, d)| (d[1], d[7..11].to_vec()))
        .collect();
    assert_eq!(written, [(71, combo.to_vec()), (77, fn_key.to_vec())]);
}
