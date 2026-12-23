pub use protocol::{
    PRODUCT_ID,
    VENDOR_ID,
};

pub const MANUFACTURER_NAME: &'static str = "switch";
pub const PRODUCT_NAME: &'static str = "SpookyWave";

pub const DEVICE_INTERFACE_GUIDS: &[&str] = &["{6D39F0D2-9A44-4ACA-9AA9-CFF9AAC7A0AD}"];

pub const FIRMWARE_VERSION_STR: &str = env!("CARGO_PKG_VERSION");
