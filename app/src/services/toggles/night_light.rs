//! Night light: its state in Windows' CloudStore, a small binary record Windows
//! watches and applies as soon as it changes (no documented API). The format, from
//! nightlight-cli and the sem-reg crate:
//!
//! ```text
//! 43 42 01 00 0a 02 01 00 2a 06   header
//! <epoch>                         Unix seconds, LEB128; must grow on every write
//! 2a 2b 0e <length> 43 42 01      length: LEB128, of 43 42 01 and the body up to its last 3 bytes
//! 00 [10 00] [d0 0a 02]           10 00 while on; d0 0a 02 when switched by hand (not the schedule)
//! c6 14 <FILETIME, LEB128> 00 00 00 00
//! ```

use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY, RRF_RT_REG_BINARY, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PWSTR, w};

const STORE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current";
const SUFFIX: &str = "$windows.data.bluelightreduction.bluelightreductionstate";
const LEAF: &str = "windows.data.bluelightreduction.bluelightreductionstate";
const HEADER: [u8; 10] = [0x43, 0x42, 0x01, 0x00, 0x0a, 0x02, 0x01, 0x00, 0x2a, 0x06];

fn varint(bytes: &[u8], i: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *bytes.get(*i)?;
        *i += 1;
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let b = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// (epoch, on) from a state record.
fn parse(bytes: &[u8]) -> Option<(u64, bool)> {
    let mut i = HEADER.len();
    if !bytes.starts_with(&HEADER) {
        return None;
    }
    let epoch = varint(bytes, &mut i)?;
    if bytes.get(i..i + 3)? != [0x2a, 0x2b, 0x0e] {
        return None;
    }
    i += 3;
    varint(bytes, &mut i)?;
    if bytes.get(i..i + 4)? != [0x43, 0x42, 0x01, 0x00] {
        return None;
    }
    i += 4;
    Some((epoch, bytes.get(i..i + 2) == Some(&[0x10, 0x00])))
}

/// A state record, switched by hand.
fn encode(on: bool, epoch: u64, filetime: u64) -> Vec<u8> {
    let mut body = vec![0x43, 0x42, 0x01, 0x00];
    if on {
        body.extend([0x10, 0x00]);
    }
    body.extend([0xd0, 0x0a, 0x02, 0xc6, 0x14]);
    push_varint(&mut body, filetime);
    body.extend([0x00, 0x00, 0x00, 0x00]);
    let mut out = HEADER.to_vec();
    push_varint(&mut out, epoch);
    out.extend([0x2a, 0x2b, 0x0e]);
    push_varint(&mut out, (body.len() - 3) as u64);
    out.extend(body);
    out
}

/// The state's key under the store: `default$…` so far, but newer builds put a GUID
/// in front of other records, so it's found by its suffix and cached once discovered.
fn key_path() -> Option<&'static str> {
    static CACHED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            let mut store = HKEY::default();
            // SAFETY: `store` is written by the call and closed below.
            if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(STORE), None, KEY_READ, &mut store) } != ERROR_SUCCESS {
                return None;
            }
            let mut found = None;
            let mut name = [0u16; 256];
            for index in 0.. {
                let mut len = name.len() as u32;
                // SAFETY: `name` holds `len` characters.
                let r: WIN32_ERROR = unsafe { RegEnumKeyExW(store, index, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) };
                if r != ERROR_SUCCESS {
                    break;
                }
                let sub = String::from_utf16_lossy(&name[..len as usize]);
                if sub.ends_with(SUFFIX) {
                    found = Some(format!("{STORE}\\{sub}\\{LEAF}"));
                    if sub.starts_with("default$") {
                        break;
                    }
                }
            }
            // SAFETY: opened above.
            unsafe {
                let _ = RegCloseKey(store);
            }
            found
        })
        .as_deref()
}

fn read(path: &str) -> Option<Vec<u8>> {
    let mut bytes = vec![0u8; 256];
    let mut len = bytes.len() as u32;
    // SAFETY: `bytes` holds `len` bytes.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), w!("Data"), RRF_RT_REG_BINARY, None, Some(bytes.as_mut_ptr().cast()), Some(&mut len)) };
    if r != ERROR_SUCCESS {
        return None;
    }
    bytes.truncate(len as usize);
    Some(bytes)
}

/// `None` on a PC that never had night light (no state yet).
pub fn is_on() -> Option<bool> {
    parse(&read(&key_path()?)?).map(|(_, on)| on)
}

pub fn set(on: bool) -> Result<(), String> {
    let path = key_path().ok_or("no night light state")?;
    let (epoch, _) = read(&path).as_deref().and_then(parse).ok_or("night light state in an unknown format")?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let filetime = (now.as_nanos() / 100) as u64 + 116_444_736_000_000_000;
    let bytes = encode(on, now.as_secs().max(epoch + 2), filetime);
    // SAFETY: `bytes` outlives the call and its length is given.
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), w!("Data"), REG_BINARY.0, Some(bytes.as_ptr().cast()), bytes.len() as u32) };
    if r == ERROR_SUCCESS { Ok(()) } else { Err(format!("night light: {r:?}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn reads_and_writes_the_state() {
        // On, switched by hand (sem-reg's longest test vector).
        let on = hex("43 42 01 00 0a 02 01 00 2a 06 ae 81 d2 a9 06 2a 2b 0e 15 43 42 01 00 10 00 d0 0a 02 c6 14 e6 fd 92 d6 a9 91 81 ed 01 00 00 00 00");
        let (epoch, lit) = parse(&on).unwrap();
        assert!(lit);
        let mut i = 30;
        let filetime = varint(&on, &mut i).unwrap();
        assert_eq!(encode(true, epoch, filetime), on);
        // Off, by the schedule (as a PC had it).
        let off = hex("43 42 01 00 0a 02 01 00 2a 06 8e 83 9c d0 06 2a 2b 0e 10 43 42 01 00 c6 14 85 b6 84 fb cd 8b b9 ee 01 00 00 00 00");
        assert_eq!(parse(&off).map(|(_, on)| on), Some(false));
        // Off by hand: the length counts the marker.
        let manual_off = encode(false, epoch, filetime);
        assert_eq!(manual_off[18], 0x13);
        assert_eq!(parse(&manual_off).map(|(_, on)| on), Some(false));
        assert_eq!(parse(&[1, 2, 3]), None);
    }

    #[test]
    fn varints_round_trip() {
        let mut out = Vec::new();
        push_varint(&mut out, 1_697_624_328);
        assert_eq!(out, hex("88 e2 be a9 06"));
        assert_eq!(varint(&out, &mut 0), Some(1_697_624_328));
    }
}
