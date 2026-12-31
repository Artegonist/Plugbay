//! Single-chunk CMF command packets. Pairing proof precedes the encrypted session.
use crate::{Result, check, invalid};
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use hex_literal::hex;
use sha2::{Digest, Sha256};
pub const PREFIX: u8 = 0xf5;
pub const SERVICE: u128 = 0x0000fff0_0000_1000_8000_00805f9b34fb;
pub const TX: u128 = 0x0000fff2_0000_1000_8000_00805f9b34fb;
pub const RX: u128 = 0x0000fff1_0000_1000_8000_00805f9b34fb;
pub const SHELL_TX: u128 = 0x77d4ff01_2fe2_2334_0d35_9ccd078f529c;
pub const SHELL_RX: u128 = 0x77d4ff02_2fe2_2334_0d35_9ccd078f529c;
pub const CONFIRM: u32 = 0xffff804d;
pub const READY: u32 = 0xffff0004;
pub const NOTIFIED: u32 = 0x00650003;
pub const SHELL: &[u8] = b"AT GETSECRET\r\n";
pub type Key = [u8; 16];
pub const PAIR: u32 = 0xffff8047;
pub const PROOF: u32 = 0xffff0048;
pub const PHONE: u32 = 0xffff8049;
pub const MAC: u32 = 0xffff0049;
pub const NONCE: u32 = 0xffff804b;
pub const CHALLENGE: u32 = 0xffff004c;
pub const BATTERY: u32 = 0x005c0001;
pub const CLOCK: u32 = 0xffff8004;
pub const NOTIFY: u32 = 0x00650001;
const IV: Key = hex!("5051525354555657606162636465665a");
pub fn secret(line: &[u8]) -> Result<Key> {
    // Some watches echo the command or split the OK trailer onto its own line.
    let line = line.trim_ascii();
    let response = line
        .strip_prefix(SHELL.trim_ascii())
        .unwrap_or(line)
        .trim_ascii_start();
    let payload = response.strip_prefix(b"GETSECRET:").ok_or_else(invalid)?;
    let (bytes, tail) = payload.split_at_checked(32).ok_or_else(invalid)?;
    check(matches!(tail.trim_ascii(), b",OK" | b"OK") && bytes.iter().all(u8::is_ascii_hexdigit))?;
    let mut key = [0; 16];
    for (n, pair) in key.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *n = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| invalid())?, 16)
            .map_err(|_| invalid())?;
    }
    Ok(key)
}
pub fn signed(random: &Key, secret: &Key) -> Vec<u8> {
    let mut bytes = random.to_vec();
    bytes.extend(
        Sha256::new()
            .chain_update(random)
            .chain_update(secret)
            .finalize(),
    );
    bytes
}
pub fn verify(value: &[u8], secret: &Key) -> Result<Key> {
    use subtle::ConstantTimeEq;
    check(value.len() == 48)?;
    let mut nonce = [0; 16];
    nonce.copy_from_slice(&value[..16]);
    check(signed(&nonce, secret).ct_eq(value).into())?;
    Ok(nonce)
}
pub fn derive(data: &[u8], secret: &Key) -> Key {
    let digest = Sha256::new()
        .chain_update(data)
        .chain_update(secret)
        .finalize();
    let mut key = [0; 16];
    key.copy_from_slice(&digest[..16]);
    key
}
pub fn frame(op: u32, data: &[u8], key: Option<&Key>) -> Result<Vec<u8>> {
    check(data.len() <= 4096 && key.is_none() == matches!(op, PAIR | PROOF))?;
    let mut body = data.to_vec();
    body.extend(crc32fast::hash(data).to_le_bytes());
    if let Some(k) = key {
        body = cbc::Encryptor::<aes::Aes128>::new(k.into(), &IV.into())
            .encrypt_padded_vec_mut::<Pkcs7>(&body)
    }
    let [a, b, c, d] = op.to_be_bytes();
    let [h, l] = (body.len() as u16).to_be_bytes();
    let mut buf = vec![0xf5, h, l, a, b, 0, 1, 0, 1, c, d];
    buf.extend(body);
    Ok(buf)
}
/// Some firmware advertises 52 bytes but sends just the 48-byte proof.
/// A serial reader may also receive the CRC in the next notification.
pub fn omitted_proof_crc(raw: &[u8]) -> Option<[u8; 4]> {
    if raw.len() == 59 && raw.starts_with(&[PREFIX, 0, 52, 255, 255, 0, 1, 0, 1, 0, 0x48]) {
        Some(crc32fast::hash(&raw[11..]).to_le_bytes())
    } else {
        None
    }
}
pub fn parse(raw: &[u8], key: Option<&Key>) -> Result<(u32, Vec<u8>)> {
    check((15..=4123).contains(&raw.len()) && raw[0] == PREFIX && raw[5..9] == [0, 1, 0, 1])?;
    let len = 11 + u16::from_be_bytes([raw[1], raw[2]]) as usize;
    let op = u32::from_be_bytes([raw[3], raw[4], raw[9], raw[10]]);
    check(key.is_none() == matches!(op, PAIR | PROOF))?;
    if omitted_proof_crc(raw).is_some() {
        return Ok((op, raw[11..].to_vec()));
    }
    check(raw.len() == len)?;
    let body = if let Some(k) = key {
        cbc::Decryptor::<aes::Aes128>::new(k.into(), &IV.into())
            .decrypt_padded_vec_mut::<Pkcs7>(&raw[11..])
            .map_err(|_| invalid())?
    } else {
        raw[11..].to_vec()
    };
    check(body.len() >= 4)?;
    let (data, crc) = body.split_at(body.len() - 4);
    check(data.len() <= 4096 && crc32fast::hash(data).to_le_bytes() == crc)?;
    Ok((op, data.to_vec()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handshake() {
        let k = [5; 16];
        let a = [6; 16];
        let msg = signed(&a, &k);
        assert_eq!(verify(&msg, &k).unwrap(), a);
        assert!(verify(&msg, &a).is_err());
        let f = frame(PAIR, &msg, None).unwrap();
        assert_eq!(&f[..11], &hex!("f50034ffff000100018047"));
        assert_eq!(parse(&f, None).unwrap().1, msg);
        assert!(secret(b"GETSECRET:1").is_err());
        let reply = format!("AT GETSECRET\r\nGETSECRET:{}\r\nOK\r\n", "05".repeat(16));
        assert_eq!(secret(reply.as_bytes()).unwrap(), k);
        assert!(secret(reply.replace("OK", "ERROR").as_bytes()).is_err());
    }
    #[test]
    fn damaged() {
        let key = [9; 16];
        let mut f = frame(BATTERY, &[62, 0], Some(&key)).unwrap();
        assert_eq!(parse(&f, Some(&key)).unwrap(), (BATTERY, vec![62, 0]));
        for i in 0..f.len() {
            assert!(parse(&f[..i], Some(&key)).is_err());
        }
        f[12] ^= 1;
        assert!(parse(&f, Some(&key)).is_err());
        assert!(parse(&f, None).is_err());
    }
}
