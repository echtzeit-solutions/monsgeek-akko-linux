//! MonsGeek FUN60 Pro Tri-mode (firmware device ID 2305), checked against the
//! factory keymatrix read from the board. The matrix database lists the same layout
//! but, as for every board, leaves the Fn key unnamed.
use super::DeviceProfile;

pub struct Fun60ProProfile;

impl DeviceProfile for Fun60ProProfile {
    fn id(&self) -> u32 {
        2305
    }
    fn vid(&self) -> u16 {
        0x3151
    }
    fn pid(&self) -> u16 {
        0x502f
    }
    fn name(&self) -> &str {
        "fun60pro"
    }
    fn display_name(&self) -> &str {
        "MonsGeek FUN60 Pro Tri-mode"
    }
    fn key_count(&self) -> u8 {
        61
    }
    fn matrix_size(&self) -> usize {
        84
    }
    fn matrix_defaults(&self) -> &[u8] {
        &FUN60_MATRIX_DEFAULTS
    }
    fn matrix_key_name(&self, position: u8) -> &str {
        FUN60_KEY_NAMES
            .get(position as usize)
            .copied()
            .unwrap_or("")
    }
    fn has_magnetism(&self) -> bool {
        true
    }
    fn fn_layer_win(&self) -> u8 {
        2
    }
    fn fn_layer_mac(&self) -> u8 {
        2
    }
}

pub const FUN60_MATRIX_DEFAULTS: [u8; 126] = [
    0, 41, 43, 57, 225, 224, // 0-5
    0, 30, 20, 4, 0, 0, // 6-11
    0, 31, 26, 22, 29, 227, // 12-17
    0, 32, 8, 7, 27, 226, // 18-23
    0, 33, 21, 9, 6, 0, // 24-29
    0, 34, 23, 10, 25, 0, // 30-35
    0, 35, 28, 11, 5, 44, // 36-41
    0, 36, 24, 13, 17, 0, // 42-47
    0, 37, 12, 14, 16, 0, // 48-53
    0, 38, 18, 15, 54, 0, // 54-59
    0, 39, 19, 51, 55, 230, // 60-65
    0, 45, 47, 52, 56, 0, // 66-71 (71 is the special Fn config)
    0, 46, 48, 0, 229, 101, // 72-77
    0, 42, 49, 40, 0, 228, // 78-83
    0, 0, 0, 0, 0, 0, // 84-89
    0, 0, 0, 0, 0, 0, // 90-95
    0, 0, 0, 0, 0, 0, // 96-101
    0, 0, 0, 0, 0, 0, // 102-107
    0, 0, 0, 0, 0, 0, // 108-113
    0, 0, 0, 0, 0, 0, // 114-119
    0, 0, 0, 0, 0, 0, // 120-125
];

pub const FUN60_KEY_NAMES: &[&str] = &[
    "", "Esc", "Tab", "Caps", "LShift", "LCtrl", // 0-5
    "", "1", "Q", "A", "", "", // 6-11
    "", "2", "W", "S", "Z", "LWin", // 12-17
    "", "3", "E", "D", "X", "LAlt", // 18-23
    "", "4", "R", "F", "C", "", // 24-29
    "", "5", "T", "G", "V", "", // 30-35
    "", "6", "Y", "H", "B", "Space", // 36-41
    "", "7", "U", "J", "N", "", // 42-47
    "", "8", "I", "K", "M", "", // 48-53
    "", "9", "O", "L", ",", "", // 54-59
    "", "0", "P", ";", ".", "RAlt", // 60-65
    "", "-", "[", "'", "/", "Fn", // 66-71
    "", "=", "]", "", "RShift", "Menu", // 72-77
    "", "Bksp", "\\", "Enter", "", "RCtrl", // 78-83
    "", "", "", "", "", "", // 84-89
    "", "", "", "", "", "", // 90-95
    "", "", "", "", "", "", // 96-101
    "", "", "", "", "", "", // 102-107
    "", "", "", "", "", "", // 108-113
    "", "", "", "", "", "", // 114-119
    "", "", "", "", "", "", // 120-125
];
