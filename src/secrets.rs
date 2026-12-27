//! Windows DPAPI secret encryption (`CryptProtectData` / `CryptUnprotectData`, CurrentUser scope).
//! Protects API keys at rest in `altyazi_ayar.json` with a `"dpapi:"` prefix + base64 payload,
//! while remaining backwards-compatible with legacy plaintext values during automatic migration.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const DPAPI_PREFIX: &str = "dpapi:";

/// Returns true if the stored string is already protected with DPAPI.
pub fn is_protected(s: &str) -> bool {
    s.starts_with(DPAPI_PREFIX)
}

/// Encrypts a plaintext secret using Windows DPAPI (CurrentUser, non-interactive).
/// Empty input returns `Ok(String::new())`. Already-protected input is returned unchanged.
pub fn protect(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    if is_protected(plain) {
        return Ok(plain.to_string());
    }
    let bytes = plain.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &in_blob,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("DPAPI CryptProtectData failed: {e}"))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let encoded = b64_encode(slice);
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut _));
        Ok(format!("{DPAPI_PREFIX}{encoded}"))
    }
}

/// Decrypts a DPAPI-protected string. Strings without the `"dpapi:"` prefix are treated as
/// legacy plaintext and returned unchanged.
pub fn unprotect(stored: &str) -> Result<String, String> {
    let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) else {
        return Ok(stored.to_string());
    };
    let cipher = b64_decode(b64).ok_or_else(|| "DPAPI base64 payload invalid".to_string())?;
    if cipher.is_empty() {
        return Err("DPAPI payload empty".into());
    }
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("DPAPI CryptUnprotectData failed: {e}"))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let res = String::from_utf8(slice.to_vec())
            .map_err(|e| format!("DPAPI decrypted bytes are not valid UTF-8: {e}"));
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut _));
        res
    }
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, rem) = input.as_chunks::<3>();
    for &[a, b, c] in chunks {
        let n = ((a as u32) << 16) | ((b as u32) << 8) | (c as u32);
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_TABLE[(n & 0x3F) as usize] as char);
    }
    match rem {
        [a] => {
            let n = (u32::from(*a)) << 16;
            out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let (chunks, _) = bytes.as_chunks::<4>();
    for (idx, &[c0, c1, c2, c3]) in chunks.iter().enumerate() {
        let is_last = idx + 1 == chunks.len();
        let v0 = b64_val(c0)?;
        let v1 = b64_val(c1)?;
        match (c2, c3) {
            (b'=', b'=') if is_last => {
                out.push((v0 << 2) | (v1 >> 4));
            }
            (_, b'=') if is_last => {
                let v2 = b64_val(c2)?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push((v1 << 4) | (v2 >> 2));
            }
            (b'=', _) => return None,
            _ => {
                let v2 = b64_val(c2)?;
                let v3 = b64_val(c3)?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push((v1 << 4) | (v2 >> 2));
                out.push((v2 << 6) | v3);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, enc) in cases {
            assert_eq!(b64_encode(plain.as_bytes()), enc);
            assert_eq!(b64_decode(enc).as_deref(), Some(plain.as_bytes()));
        }
    }

    #[test]
    fn dpapi_protect_and_unprotect_roundtrip() {
        let secret = "sk-test-secret-key-1234567890:fx";
        let protected = protect(secret).expect("DPAPI protect should succeed on Windows");
        assert!(is_protected(&protected));
        assert!(!protected.contains(secret));
        let recovered = unprotect(&protected).expect("DPAPI unprotect should succeed");
        assert_eq!(recovered, secret);
    }

    #[test]
    fn unprotect_passes_through_legacy_plaintext() {
        let legacy = "legacy-plain-key:fx";
        assert!(!is_protected(legacy));
        assert_eq!(unprotect(legacy).unwrap(), legacy);
    }

    #[test]
    fn unprotect_rejects_corrupt_dpapi_payload() {
        assert!(unprotect("dpapi:!!!not-valid-base64!!!").is_err());
        assert!(unprotect("dpapi:Zm9vYmFy").is_err());
    }
}
