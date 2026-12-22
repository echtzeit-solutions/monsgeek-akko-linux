//! GET_MACRO decoding, against a scripted transport (no hardware needed).

use monsgeek_keyboard::{KeyboardInterface, ProtocolFamily};
use monsgeek_transport::protocol::{MacroSlot, cmd};
use monsgeek_transport::{
    ChecksumType, FlowControlTransport, Transport, TransportDeviceInfo, TransportError,
    TransportType, VendorEvent,
};
use std::sync::Arc;

/// Answers every read with the same page.
struct OnePage {
    info: TransportDeviceInfo,
    page: Vec<u8>,
}

impl Transport for OnePage {
    fn send_report(&self, _: u8, _: &[u8], _: ChecksumType) -> Result<(), TransportError> {
        Ok(())
    }
    fn read_report(&self) -> Result<Vec<u8>, TransportError> {
        Ok(self.page.clone())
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

#[test]
fn repeat_count_equal_to_the_command_byte_is_not_an_echo() {
    // Repeat 139 (0x8B, the GET_MACRO command byte), then Q down and Q up.
    let mut page = vec![cmd::GET_MACRO, 0, 20, 130, 20, 2];
    page.resize(64, 0);
    let transport = Arc::new(OnePage {
        info: TransportDeviceInfo {
            vid: 0x3151,
            pid: 0x5030,
            transport_type: TransportType::HidWired,
            is_dongle: false,
            device_path: String::new(),
            serial: None,
            product_name: None,
        },
        page: page.clone(),
    });
    let kb = KeyboardInterface::new(
        Arc::new(FlowControlTransport::new(transport)),
        98,
        true,
        ProtocolFamily::Ry5088,
    );
    assert_eq!(kb.get_macro(MacroSlot::try_from(0).unwrap()).unwrap(), page);
}
