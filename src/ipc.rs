//! 命名管道 IPC：Agent 上报按键组合，CLI 发送命令，Manager 统一调度。
use std::mem;
use std::ptr;

use crate::win32;

pub const KIND_CMD: u32 = 2;
pub const KIND_RESP: u32 = 3;
pub const KIND_HELLO: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PacketHeader {
    pub kind: u32,
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

impl PacketHeader {
    pub fn new(kind: u32, a: u32, b: u32, c: u32) -> Self {
        Self { kind, a, b, c }
    }
}

pub fn session_id() -> u32 {
    let mut sid = 0u32;
    let ok = unsafe { win32::ProcessIdToSessionId(win32::GetCurrentProcessId(), &mut sid) };
    if ok == 0 {
        0
    } else {
        sid
    }
}

pub fn pipe_name() -> String {
    format!(r"\\.\pipe\MultiDesk_S{}", session_id())
}

pub fn create_server_pipe() -> Result<isize, String> {
    let name = win32::utf16(&pipe_name());
    let h = unsafe {
        win32::CreateNamedPipeW(
            name.as_ptr(),
            win32::PIPE_ACCESS_DUPLEX,
            0, // 字节模式 + 字节读取模式 + 阻塞等待
            win32::PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            ptr::null(),
        )
    };
    if h == win32::invalid_handle() {
        return Err(format!("CreateNamedPipeW 失败: {}", win32::last_error()));
    }
    Ok(h)
}

fn try_open_pipe() -> Result<isize, u32> {
    let name = win32::utf16(&pipe_name());
    let h = unsafe {
        win32::CreateFileW(
            name.as_ptr(),
            win32::GENERIC_READ | win32::GENERIC_WRITE,
            0,
            ptr::null(),
            win32::OPEN_EXISTING,
            win32::FILE_ATTRIBUTE_NORMAL,
            win32::invalid_handle(),
        )
    };
    if h == win32::invalid_handle() {
        Err(win32::last_error())
    } else {
        Ok(h)
    }
}

/// 快速探测 Manager 是否已在运行（不等待）。
pub fn is_running_fast() -> bool {
    match try_open_pipe() {
        Ok(h) => {
            unsafe { win32::CloseHandle(h) };
            true
        }
        Err(_) => false,
    }
}

/// 连接管道；启动阶段或并发连接时容忍短暂的文件不存在/管道忙错误。
pub fn connect_client() -> Result<isize, String> {
    let name = win32::utf16(&pipe_name());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        match try_open_pipe() {
            Ok(h) => return Ok(h),
            Err(err)
                if err == win32::ERROR_FILE_NOT_FOUND
                    || err == win32::ERROR_PIPE_BUSY
                    || err == win32::ERROR_PIPE_NOT_CONNECTED =>
            {
                if std::time::Instant::now() >= deadline {
                    return Err(format!("连接 MultiDesk 管道失败: {err}"));
                }
                unsafe { win32::WaitNamedPipeW(name.as_ptr(), 100) };
            }
            Err(err) => return Err(format!("连接 MultiDesk 管道失败: {err}")),
        }
    }
}

pub fn read_exact(h: isize, buf: &mut [u8]) -> Result<(), String> {
    let mut done = 0;
    while done < buf.len() {
        let mut got = 0u32;
        let ok = unsafe {
            win32::ReadFile(
                h,
                buf.as_mut_ptr().add(done) as *mut std::ffi::c_void,
                (buf.len() - done) as u32,
                &mut got,
                ptr::null(),
            )
        };
        if ok == 0 {
            return Err(format!("ReadFile 失败: {}", win32::last_error()));
        }
        if got == 0 {
            return Err("管道已关闭".into());
        }
        done += got as usize;
    }
    Ok(())
}

pub fn write_all(h: isize, buf: &[u8]) -> Result<(), String> {
    let mut done = 0;
    while done < buf.len() {
        let mut written = 0u32;
        let ok = unsafe {
            win32::WriteFile(
                h,
                buf.as_ptr().add(done) as *const std::ffi::c_void,
                (buf.len() - done) as u32,
                &mut written,
                ptr::null(),
            )
        };
        if ok == 0 {
            return Err(format!("WriteFile 失败: {}", win32::last_error()));
        }
        if written == 0 {
            return Err("管道写入 0 字节".into());
        }
        done += written as usize;
    }
    Ok(())
}

pub fn write_header(h: isize, hdr: &PacketHeader) -> Result<(), String> {
    let bytes = unsafe {
        std::slice::from_raw_parts(
            hdr as *const PacketHeader as *const u8,
            mem::size_of::<PacketHeader>(),
        )
    };
    write_all(h, bytes)
}

pub fn read_header(h: isize) -> Result<PacketHeader, String> {
    let mut hdr = PacketHeader::new(0, 0, 0, 0);
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(
            &mut hdr as *mut PacketHeader as *mut u8,
            mem::size_of::<PacketHeader>(),
        )
    };
    read_exact(h, bytes)?;
    Ok(hdr)
}

pub fn send_text(h: isize, kind: u32, text: &str) -> Result<(), String> {
    let bytes = text.as_bytes();
    write_header(h, &PacketHeader::new(kind, bytes.len() as u32, 0, 0))?;
    write_all(h, bytes)
}

pub fn recv_text(h: isize, expected_kind: u32) -> Result<String, String> {
    let hdr = read_header(h)?;
    if hdr.kind != expected_kind {
        return Err(format!("期望包类型 {expected_kind}，收到 {}", hdr.kind));
    }
    let mut buf = vec![0u8; hdr.a as usize];
    read_exact(h, &mut buf)?;
    String::from_utf8(buf).map_err(|e| format!("UTF-8 解码失败: {e}"))
}

/// 向已运行的 Manager 发送命令并读取响应；对管道瞬时断连做有限重试。
pub fn command(text: &str) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 0..4 {
        let h = match connect_client() {
            Ok(h) => h,
            Err(e) => {
                last_err = e;
                std::thread::sleep(std::time::Duration::from_millis(40));
                continue;
            }
        };
        let result = (|| -> Result<String, String> {
            send_text(h, KIND_CMD, text)?;
            recv_text(h, KIND_RESP)
        })();
        unsafe { win32::CloseHandle(h) };
        match result {
            Ok(resp) => return Ok(resp),
            Err(e) => {
                last_err = e;
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
            }
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_size_is_16() {
        assert_eq!(std::mem::size_of::<PacketHeader>(), 16);
    }

    #[test]
    fn pipe_name_contains_session() {
        assert!(pipe_name().starts_with(r"\\.\pipe\MultiDesk_S"));
    }
}
