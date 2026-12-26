//! 快捷键设置窗口：原生 Win32 控件，支持按键捕获、新建/关闭桌面、冲突校验。
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::{self, Config, Hotkey};
use crate::ipc;
use crate::vdesktop;
use crate::win32;

const IDC_LIST: isize = 101;
const IDC_STATUS: isize = 102;
const IDC_EDIT_HK: isize = 201;
const IDC_ADD_DESK: isize = 202;
const IDC_REMOVE_DESK: isize = 203;
const IDC_TRAY: isize = 204;
const IDC_RELOAD: isize = 205;
const IDC_ENCRYPT_DESK: isize = 207;

const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_GETCURSEL: u32 = 0x0188;
const LBN_SELCHANGE: usize = 1;

static CAPTURE_HWND: AtomicIsize = AtomicIsize::new(0);
static SETTINGS_STATE: Mutex<Option<Arc<Mutex<SettingsState>>>> = Mutex::new(None);

struct SettingsState {
    keys: Vec<String>,
    config: Config,
    capturing: bool,
    capture_hook: isize,
}

fn lock_state() -> Option<Arc<Mutex<SettingsState>>> {
    SETTINGS_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn live_modifiers() -> u32 {
    let mut mods = 0u32;
    unsafe {
        if (win32::GetAsyncKeyState(win32::VK_MENU as i32) as u16 & 0x8000) != 0 {
            mods |= win32::MOD_ALT;
        }
        if (win32::GetAsyncKeyState(win32::VK_CONTROL as i32) as u16 & 0x8000) != 0 {
            mods |= win32::MOD_CONTROL;
        }
        if (win32::GetAsyncKeyState(win32::VK_SHIFT as i32) as u16 & 0x8000) != 0 {
            mods |= win32::MOD_SHIFT;
        }
        if (win32::GetAsyncKeyState(win32::VK_LWIN as i32) as u16 & 0x8000) != 0
            || (win32::GetAsyncKeyState(win32::VK_RWIN as i32) as u16 & 0x8000) != 0
        {
            mods |= win32::MOD_WIN;
        }
    }
    mods
}

unsafe extern "system" fn capture_hook(
    n_code: i32,
    wparam: win32::WPARAM,
    lparam: win32::LPARAM,
) -> win32::LRESULT {
    if n_code == win32::HC_ACTION {
        let info = &*(lparam as *const win32::KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        let down = msg == win32::WM_KEYDOWN || msg == win32::WM_SYSKEYDOWN;
        if down && (info.flags & win32::KF_REPEAT) == 0 {
            let mods = live_modifiers();
            if info.vkCode == win32::VK_ESCAPE && mods == 0 {
                let hwnd = CAPTURE_HWND.load(Ordering::Relaxed);
                win32::PostMessageW(hwnd, win32::WM_APP_CAPTURE, usize::MAX, 0);
                return 1;
            }
            if !config::is_modifier_vk(info.vkCode) {
                let hwnd = CAPTURE_HWND.load(Ordering::Relaxed);
                win32::PostMessageW(
                    hwnd,
                    win32::WM_APP_CAPTURE,
                    mods as usize,
                    info.vkCode as isize,
                );
                return 1;
            }
        }
    }
    win32::CallNextHookEx(0, n_code, wparam, lparam)
}

fn set_status(hwnd: win32::HWND, text: &str) {
    let status = unsafe { win32::GetDlgItem(hwnd, IDC_STATUS as i32) };
    if status != 0 {
        let w = win32::utf16(text);
        unsafe { win32::SetWindowTextW(status, w.as_ptr()) };
    }
}

fn refresh_list(hwnd: win32::HWND) {
    let cfg = match config::load_config() {
        Ok(c) => c,
        Err(e) => {
            set_status(hwnd, &format!("读取配置失败: {e}"));
            return;
        }
    };
    let list = unsafe { win32::GetDlgItem(hwnd, IDC_LIST as i32) };
    unsafe {
        win32::SendMessageW(list, LB_RESETCONTENT, 0, 0);
        let tray = win32::GetDlgItem(hwnd, IDC_TRAY as i32);
        win32::SendMessageW(
            tray,
            win32::BM_SETCHECK,
            if cfg.show_tray_icon {
                win32::BST_CHECKED
            } else {
                win32::BST_UNCHECKED
            },
            0,
        );
    }

    let mut slots: Vec<usize> = cfg
        .hotkeys
        .keys()
        .filter_map(|k| k.strip_prefix("desktop.")?.parse::<usize>().ok())
        .collect();
    slots.sort_unstable();
    let guids = vdesktop::snapshot().ok().map(|(g, _)| g);
    let mut keys = Vec::new();
    for slot in slots {
        let key = config::desktop_key(slot);
        if let Some(hk) = cfg.hotkeys.get(&key) {
            let encrypted = guids
                .as_ref()
                .and_then(|g| g.get(slot - 1))
                .is_some_and(|id| cfg.desktop_passwords.contains_key(&vdesktop::guid_key(id)));
            let suffix = if encrypted { "  已加密" } else { "" };
            let text = format!("桌面 {slot:<2}  →  {}{suffix}", config::format_hotkey(hk));
            add_list_item(list, &text);
            keys.push(key);
        }
    }
    for action in [
        config::KEY_NEW_DESKTOP,
        config::KEY_CLOSE_DESKTOP,
        config::KEY_NEXT_DESKTOP,
        config::KEY_PREV_DESKTOP,
        config::KEY_SETTINGS,
    ] {
        if let Some(hk) = cfg.hotkeys.get(action) {
            let text = format!(
                "{:<12}  →  {}",
                config::label_for(action),
                config::format_hotkey(hk)
            );
            add_list_item(list, &text);
            keys.push(action.to_string());
        }
    }
    if let Some(shared) = lock_state() {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.keys = keys;
        st.config = cfg;
    }
    // 列表重建后选中可能失效（LB_RESETCONTENT 清空选中），同步按钮状态。
    update_encrypt_button(hwnd);
}

fn add_list_item(list: win32::HWND, text: &str) {
    let w = win32::utf16(text);
    unsafe { win32::SendMessageW(list, LB_ADDSTRING, 0, w.as_ptr() as isize) };
}

fn begin_capture(hwnd: win32::HWND) {
    let Some(shared) = lock_state() else { return };
    let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
    if st.capturing {
        return;
    }
    let sel = unsafe {
        let list = win32::GetDlgItem(hwnd, IDC_LIST as i32);
        win32::SendMessageW(list, LB_GETCURSEL, 0, 0) as isize
    };
    if sel < 0 || sel as usize >= st.keys.len() {
        set_status(hwnd, "请先在列表中选择要修改的项目");
        return;
    }
    CAPTURE_HWND.store(hwnd, Ordering::Relaxed);
    let hook = unsafe {
        win32::SetWindowsHookExW(
            win32::WH_KEYBOARD_LL,
            capture_hook,
            win32::GetModuleHandleW(ptr::null()),
            0,
        )
    };
    if hook == 0 {
        set_status(
            hwnd,
            &format!("安装按键捕获钩子失败: {}", win32::last_error()),
        );
        return;
    }
    st.capture_hook = hook;
    st.capturing = true;
    set_status(hwnd, "请按下新的组合键…（按 Esc 取消）");
}

fn end_capture(st: &mut SettingsState) {
    if st.capture_hook != 0 {
        unsafe { win32::UnhookWindowsHookEx(st.capture_hook) };
        st.capture_hook = 0;
    }
    st.capturing = false;
    CAPTURE_HWND.store(0, Ordering::Relaxed);
}

fn apply_captured(hwnd: win32::HWND, mods: usize, vk: usize) {
    let Some(shared) = lock_state() else { return };
    let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
    if !st.capturing {
        return;
    }
    let sel = unsafe {
        let list = win32::GetDlgItem(hwnd, IDC_LIST as i32);
        win32::SendMessageW(list, LB_GETCURSEL, 0, 0) as isize
    };
    let key = if mods == usize::MAX {
        end_capture(&mut st);
        set_status(hwnd, "已取消");
        return;
    } else if sel >= 0 && (sel as usize) < st.keys.len() {
        st.keys[sel as usize].clone()
    } else {
        end_capture(&mut st);
        return;
    };
    let hk = Hotkey::new(mods as u32, vk as u32);
    let formatted = config::format_hotkey(&hk);
    end_capture(&mut st);
    drop(st);

    let cmd = format!("ui_set_hotkey {key} {formatted}");
    let resp = ipc::command(&cmd).unwrap_or_else(|e| format!("保存失败: {e}"));
    set_status(hwnd, &resp);
    refresh_list(hwnd);
}

fn selected_desktop_slot(hwnd: win32::HWND) -> Option<usize> {
    let shared = lock_state()?;
    let st = shared.lock().unwrap_or_else(|e| e.into_inner());
    let sel = unsafe {
        let list = win32::GetDlgItem(hwnd, IDC_LIST as i32);
        win32::SendMessageW(list, LB_GETCURSEL, 0, 0) as isize
    };
    if sel < 0 || sel as usize >= st.keys.len() {
        return None;
    }
    st.keys[sel as usize]
        .strip_prefix("desktop.")
        .and_then(|s| s.parse::<usize>().ok())
}

/// 判断指定桌面当前是否已加密（按 GUID 查配置）。
fn slot_is_encrypted(slot: usize) -> bool {
    let Ok(cfg) = config::load_config() else {
        return false;
    };
    vdesktop::snapshot()
        .ok()
        .and_then(|(guids, _)| guids.get(slot.wrapping_sub(1)).cloned())
        .is_some_and(|id| cfg.desktop_passwords.contains_key(&vdesktop::guid_key(&id)))
}

/// 根据列表选中项动态更新加密按钮：未选中 → 禁用；已加密 → 「取消加密」；
/// 未加密 → 「加密桌面」。在 refresh_list 与 LBN_SELCHANGE 时调用。
fn update_encrypt_button(hwnd: win32::HWND) {
    let btn = unsafe { win32::GetDlgItem(hwnd, IDC_ENCRYPT_DESK as i32) };
    if btn == 0 {
        return;
    }
    let Some(slot) = selected_desktop_slot(hwnd) else {
        unsafe {
            win32::SetWindowTextW(btn, win32::utf16("加密桌面").as_ptr());
            win32::EnableWindow(btn, win32::FALSE);
        }
        return;
    };
    let text = if slot_is_encrypted(slot) {
        "取消加密"
    } else {
        "加密桌面"
    };
    unsafe {
        win32::SetWindowTextW(btn, win32::utf16(text).as_ptr());
        win32::EnableWindow(btn, win32::TRUE);
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: win32::HWND,
    msg: win32::UINT,
    wparam: win32::WPARAM,
    lparam: win32::LPARAM,
) -> win32::LRESULT {
    if msg == win32::WM_APP_CAPTURE {
        apply_captured(hwnd, wparam, lparam as usize);
        return 0;
    }
    // 说明文字与状态文字不使用 COLOR_BTNFACE 灰底，保持与窗口一致的白色背景。
    if msg == win32::WM_CTLCOLORSTATIC {
        win32::SetBkMode(wparam as win32::HDC, win32::TRANSPARENT);
        return win32::GetStockObject(win32::WHITE_BRUSH);
    }
    if msg == win32::WM_CTLCOLORBTN && win32::GetDlgCtrlID(lparam as win32::HWND) == IDC_TRAY as i32
    {
        return win32::GetStockObject(win32::WHITE_BRUSH);
    }
    if msg == win32::WM_COMMAND {
        let id = (wparam & 0xFFFF) as isize;
        let notify = wparam >> 16;
        match id {
            IDC_EDIT_HK if notify == 0 => begin_capture(hwnd),
            IDC_ADD_DESK => {
                let resp =
                    ipc::command("ui_add_desktop").unwrap_or_else(|e| format!("新建桌面失败: {e}"));
                set_status(hwnd, &resp);
                refresh_list(hwnd);
            }
            IDC_REMOVE_DESK => {
                if let Some(slot) = selected_desktop_slot(hwnd) {
                    let resp = ipc::command(&format!("ui_remove_desktop {slot}"))
                        .unwrap_or_else(|e| format!("关闭桌面失败: {e}"));
                    set_status(hwnd, &resp);
                    refresh_list(hwnd);
                } else {
                    set_status(hwnd, "请选择一个桌面项");
                }
            }
            IDC_TRAY if notify == 0 => {
                let tray = win32::GetDlgItem(hwnd, IDC_TRAY as i32);
                let checked = win32::SendMessageW(tray, win32::BM_GETCHECK, 0, 0) as usize;
                let val = if checked == win32::BST_CHECKED {
                    "true"
                } else {
                    "false"
                };
                let resp = ipc::command(&format!("ui_set_option show_tray_icon {val}"))
                    .unwrap_or_else(|e| format!("保存失败: {e}"));
                set_status(hwnd, &resp);
            }
            IDC_ENCRYPT_DESK => {
                // 单一动态按钮：按选中桌面的加密状态执行加密或取消加密。
                match selected_desktop_slot(hwnd) {
                    Some(slot) => {
                        let (label, cmd) = if slot_is_encrypted(slot) {
                            ("取消加密", format!("ui_decrypt_desktop {slot}"))
                        } else {
                            ("加密桌面", format!("ui_encrypt_desktop {slot}"))
                        };
                        let resp =
                            ipc::command(&cmd).unwrap_or_else(|e| format!("{label}失败: {e}"));
                        set_status(hwnd, &resp);
                        refresh_list(hwnd);
                    }
                    None => set_status(hwnd, "请选择一个桌面项"),
                }
            }
            IDC_RELOAD => {
                let resp = ipc::command("reload").unwrap_or_else(|e| format!("重载失败: {e}"));
                set_status(hwnd, &resp);
                refresh_list(hwnd);
            }
            IDC_LIST if notify == LBN_SELCHANGE => {
                update_encrypt_button(hwnd);
                set_status(hwnd, "点击「修改快捷键」后按下新的组合键");
            }
            _ => {}
        }
        return 0;
    }
    if msg == win32::WM_CLOSE {
        win32::DestroyWindow(hwnd);
        return 0;
    }
    if msg == win32::WM_DESTROY {
        if let Some(shared) = lock_state() {
            end_capture(&mut shared.lock().unwrap_or_else(|e| e.into_inner()));
        }
        win32::PostQuitMessage(0);
        return 0;
    }
    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[allow(clippy::too_many_arguments)]
fn add_control(
    class: &str,
    text: &str,
    style: u32,
    id: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: win32::HWND,
    hinstance: win32::HINSTANCE,
    font: win32::HFONT,
) -> win32::HWND {
    let cls = win32::utf16(class);
    let txt = win32::utf16(text);
    unsafe {
        let ctrl = win32::CreateWindowExW(
            0,
            cls.as_ptr(),
            txt.as_ptr(),
            win32::WS_CHILD | win32::WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as win32::HMENU,
            hinstance,
            ptr::null(),
        );
        win32::SendMessageW(ctrl, win32::WM_SETFONT, font as usize, 1);
        ctrl
    }
}

pub fn run() -> Result<(), String> {
    let shared = Arc::new(Mutex::new(SettingsState {
        keys: Vec::new(),
        config: Config::default(),
        capturing: false,
        capture_hook: 0,
    }));
    *SETTINGS_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(shared);

    let class_name = win32::utf16("MultiDeskSettingsClass");
    let title = win32::utf16("MultiDesk 快捷键设置");
    let hinstance = unsafe { win32::GetModuleHandleW(ptr::null()) };
    unsafe {
        let wc = win32::WNDCLASSW {
            style: 0,
            lpfnWndProc: settings_wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: win32::load_app_icon(win32::IDI_MULTIDESK),
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        win32::RegisterClassW(&wc);
    }
    let hwnd = unsafe {
        win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            // 固定尺寸窗口：带 WS_THICKFRAME 可拖拽调节，但控件不随缩放重排，
            // 会出现黑色区域；去掉粗边框与最大化按钮。
            win32::WS_OVERLAPPED | win32::WS_CAPTION | win32::WS_SYSMENU | win32::WS_MINIMIZEBOX,
            win32::CW_USEDEFAULT,
            win32::CW_USEDEFAULT,
            470,
            470,
            0,
            0,
            hinstance,
            ptr::null(),
        )
    };
    if hwnd == 0 {
        return Err(format!("创建设置窗口失败: {}", win32::last_error()));
    }
    let font = unsafe { win32::create_ui_font() };
    unsafe {
        let icon = win32::load_app_icon(win32::IDI_MULTIDESK);
        win32::SendMessageW(hwnd, win32::WM_SETICON, win32::ICON_SMALL, icon);
        win32::SendMessageW(hwnd, win32::WM_SETICON, win32::ICON_BIG, icon);
        win32::SendMessageW(hwnd, win32::WM_SETFONT, font as usize, 1);
    }

    add_control(
        "Static",
        "基于 Windows 原生虚拟桌面，任务栏与右下角托盘程序在所有桌面共享。选择项目后点击「修改快捷键」即可改绑 Alt+1 / Alt+2 等。",
        win32::SS_LEFT,
        100,
        16,
        14,
        422,
        36,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "ListBox",
        "",
        win32::LBS_NOTIFY | win32::WS_VSCROLL | win32::WS_BORDER,
        IDC_LIST,
        16,
        56,
        422,
        220,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Static",
        "",
        win32::SS_LEFT,
        IDC_STATUS,
        16,
        284,
        422,
        24,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Button",
        "显示托盘图标（右键切换桌面）",
        win32::BS_AUTOCHECKBOX,
        IDC_TRAY,
        16,
        316,
        260,
        24,
        hwnd,
        hinstance,
        font,
    );
    // 5 个功能按钮排成一行（客户区宽 454，左右边距 16、按钮间距 8，右缘对齐 438）
    add_control(
        "Button",
        "修改快捷键",
        win32::BS_PUSHBUTTON,
        IDC_EDIT_HK,
        16,
        352,
        84,
        28,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Button",
        "新建桌面",
        win32::BS_PUSHBUTTON,
        IDC_ADD_DESK,
        108,
        352,
        72,
        28,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Button",
        "删除选中桌面",
        win32::BS_PUSHBUTTON,
        IDC_REMOVE_DESK,
        188,
        352,
        92,
        28,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Button",
        "重载",
        win32::BS_PUSHBUTTON,
        IDC_RELOAD,
        288,
        352,
        54,
        28,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Button",
        "加密桌面",
        win32::BS_PUSHBUTTON,
        IDC_ENCRYPT_DESK,
        350,
        352,
        88,
        28,
        hwnd,
        hinstance,
        font,
    );
    add_control(
        "Static",
        "作者：ﺴﻬ漫度ﺴ時光ﺴ  联系Q群：1147689415",
        win32::SS_LEFT,
        140,
        16,
        396,
        422,
        22,
        hwnd,
        hinstance,
        font,
    );

    refresh_list(hwnd);
    unsafe {
        win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
    }

    let mut msg: win32::MSG = unsafe { std::mem::zeroed() };
    loop {
        let ret = unsafe { win32::GetMessageW(&mut msg, 0, 0, 0) };
        if ret <= 0 {
            break;
        }
        unsafe {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
    }
    unsafe { win32::DeleteObject(font as win32::HANDLE) };
    Ok(())
}
