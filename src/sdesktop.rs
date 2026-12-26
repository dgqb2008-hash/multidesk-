//! Windows 7/8/8.1 软件模拟虚拟桌面后端。
//!
//! 这些系统没有原生虚拟桌面（Task View 是 Win10 引入的），本模块用
//! 「窗口分组 + 隐藏/显示」实现等价功能：
//! - 每个桌面有稳定 GUID 身份，密码加密绑定与原生模式一致；
//! - 切换 = 隐藏其他桌面的可见窗口 + 显示目标桌面的窗口；
//! - 新出现的窗口在切换时归入「切走前所在」的桌面；
//! - 桌面列表与当前桌面持久化到 `software-desktops.txt`（与 exe 同目录），
//!   重启后桌面数量与当前桌面保持不变（窗口归属无法跨会话保留，
//!   重启后全部可见窗口视为在当前桌面）。
//!
//! 已知局限（系统机制决定，无法消除）：
//! - 任务栏按钮跟随窗口可见性变化（隐藏的桌面不出现在任务栏）；
//! - 管理器无管理员权限时无法隐藏/显示提权进程的窗口；
//! - 全屏独占模式（DirectX 独占）程序切换时可能闪屏。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;

use crate::win32::{self, GUID, HWND};

/// 状态文件名（与 config.toml 同目录）。
const STATE_FILE: &str = "software-desktops.txt";

/// 窗口 → 桌面 的内存映射（hwnd 句柄仅本会话内有效）。
fn window_map() -> &'static Mutex<HashMap<isize, GUID>> {
    static MAP: OnceLock<Mutex<HashMap<isize, GUID>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn state_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default()
        .join(STATE_FILE)
}

/// 持久化状态：桌面列表（创建顺序）+ 当前桌面。
#[derive(Clone)]
struct State {
    desktops: Vec<GUID>,
    current: GUID,
}

fn parse_guid(s: &str) -> Option<GUID> {
    // 形如 XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX（guid_key 格式）
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let hex = |t: &str| u32::from_str_radix(t, 16).ok();
    let hex16 = |t: &str| u16::from_str_radix(t, 16).ok();
    let hex8 = |t: &str| u8::from_str_radix(t, 16).ok();
    let d1 = hex(parts[0])?;
    let d2 = hex16(parts[1])?;
    let d3 = hex16(parts[2])?;
    if parts[3].len() != 4 || parts[4].len() != 12 {
        return None;
    }
    let mut d4 = [0u8; 8];
    d4[0] = hex8(&parts[3][0..2])?;
    d4[1] = hex8(&parts[3][2..4])?;
    for (i, byte) in parts[4].as_bytes().chunks(2).enumerate() {
        d4[2 + i] = hex8(std::str::from_utf8(byte).ok()?)?;
    }
    Some(GUID {
        Data1: d1,
        Data2: d2,
        Data3: d3,
        Data4: d4,
    })
}

fn guid_string(id: &GUID) -> String {
    crate::vdesktop::guid_key(id)
}

fn load_state() -> Option<State> {
    let text = fs::read_to_string(state_path()).ok()?;
    let mut desktops = Vec::new();
    let mut current = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(id) = line.strip_prefix("desktop ") {
            if let Some(g) = parse_guid(id.trim()) {
                desktops.push(g);
            }
        } else if let Some(id) = line.strip_prefix("current ") {
            current = parse_guid(id.trim());
        }
    }
    if desktops.is_empty() {
        return None;
    }
    let mut current = current.unwrap_or(desktops[0]);
    if !desktops.contains(&current) {
        current = desktops[0];
    }
    Some(State { desktops, current })
}

fn save_state(st: &State) -> Result<(), String> {
    let mut text = String::from("current ");
    text.push_str(&guid_string(&st.current));
    text.push('\n');
    for d in &st.desktops {
        text.push_str("desktop ");
        text.push_str(&guid_string(d));
        text.push('\n');
    }
    fs::write(state_path(), text).map_err(|e| format!("保存软件桌面状态失败: {e}"))
}

fn new_guid() -> Result<GUID, String> {
    let mut g: GUID = unsafe { std::mem::zeroed() };
    let hr = unsafe { win32::CoCreateGuid(&mut g) };
    if hr != 0 {
        return Err(format!("CoCreateGuid 失败: 0x{hr:08X}"));
    }
    Ok(g)
}

/// 初始化：状态文件缺失时创建默认单桌面。仅管理器启动时调用。
pub fn ensure_init() -> Result<(), String> {
    if let Some(st) = load_state() {
        let _ = st;
        return Ok(());
    }
    let g = new_guid()?;
    save_state(&State {
        desktops: vec![g],
        current: g,
    })
}

/// 需要被桌面管理的窗口过滤条件：可见、非工具窗、非系统 Shell 窗口、
/// 有标题、非本程序窗口。
unsafe fn is_managed_window(hwnd: HWND) -> bool {
    if win32::IsWindowVisible(hwnd) == 0 {
        return false;
    }
    let ex = win32::GetWindowLongW(hwnd, win32::GWL_EXSTYLE) as u32;
    if ex & win32::WS_EX_TOOLWINDOW != 0 {
        return false;
    }
    // 有属主的窗口跟随属主，不单独管理
    if win32::GetWindow(hwnd, win32::GW_OWNER) != 0 {
        return false;
    }
    let mut cls = [0u16; 64];
    let n = win32::GetClassNameW(hwnd, cls.as_mut_ptr(), 64);
    if n > 0 {
        let name = String::from_utf16_lossy(&cls[..n as usize]);
        let shell = [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "SysListView32",
            "Shell_LivePreview",
        ];
        if shell.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            return false;
        }
        if name.starts_with("MultiDesk") {
            return false;
        }
    }
    !win32::window_text(hwnd).trim().is_empty()
}

/// 枚举当前所有需要管理的窗口。
fn enumerate_managed() -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        unsafe extern "system" fn cb(hwnd: HWND, lparam: isize) -> win32::BOOL {
            let list = lparam as *mut Vec<HWND>;
            (*list).push(hwnd);
            1
        }
        win32::EnumWindows(Some(cb), &mut out as *mut Vec<HWND> as isize);
    }
    unsafe { out.into_iter().filter(|&h| is_managed_window(h)).collect() }
}

/// 快照：桌面 GUID 列表与当前桌面（只读，供任意进程调用）。
pub fn snapshot() -> Result<(Vec<GUID>, GUID), String> {
    match load_state() {
        Some(st) => Ok((st.desktops, st.current)),
        None => Err("软件桌面状态尚未初始化（MultiDesk 管理器可能未启动）".into()),
    }
}

pub fn create_desktop() -> Result<GUID, String> {
    let mut st = load_state().ok_or("软件桌面状态尚未初始化")?;
    let g = new_guid()?;
    st.desktops.push(g);
    save_state(&st)?;
    Ok(g)
}

pub fn remove_desktop(index: usize) -> Result<(), String> {
    let mut st = load_state().ok_or("软件桌面状态尚未初始化")?;
    if st.desktops.len() <= 1 {
        return Err("至少需要保留一个虚拟桌面".into());
    }
    if index >= st.desktops.len() {
        return Err(format!("桌面编号 {} 超出范围", index + 1));
    }
    let removed = st.desktops[index];
    let fallback = if index == 0 {
        st.desktops[1]
    } else {
        st.desktops[index - 1]
    };
    // 被删桌面的窗口并入回退桌面；已销毁窗口的映射直接清理
    {
        let mut map = window_map().lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|hwnd, _| unsafe { win32::IsWindow(*hwnd as HWND) } != 0);
        for owner in map.values_mut() {
            if *owner == removed {
                *owner = fallback;
            }
        }
    }
    st.desktops.remove(index);
    if st.current == removed {
        st.current = fallback;
        // 若被删的是当前桌面，显示回退桌面的窗口
        show_desktop_windows(fallback);
    }
    save_state(&st)?;
    Ok(())
}

/// 显示指定桌面的窗口（当前不可见的恢复显示），并把最上层窗口带到前台。
fn show_desktop_windows(target: GUID) {
    let map = window_map().lock().unwrap_or_else(|e| e.into_inner());
    let mut first: Option<HWND> = None;
    for hwnd in enumerate_managed() {
        let owner = map.get(&hwnd);
        if owner == Some(&target) {
            unsafe {
                if win32::IsWindowVisible(hwnd) == 0 {
                    win32::ShowWindow(hwnd, win32::SW_SHOW);
                }
                if first.is_none() {
                    first = Some(hwnd);
                }
            }
        }
    }
    drop(map);
    if let Some(hwnd) = first {
        unsafe {
            win32::SetForegroundWindow(hwnd);
        }
    }
}

pub fn switch_to(index: usize) -> Result<(), String> {
    let mut st = load_state().ok_or("软件桌面状态尚未初始化")?;
    if index >= st.desktops.len() {
        return Err(format!("桌面编号 {} 超出范围", index + 1));
    }
    let target = st.desktops[index];
    if target == st.current {
        return Ok(());
    }
    let outgoing = st.current;
    let map_clone = {
        let mut map = window_map().lock().unwrap_or_else(|e| e.into_inner());
        // 清理已销毁窗口的映射
        map.retain(|hwnd, _| unsafe { win32::IsWindow(*hwnd as HWND) } != 0);
        // 新出现的可见窗口归入「切走前所在」的桌面
        for hwnd in enumerate_managed() {
            map.entry(hwnd).or_insert(outgoing);
        }
        map.clone()
    };
    // 隐藏非目标桌面的可见窗口，显示目标桌面的窗口
    for hwnd in enumerate_managed() {
        let owner = map_clone.get(&hwnd);
        let on_target = owner == Some(&target);
        let visible = unsafe { win32::IsWindowVisible(hwnd) } != 0;
        if !on_target && visible {
            unsafe {
                win32::ShowWindow(hwnd, win32::SW_HIDE);
            }
        }
    }
    st.current = target;
    save_state(&st)?;
    show_desktop_windows(target);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_roundtrip() {
        let g = guid_string(&GUID {
            Data1: 0x20FA_5510,
            Data2: 0xE160,
            Data3: 0x4838,
            Data4: [0x8A, 0xD7, 0x8F, 0x7B, 0x06, 0x97, 0xC2, 0xD4],
        });
        assert_eq!(g, "20FA5510-E160-4838-8AD7-8F7B0697C2D4");
        let parsed = parse_guid(&g).unwrap();
        assert_eq!(parsed.Data1, 0x20FA_5510);
        assert_eq!(
            parsed.Data4,
            [0x8A, 0xD7, 0x8F, 0x7B, 0x06, 0x97, 0xC2, 0xD4]
        );
    }

    #[test]
    fn parse_guid_rejects_garbage() {
        assert!(parse_guid("").is_none());
        assert!(parse_guid("not-a-guid").is_none());
        assert!(parse_guid("20FA5510-E160-4838-8AD7-8F7B0697C2D").is_none());
    }

    #[test]
    fn new_guid_is_unique() {
        let a = new_guid().unwrap();
        let b = new_guid().unwrap();
        assert_ne!(a.Data1, 0);
        assert_ne!(guid_string(&a), guid_string(&b));
    }
}
