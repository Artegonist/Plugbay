//! Pure packet codecs, shared by the host and simulator.
pub mod bose;
pub mod cmf_watch;
pub mod drivers;
pub mod earbuds;
pub mod galaxy;
pub mod gatt;
pub mod huawei_freebuds;
pub mod nothing_cmf_buds;
pub mod realme;
pub mod sony;
pub mod soundcore;
pub use drivers::{DeviceDriver, Transport};
pub type Result<T> = std::io::Result<T>;
pub fn invalid() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "Некорректный пакет устройства",
    )
}
pub fn check(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid()) }
}
pub fn percent(v: u8) -> Option<u8> {
    (v <= 100).then_some(v)
}
pub fn xmodem(bytes: &[u8]) -> u16 {
    let mut v = 0u16;
    for b in bytes {
        v ^= u16::from(*b) << 8;
        for _ in 0..8 {
            v = (v << 1) ^ if v & 0x8000 != 0 { 0x1021 } else { 0 }
        }
    }
    v
}
fn reflected(bytes: &[u8], mut v: u16) -> u16 {
    for b in bytes {
        v ^= u16::from(*b);
        for _ in 0..8 {
            v = (v >> 1) ^ if v & 1 != 0 { 0xa001 } else { 0 }
        }
    }
    v
}
pub fn arc(bytes: &[u8]) -> u16 {
    reflected(bytes, 0)
}
pub fn modbus(bytes: &[u8]) -> u16 {
    reflected(bytes, 0xffff)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_vectors() {
        let v = b"123456789";
        assert_eq!(xmodem(v), 0x31c3);
        assert_eq!(arc(v), 0xbb3d);
        assert_eq!(modbus(v), 0x4b37);
    }
}
