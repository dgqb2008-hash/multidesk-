//! 桌面密码的 Windows DPAPI 加密存储（零外部依赖）。
//!
//! 密文按用户账户隔离，只有当前 Windows 用户可解密；配置文件中不保存明文密码。
use std::ffi::c_void;
use std::ptr;

use crate::win32::{self, DATA_BLOB, LPCWSTR};

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
const ENTROPY: &[u8] = b"MultiDesk.DesktopPassword.v1";
const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        pDataIn: *const DATA_BLOB,
        szDataDescr: LPCWSTR,
        pOptionalEntropy: *const DATA_BLOB,
        pvReserved: *const c_void,
        pPromptStruct: *const c_void,
        dwFlags: u32,
        pDataOut: *mut DATA_BLOB,
    ) -> win32::BOOL;
    fn CryptUnprotectData(
        pDataIn: *const DATA_BLOB,
        ppszDataDescr: *mut LPCWSTR,
        pOptionalEntropy: *const DATA_BLOB,
        pvReserved: *const c_void,
        pPromptStruct: *const c_void,
        dwFlags: u32,
        pDataOut: *mut DATA_BLOB,
    ) -> win32::BOOL;
}

#[inline]
fn entropy_blob() -> DATA_BLOB {
    DATA_BLOB {
        cbData: ENTROPY.len() as u32,
        pbData: ENTROPY.as_ptr() as *mut u8,
    }
}

unsafe fn take_blob(blob: DATA_BLOB) -> Vec<u8> {
    let out = if blob.pbData.is_null() || blob.cbData == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec()
    };
    win32::LocalFree(blob.pbData as win32::HANDLE);
    out
}

/// 用当前用户 DPAPI 加密密码，返回可安全写入 config.toml 的 Base64 文本。
pub fn encrypt(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Err("密码不能为空".into());
    }
    if plain.len() > u32::MAX as usize {
        return Err("密码过长".into());
    }
    let bytes = plain.as_bytes();
    let in_blob = DATA_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            ptr::null(),
            &entropy_blob(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 {
        return Err(format!("加密密码失败: {}", win32::last_error()));
    }
    Ok(base64_encode(&unsafe { take_blob(out_blob) }))
}

/// 解密 config.toml 中的密码密文；账户不匹配或数据损坏时返回明确错误。
pub fn decrypt(blob_b64: &str) -> Result<String, String> {
    let data = base64_decode(blob_b64)?;
    if data.is_empty() {
        return Err("密码数据为空".into());
    }
    let in_blob = DATA_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            &entropy_blob(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 {
        return Err(format!(
            "解密桌面密码失败（可能由其他 Windows 账户创建或密文已损坏）: {}",
            win32::last_error()
        ));
    }
    let plain = unsafe { take_blob(out_blob) };
    String::from_utf8(plain).map_err(|_| "解密后的密码不是合法 UTF-8 文本".into())
}

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b == b'=' {
            break;
        }
        if b.is_ascii_whitespace() {
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("密码密文包含非法 Base64 字符".into()),
        };
        vals.push(v);
    }
    if vals.len() % 4 == 1 {
        return Err("密码密文长度无效".into());
    }
    let mut out = Vec::with_capacity(vals.len() / 4 * 3 + 2);
    for chunk in vals.chunks(4) {
        let n = (chunk[0] as u32) << 18
            | (chunk[1] as u32) << 12
            | ((chunk.get(2).copied().unwrap_or(0) as u32) << 6)
            | (chunk.get(3).copied().unwrap_or(0) as u32);
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for data in [
            b"".as_slice(),
            b"a",
            b"ab",
            b"abc",
            b"abcd",
            b"MultiDesk\x00\xFF",
        ] {
            let s = base64_encode(data);
            assert_eq!(base64_decode(&s).unwrap(), data);
        }
    }

    #[test]
    fn dpapi_roundtrip() {
        let cipher = encrypt("correct horse battery staple").unwrap();
        assert!(!cipher.contains("correct horse"));
        assert_eq!(decrypt(&cipher).unwrap(), "correct horse battery staple");
        assert!(encrypt("").is_err());
    }
}
