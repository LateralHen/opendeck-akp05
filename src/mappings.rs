use mirajazz::{
    device::DeviceQuery,
    types::{HidDeviceInfo, ImageFormat, ImageMirroring, ImageMode, ImageRotation},
};

// Must be unique between all the plugins, 2 characters long and match `DeviceNamespace` field in `manifest.json`
pub const DEVICE_NAMESPACE: &str = "a5";

pub const ROW_COUNT: usize = 2;
pub const COL_COUNT: usize = 5;
pub const KEY_COUNT: usize = 10;
pub const ENCODER_COUNT: usize = 4;

/// Virtual touchpoints for the touch strip swipes: 0 = swipe left, 1 = swipe right.
/// OpenDeck shows them as two extra slots (Keypad positions KEY_COUNT..), so any action
/// can be bound to a swipe, e.g. the built-in "Switch Profile" to emulate pages
pub const TOUCHPOINT_COUNT: usize = 2;

#[derive(Debug, Clone)]
pub enum Kind {
    Akp05,
}

pub const AJAZZ_VID: u16 = 0x0300;

pub const C_3004_PID: u16 = 0x3004;

// Vendor interface: usage page 0xFFA0 (65440), usage id 1
pub const AKP05_QUERY: DeviceQuery = DeviceQuery::new(65440, 1, AJAZZ_VID, C_3004_PID);

pub const QUERIES: [DeviceQuery; 1] = [AKP05_QUERY];

impl Kind {
    /// Matches devices VID+PID pairs to correct kinds
    pub fn from_vid_pid(vid: u16, pid: u16) -> Option<Self> {
        match (vid, pid) {
            (AJAZZ_VID, C_3004_PID) => Some(Kind::Akp05),
            _ => None,
        }
    }

    /// There is no point relying on manufacturer/device names reported by the USB stack,
    /// so we return custom names for all the kinds of devices
    pub fn human_name(&self) -> String {
        match &self {
            Self::Akp05 => "Ajazz AKP05",
        }
        .to_string()
    }

    /// Returns protocol version for device
    pub fn protocol_version(&self) -> usize {
        match self {
            Self::Akp05 => 3,
        }
    }

    /// Image format of the 10 LCD keys
    pub fn key_image_format(&self) -> ImageFormat {
        ImageFormat {
            mode: ImageMode::JPEG,
            size: (120, 120),
            rotation: ImageRotation::Rot180,
            mirror: ImageMirroring::None,
        }
    }

    /// Image format of the 4 touch strip zones, one above each knob
    pub fn encoder_image_format(&self) -> ImageFormat {
        ImageFormat {
            mode: ImageMode::JPEG,
            size: (176, 112),
            rotation: ImageRotation::Rot180,
            mirror: ImageMirroring::None,
        }
    }
}

/// Maps an OpenDeck key position (0-4 top row, 5-9 bottom row) to mirajazz image index.
///
/// mirajazz sends images to slot `index + 1`; on the AKP05 the top row lives in slots 11-15,
/// the bottom row in slots 6-10 and the touch strip zones in slots 1-4.
pub fn key_image_index(position: u8) -> u8 {
    if position < 5 { position + 10 } else { position }
}

/// Maps a knob (0-3, left to right) to the image index of the strip zone above it (slots 1-4)
pub fn encoder_image_index(encoder: u8) -> u8 {
    encoder
}

#[derive(Debug, Clone)]
pub struct CandidateDevice {
    pub id: String,
    pub dev: HidDeviceInfo,
    pub kind: Kind,
}
