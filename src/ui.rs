//! 桌面密码与新建桌面选项的模态 Win32 对话框（零外部依赖）。
//!
//! 与设置窗口保持一致的常规字体与纯白背景，不显示系统默认灰底。
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, Once};

use crate::password;
use crate::win32;

const IDC_MSG: isize = 10;
const IDC_PWD: isize = 11;
const IDC_PWD2: isize = 12;
const IDC_ENCRYPT: isize = 13;
const IDC_ERR: isize = 14;
const IDC_OK: isize = 20;
const IDC_CANCEL: isize = 21;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Verify,
    SetNew,
    NewDesktop,
}

struct DialogState {
    mode: Mode,
    message: String,
    result: Option<Option<String>>,
    error: String,
}

static STATE: Mutex<Option<DialogState>> = Mutex::new(None);
static DIALOG_HWND: AtomicIsize = AtomicIsize::new(0);
/// 弹窗串行化锁：同一时刻只允许一个对话框，跨线程互斥。
static DIALOG_LOCK: Mutex<()> = Mutex::new(());
static REGISTER_CLASS: Once = Once::new();

fn with_state<R>(f: impl FnOnce(&mut DialogState) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.as_mut().expect("dialog state"))
}

fn set_error(text: &str) {
    let err = control(IDC_ERR);
    if err != 0 {
        let msg = win32::utf16(text);
        unsafe { win32::SetWindowTextW(err, msg.as_ptr()) };
    }
}

fn control(id: isize) -> win32::HWND {
    unsafe { win32::GetDlgItem(DIALOG_HWND.load(Ordering::Relaxed), id as i32) }
}

fn on_ok() {
    let close = with_state(|st| {
        let pwd = unsafe { win32::window_text(control(IDC_PWD)) };
        let pwd2 = if st.mode == Mode::Verify {
            String::new()
        } else {
            unsafe { win32::window_text(control(IDC_PWD2)) }
        };
        let encrypt_checked = if st.mode == Mode::NewDesktop {
            unsafe {
                win32::SendMessageW(control(IDC_ENCRYPT), win32::BM_GETCHECK, 0, 0) as usize
                    == win32::BST_CHECKED
            }
        } else {
            true
        };
        match st.mode {
            Mode::Verify => {
                if pwd.is_empty() {
                    st.error = "请输入密码".into();
                    false
                } else {
                    st.result = Some(Some(pwd.clone()));
                    true
                }
            }
            Mode::SetNew => {
                if pwd.is_empty() {
                    st.error = "请输入密码".into();
                    false
                } else if pwd != pwd2 {
                    st.error = "两次输入的密码不一致".into();
                    false
                } else {
                    st.result = Some(Some(pwd.clone()));
                    true
                }
            }
            Mode::NewDesktop => {
                if !encrypt_checked {
                    // 空密码 = 「创建不加密桌面」的标记；与取消（Some(None)）
                    // 严格区分——此前两者都返回 Some(None)，导致点「取消」
                    // 也会新建桌面。
                    st.result = Some(Some(String::new()));
                    true
                } else if pwd.is_empty() {
                    st.error = "请输入密码".into();
                    false
                } else if pwd != pwd2 {
                    st.error = "两次输入的密码不一致".into();
                    false
                } else {
                    st.result = Some(Some(pwd.clone()));
                    true
                }
            }
        }
    });
    if close {
        unsafe { win32::DestroyWindow(DIALOG_HWND.load(Ordering::Relaxed)) };
    } else {
        set_error(&with_state(|st| st.error.clone()));
    }
}

fn on_cancel() {
    with_state(|st| {
        if st.result.is_none() {
            st.result = Some(None);
        }
    });
    unsafe {
        win32::DestroyWindow(DIALOG_HWND.load(Ordering::Relaxed));
    }
}

unsafe extern "system" fn dialog_wnd_proc(
    hwnd: win32::HWND,
    msg: win32::UINT,
    wparam: win32::WPARAM,
    lparam: win32::LPARAM,
) -> win32::LRESULT {
    if msg == win32::WM_COMMAND {
        let id = (wparam & 0xFFFF) as isize;
        let notify = wparam >> 16;
        match id {
            x if x == IDC_OK || x == win32::IDOK as isize => on_ok(),
            x if x == IDC_CANCEL || x == win32::IDCANCEL as isize => on_cancel(),
            IDC_ENCRYPT if notify == 0 => {
                let checked = win32::SendMessageW(
                    win32::GetDlgItem(hwnd, IDC_ENCRYPT as i32),
                    win32::BM_GETCHECK,
                    0,
                    0,
                ) as usize
                    == win32::BST_CHECKED;
                win32::EnableWindow(win32::GetDlgItem(hwnd, IDC_PWD as i32), checked as i32);
                win32::EnableWindow(win32::GetDlgItem(hwnd, IDC_PWD2 as i32), checked as i32);
                if checked {
                    win32::SetFocus(win32::GetDlgItem(hwnd, IDC_PWD as i32));
                }
            }
            _ => {}
        }
        return 0;
    }
    if msg == win32::WM_KEYDOWN {
        if wparam == win32::VK_RETURN as usize {
            on_ok();
            return 0;
        }
        if wparam == win32::VK_ESCAPE as usize {
            on_cancel();
            return 0;
        }
    }
    if msg == win32::WM_CTLCOLORSTATIC {
        win32::SetBkMode(wparam as win32::HDC, win32::TRANSPARENT);
        return win32::GetStockObject(win32::WHITE_BRUSH);
    }
    if msg == win32::WM_CTLCOLORBTN
        && win32::GetDlgCtrlID(lparam as win32::HWND) == IDC_ENCRYPT as i32
    {
        return win32::GetStockObject(win32::WHITE_BRUSH);
    }
    if msg == win32::WM_CLOSE {
        on_cancel();
        return 0;
    }
    if msg == win32::WM_DESTROY {
        win32::PostQuitMessage(0);
        return 0;
    }
    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[allow(clippy::too_many_arguments)]
fn add(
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
        let hwnd = win32::CreateWindowExW(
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
        win32::SendMessageW(hwnd, win32::WM_SETFONT, font as usize, 1);
        hwnd
    }
}

fn show(mode: Mode, title: &str, message: &str) -> Option<Option<String>> {
    // 对话框串行化：一个时刻只允许一个弹窗；已被占用时按取消处理，
    // 防止并发命令在不同线程上抢用共享对话框状态。
    let Ok(_guard) = DIALOG_LOCK.try_lock() else {
        eprintln!("已有对话框打开，忽略新的弹窗请求");
        return None;
    };
    show_locked(mode, title, message)
}

fn show_locked(mode: Mode, title: &str, message: &str) -> Option<Option<String>> {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(DialogState {
        mode,
        message: message.into(),
        result: None,
        error: String::new(),
    });

    // 目标「客户区」尺寸：子控件坐标均按客户区计算（左右边距 20px，
    // 输入框右侧留 20px、按钮距底部 24px），再用 AdjustWindowRect 反推
    // 整个窗口尺寸——避免窗口/客户区混用导致控件贴边或被裁剪。
    let (cw, ch): (i32, i32) = match mode {
        Mode::Verify => (324, 190),
        Mode::SetNew => (324, 214),
        Mode::NewDesktop => (344, 242),
    };
    let dw_style = win32::WS_OVERLAPPED | win32::WS_CAPTION | win32::WS_SYSMENU;
    let mut wr = win32::RECT {
        left: 0,
        top: 0,
        right: cw,
        bottom: ch,
    };
    unsafe { win32::AdjustWindowRect(&mut wr, dw_style, 0) };
    let w = wr.right - wr.left;
    let h = wr.bottom - wr.top;
    let class_name = win32::utf16("MultiDeskPasswordDialogClass");
    let title = win32::utf16(title);
    let hinstance = unsafe { win32::GetModuleHandleW(ptr::null()) };
    unsafe {
        REGISTER_CLASS.call_once(|| {
            let wc = win32::WNDCLASSW {
                style: 0,
                lpfnWndProc: dialog_wnd_proc,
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
        });
        let x = (win32::GetSystemMetrics(win32::SM_CXSCREEN) - w) / 2;
        let y = (win32::GetSystemMetrics(win32::SM_CYSCREEN) - h) / 2;
        let hwnd = win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            dw_style,
            x,
            y,
            w,
            h,
            0,
            0,
            hinstance,
            ptr::null(),
        );
        if hwnd == 0 {
            return None;
        }
        DIALOG_HWND.store(hwnd, Ordering::Relaxed);
        let font = win32::create_ui_font();
        let icon = win32::load_app_icon(win32::IDI_MULTIDESK);
        win32::SendMessageW(hwnd, win32::WM_SETICON, win32::ICON_SMALL, icon);
        win32::SendMessageW(hwnd, win32::WM_SETICON, win32::ICON_BIG, icon);

        add(
            "Static",
            &with_state(|st| st.message.clone()),
            win32::SS_LEFT,
            IDC_MSG,
            20,
            14,
            cw - 40,
            40,
            hwnd,
            hinstance,
            font,
        );

        let mut y = 60;
        if mode == Mode::NewDesktop {
            add(
                "Button",
                "加密新桌面",
                win32::BS_AUTOCHECKBOX | win32::WS_TABSTOP,
                IDC_ENCRYPT,
                20,
                y,
                180,
                24,
                hwnd,
                hinstance,
                font,
            );
            y += 32;
        }
        let edit_style =
            win32::WS_BORDER | win32::ES_AUTOHSCROLL | win32::ES_PASSWORD | win32::WS_TABSTOP;
        add(
            "Static",
            "密码：",
            win32::SS_LEFT,
            0,
            20,
            y + 3,
            60,
            22,
            hwnd,
            hinstance,
            font,
        );
        let pwd = add(
            "Edit",
            "",
            edit_style,
            IDC_PWD,
            84,
            y,
            cw - 104,
            24,
            hwnd,
            hinstance,
            font,
        );
        y += 32;
        // 仅在「设置密码 / 新建桌面」时需要二次确认；切换验证（Verify）
        // 只显示一个密码框，避免用户误以为切换桌面也要输两遍密码。
        let pwd2 = if mode == Mode::Verify {
            0
        } else {
            add(
                "Static",
                "确认密码：",
                win32::SS_LEFT,
                0,
                20,
                y + 3,
                60,
                22,
                hwnd,
                hinstance,
                font,
            );
            let e2 = add(
                "Edit",
                "",
                edit_style,
                IDC_PWD2,
                84,
                y,
                cw - 104,
                24,
                hwnd,
                hinstance,
                font,
            );
            y += 32;
            e2
        };
        if mode == Mode::NewDesktop {
            win32::EnableWindow(pwd, win32::FALSE);
            win32::EnableWindow(pwd2, win32::FALSE);
        }
        // 密码输入彻底禁用 IME：密码框不需要输入法，且部分输入法（如微信输入法）
        // 的 TSF 跨进程同步调用会在主线程死锁，曾导致托盘/设置/热键整体无响应。
        win32::imm_detach_ime(hwnd);
        win32::imm_detach_ime(pwd);
        win32::imm_detach_ime(pwd2);
        add(
            "Static",
            "",
            win32::SS_LEFT,
            IDC_ERR,
            20,
            y + 4,
            cw - 40,
            22,
            hwnd,
            hinstance,
            font,
        );
        add(
            "Button",
            if mode == Mode::NewDesktop {
                "创建"
            } else {
                "确定"
            },
            win32::BS_PUSHBUTTON | win32::WS_TABSTOP,
            IDC_OK,
            cw - 200,
            ch - 52,
            84,
            28,
            hwnd,
            hinstance,
            font,
        );
        add(
            "Button",
            "取消",
            win32::BS_PUSHBUTTON | win32::WS_TABSTOP,
            IDC_CANCEL,
            cw - 104,
            ch - 52,
            84,
            28,
            hwnd,
            hinstance,
            font,
        );
        win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
        if mode != Mode::NewDesktop {
            win32::SetFocus(pwd);
        }

        let mut msg: win32::MSG = std::mem::zeroed();
        loop {
            let ret = win32::GetMessageW(&mut msg, 0, 0, 0);
            if ret <= 0 {
                break;
            }
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
        let result = with_state(|st| st.result.clone());
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        DIALOG_HWND.store(0, Ordering::Relaxed);
        win32::DeleteObject(font as win32::HANDLE);
        result
    }
}

/// 输入密码验证，返回 None 表示用户取消。
pub fn ask_password(message: &str) -> Option<String> {
    show(Mode::Verify, "MultiDesk - 输入桌面密码", message).flatten()
}

/// 设置或重设桌面密码（含确认），返回 None 表示用户取消。
pub fn ask_new_password(slot: usize) -> Option<String> {
    show(
        Mode::SetNew,
        "MultiDesk - 设置桌面密码",
        &format!("为桌面 {slot} 设置密码。之后切换到该桌面时需输入此密码。"),
    )
    .flatten()
}

/// 新建桌面时选择是否加密：None 取消，Some(None) 不加密，Some(Some(pwd)) 加密。
pub fn ask_new_desktop() -> Option<Option<String>> {
    show(
        Mode::NewDesktop,
        "MultiDesk - 新建桌面",
        "新建虚拟桌面。勾选「加密新桌面」可设置密码，之后切换到该桌面需要验证。",
    )
}

/// 校验加密桌面的密码：Ok(true) 通过，Ok(false) 取消或错误次数耗尽，Err 配置/解密异常。
pub fn verify_encrypted(slot: usize, blob: &str) -> Result<bool, String> {
    let expected = password::decrypt(blob)?;
    for attempt in 0..3 {
        let prompt = format!("桌面 {slot} 已加密，请输入密码：");
        match ask_password(&prompt) {
            None => return Ok(false),
            Some(input) => {
                if input == expected {
                    // 弹窗销毁会触发系统对先前活动窗口（位于原桌面）的激活流程；
                    // 若立即切换桌面，该激活可能在切换落地后把桌面「拽」回原桌面。
                    // 此处不再固定等待——由 vdesktop::switch_to 的「切换后校验 +
                    // 自适应重试 + 稳定确认」机制兜底，正常路径显著更快。
                    return Ok(true);
                }
                let text = if attempt < 2 {
                    "密码错误，请重新输入。"
                } else {
                    "密码错误次数过多，已取消切换。"
                };
                let t = win32::utf16(text);
                let c = win32::utf16("MultiDesk");
                unsafe {
                    win32::MessageBoxW(
                        0,
                        t.as_ptr(),
                        c.as_ptr(),
                        win32::MB_ICONERROR | win32::MB_OK,
                    );
                }
            }
        }
    }
    Ok(false)
}
