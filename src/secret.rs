//! Keys at rest, hashes and random bytes, all through Windows itself.
use crate::config::write_whole;
use serde_json::Value;
use std::path::{Path, PathBuf};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::*,
};
use windows::core::PCWSTR;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            let digit = B64[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= c.len() { digit } else { '=' });
        }
    }
    out
}
pub fn unb64(s: &str) -> Option<Vec<u8>> {
    let s = s.as_bytes();
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let pad = s.iter().rev().take_while(|b| **b == b'=').count();
    if pad > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for c in s[..s.len() - pad].chunks(4) {
        let mut n = 0u32;
        for b in c {
            n = n << 6 | B64.iter().position(|x| x == b)? as u32;
        }
        n <<= 6 * (4 - c.len());
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}
/// Is this a WireGuard key: 32 bytes in base64?
pub fn is_key(s: &str) -> bool {
    unb64(s).is_some_and(|k| k.len() == 32)
}

pub fn sha256(data: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out)
            .ok()
            .ok()?
    };
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn random(buf: &mut [u8]) {
    let ok = unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    // Carrying on with a guessable key would be worse than stopping.
    assert!(ok.is_ok(), "Windows gave no random numbers");
}

/// Mixed into the encryption so other programs can't decrypt our files by asking blindly.
const ENTROPY: &[u8] = b"SplitPass WARP identity v1";

/// Windows encryption for this user on this PC only.
fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let blob = |d: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: d.len() as u32,
        pbData: d.as_ptr() as _,
    };
    let (src, salt, mut out) = (blob(data), blob(ENTROPY), CRYPT_INTEGER_BLOB::default());
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        if lock {
            CryptProtectData(
                &src,
                PCWSTR::null(),
                Some(&salt),
                None,
                None,
                flags,
                &mut out,
            )
            .ok()?;
        } else {
            CryptUnprotectData(&src, None, Some(&salt), None, None, flags, &mut out).ok()?;
        }
        let part = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let v = part.to_vec();
        part.fill(0);
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

/// One JSON object on disk that holds private keys, so it is only ever written encrypted.
pub struct Vault(pub PathBuf);
impl Vault {
    /// A file that can't be read, such as one copied from another PC, is moved aside as `.bad`.
    pub fn read<T>(&self, parse: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let text = std::fs::read_to_string(&self.0).ok()?;
        let go = || {
            let mut plain = crypt(&unb64(text.trim())?, false)?;
            let v = serde_json::from_slice(&plain).ok();
            plain.fill(0);
            parse(&v?)
        };
        go().or_else(|| {
            let mut to = self.0.clone().into_os_string();
            to.push(".bad");
            let _ = std::fs::rename(&self.0, to);
            None
        })
    }
    pub fn write(&self, v: &Value) -> Result<(), String> {
        let sealed =
            crypt(v.to_string().as_bytes(), true).ok_or("Windows couldn't encrypt the file.")?;
        write_whole(&self.0, b64(&sealed).as_bytes()).map_err(|e| e.to_string())
    }
    pub fn delete(&self) {
        let _ = std::fs::remove_file(&self.0);
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dir;
    use serde_json::json;
    #[test]
    fn base64() {
        for (plain, code) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(b64(plain.as_bytes()), code);
            assert_eq!(unb64(code).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(unb64(&b64(&all)).unwrap(), all);
        for bad in ["Zg", "Zg=", "Z===", "Zg==Zg==", "Zm9*", "=Zg="] {
            assert_eq!(unb64(bad), None, "{bad}");
        }
        assert!(is_key(&b64(&[7; 32])) && !is_key(&b64(&[7; 31])) && !is_key("abc"));
    }
    #[test]
    fn hashes() {
        assert_eq!(
            sha256(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[test]
    fn keys_are_encrypted_and_bad_files_move_aside() {
        let d = Dir::new("vault");
        let v = Vault(d.0.join("warp.json"));
        assert_eq!(v.read(|v| Some(v.clone())), None);
        v.write(&json!({"key": "secret-words"})).unwrap();
        assert!(
            !std::fs::read_to_string(v.path())
                .unwrap()
                .contains("secret")
        );
        assert_eq!(
            v.read(|v| v["key"].as_str().map(str::to_string)).as_deref(),
            Some("secret-words")
        );
        std::fs::write(v.path(), "not ours").unwrap();
        assert_eq!(v.read(|v| Some(v.clone())), None);
        assert!(d.0.join("warp.json.bad").exists() && !v.path().exists());
    }
}
