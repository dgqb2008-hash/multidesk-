//! Manager：基于 Windows 原生虚拟桌面（Task View）调度热键与桌面增删。
//!
//! 单个进程即可工作：主线程安装全局 WH_KEYBOARD_LL 钩子，命中已绑定组合键时
//! 仅 PostMessage 给自身窗口，随后直接调用原生虚拟桌面 COM 接口切换。
//! 所有虚拟桌面共享任务栏与通知区域，右下角托盘程序不会消失。
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicI64, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use crate::config::{self, Config, MAX_DESKTOPS};
use crate::ipc;
use crate::password;
use crate::ui;
use crate::vdesktop;
use crate::win32;

const WM_APP_EXIT: u32 = win32::WM_APP + 10;
/// 托盘点击回调的异步后续：从 WndProc 投递到主循环，避免在 Explorer 的 SendMessage
/// 上下文中调用虚拟桌面 COM 或 TrackPopupMenu 造成跨进程死锁。
const WM_APP_MENU: u32 = win32::WM_APP + 12;

const ACTION_NEW: usize = 100;
const ACTION_CLOSE: usize = 101;
const ACTION_NEXT: usize = 102;
const ACTION_PREV: usize = 103;
const ACTION_SETTINGS: usize = 104;

const ID_TRAY_MENU_BASE: usize = 100;
const ID_MENU_ADD: usize = 50;
const ID_MENU_SETTINGS: usize = 51;
const ID_MENU_EXIT: usize = 52;

static MANAGER_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_ADDED: AtomicIsize = AtomicIsize::new(0);
/// 上次弹出托盘菜单的时间（GetTickCount64 毫秒），用于合并按下/抬起事件。
static LAST_TRAY_MENU: AtomicI64 = AtomicI64::new(0);
/// (mods, vk, action) 列表，供低层键盘钩子无深拷贝读取。
type HotkeyEntries = Vec<(u32, u32, usize)>;
type HotkeySnapshot = Mutex<Arc<HotkeyEntries>>;

static HOTKEY_SNAPSHOT: OnceLock<HotkeySnapshot> = OnceLock::new();

fn hotkey_snapshot() -> &'static HotkeySnapshot {
    HOTKEY_SNAPSHOT.get_or_init(|| Mutex::new(Arc::new(Vec::new())))
}

struct ManagerState {
    config: Config,
    exe_path: PathBuf,
    hwnd: isize,
    config_mtime: Option<std::time::SystemTime>,
    shutting_down: bool,
}

type Shared = Arc<Mutex<ManagerState>>;

fn lock(state: &Shared) -> std::sync::MutexGuard<'_, ManagerState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_running() -> bool {
    ipc::is_running_fast()
}

fn action_for_key(key: &str) -> Option<usize> {
    if let Some(slot) = key.strip_prefix("desktop.") {
        return slot
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1 && *n <= MAX_DESKTOPS);
    }
    match key {
        config::KEY_NEW_DESKTOP => Some(ACTION_NEW),
        config::KEY_CLOSE_DESKTOP => Some(ACTION_CLOSE),
        config::KEY_NEXT_DESKTOP => Some(ACTION_NEXT),
        config::KEY_PREV_DESKTOP => Some(ACTION_PREV),
        config::KEY_SETTINGS => Some(ACTION_SETTINGS),
        _ => None,
    }
}

fn update_hotkey_snapshot(cfg: &Config) {
    let mut entries = Vec::with_capacity(cfg.hotkeys.len());
    for (key, hk) in &cfg.hotkeys {
        if let Some(action) = action_for_key(key) {
            entries.push((hk.mods, hk.vk, action));
        }
    }
    let mut snapshot = hotkey_snapshot().lock().unwrap_or_else(|e| e.into_inner());
    *snapshot = Arc::new(entries);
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

/// 全局低层键盘钩子：只做一次 Arc 引用计数拷贝与若干次整数比较，
/// 不写管道、不访问磁盘、不调用 COM，命中时立即拦截并返回。
unsafe extern "system" fn keyboard_hook(
    n_code: i32,
    wparam: win32::WPARAM,
    lparam: win32::LPARAM,
) -> win32::LRESULT {
    if n_code == win32::HC_ACTION {
        let info = &*(lparam as *const win32::KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        let down = msg == win32::WM_KEYDOWN || msg == win32::WM_SYSKEYDOWN;
        if down && (info.flags & win32::KF_REPEAT) == 0 && !config::is_modifier_vk(info.vkCode) {
            let guard = hotkey_snapshot().lock().unwrap_or_else(|e| e.into_inner());
            let snapshot = Arc::clone(&guard);
            drop(guard);
            let mods = live_modifiers();
            if let Some((_, _, action)) = snapshot
                .iter()
                .find(|(m, v, _)| *m == mods && *v == info.vkCode)
            {
                let hwnd = MANAGER_HWND.load(Ordering::Relaxed);
                if hwnd != 0 {
                    win32::PostMessageW(hwnd, win32::WM_APP_KEY, *action, 0);
                    return 1;
                }
            }
        }
    }
    win32::CallNextHookEx(0, n_code, wparam, lparam)
}

fn add_tray_icon() {
    if TRAY_ADDED.load(Ordering::Relaxed) != 0 {
        return;
    }
    let mut nid = tray_data();
    nid.uFlags = win32::NIF_MESSAGE | win32::NIF_ICON | win32::NIF_TIP;
    nid.uCallbackMessage = win32::WM_APP_TRAY;
    nid.hIcon = unsafe { win32::load_app_icon(win32::IDI_MULTIDESK_TRAY) };
    let tip = win32::utf16("MultiDesk - 多桌面管理器（右键切换桌面）");
    let n = tip.len().min(nid.szTip.len());
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    let ok = unsafe { win32::Shell_NotifyIconW(win32::NIM_ADD, &nid) };
    if ok == 0 {
        eprintln!(
            "托盘图标注册失败: {} (hwnd={}, icon={}, cbSize={})",
            win32::last_error(),
            nid.hWnd,
            nid.hIcon,
            nid.cbSize
        );
        return;
    }
    TRAY_ADDED.store(1, Ordering::Relaxed);
}

fn remove_tray_icon() {
    if TRAY_ADDED.load(Ordering::Relaxed) == 0 {
        return;
    }
    let nid = tray_data();
    unsafe { win32::Shell_NotifyIconW(win32::NIM_DELETE, &nid) };
    TRAY_ADDED.store(0, Ordering::Relaxed);
}

fn tray_data() -> win32::NOTIFYICONDATAW {
    win32::NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<win32::NOTIFYICONDATAW>() as u32,
        hWnd: MANAGER_HWND.load(Ordering::Relaxed),
        uID: 1,
        ..Default::default()
    }
}

fn show_tray_menu() {
    let (guids, current) = match vdesktop::snapshot() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("读取虚拟桌面失败: {e}");
            return;
        }
    };
    let current_slot = guids.iter().position(|g| *g == current).map(|i| i + 1);
    let cfg = config::load_config().unwrap_or_default();

    let menu = unsafe { win32::CreatePopupMenu() };
    if menu == 0 {
        return;
    }
    for i in 0..guids.len() {
        let slot = i + 1;
        let hk = cfg
            .hotkeys
            .get(&config::desktop_key(slot))
            .map(config::format_hotkey)
            .unwrap_or_default();
        let label = format!(
            "桌面 {slot}  [{hk}]{}",
            if Some(slot) == current_slot {
                " ✓"
            } else {
                ""
            }
        );
        let text = win32::utf16(&label);
        unsafe {
            win32::AppendMenuW(
                menu,
                win32::MF_STRING,
                ID_TRAY_MENU_BASE + slot,
                text.as_ptr(),
            );
        }
    }
    unsafe {
        win32::AppendMenuW(menu, win32::MF_SEPARATOR, 0, ptr::null());
        let add = win32::utf16("新建桌面");
        win32::AppendMenuW(menu, win32::MF_STRING, ID_MENU_ADD, add.as_ptr());
        let settings = win32::utf16("快捷键设置...");
        win32::AppendMenuW(menu, win32::MF_STRING, ID_MENU_SETTINGS, settings.as_ptr());
        let exit = win32::utf16("退出 MultiDesk");
        win32::AppendMenuW(menu, win32::MF_STRING, ID_MENU_EXIT, exit.as_ptr());
    }
    let mut pt = win32::POINT::default();
    let hwnd = MANAGER_HWND.load(Ordering::Relaxed);
    unsafe {
        win32::GetCursorPos(&mut pt);
        // 隐藏的消息窗口无法直接成为前台窗口，先临时显示（0 尺寸无可见 UI），
        // 否则在任务栏拥有焦点时 TrackPopupMenu 会被立刻判为失焦而关闭。
        win32::ShowWindow(hwnd, win32::SW_SHOW);
        win32::SetForegroundWindow(hwnd);
        let cmd = win32::TrackPopupMenu(
            menu,
            win32::TPM_LEFTALIGN | win32::TPM_RETURNCMD | win32::TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        win32::DestroyMenu(menu);
        // 标准托盘菜单收尾：投递 WM_NULL 让菜单真正退出消息循环，再隐藏窗口。
        win32::PostMessageW(hwnd, win32::WM_NULL, 0, 0);
        win32::ShowWindow(hwnd, win32::SW_HIDE);
        // 命令投递放到工作线程：加密桌面的 switch 命令会同步等待密码弹窗
        // 结果，若在主线程（托盘菜单所在线程）直接调用，弹窗期间主线程
        // 消息泵停摆，托盘/热键全部失灵。
        if cmd >= ID_TRAY_MENU_BASE {
            let slot = cmd - ID_TRAY_MENU_BASE;
            thread::spawn(move || {
                let _ = ipc::command(&format!("switch {slot}"));
            });
        } else {
            let arg = match cmd {
                ID_MENU_ADD => Some("add"),
                ID_MENU_SETTINGS => Some("settings"),
                ID_MENU_EXIT => Some("exit"),
                _ => None,
            };
            if let Some(c) = arg {
                thread::spawn(move || {
                    let _ = ipc::command(c);
                });
            }
        }
    }
}

pub fn run(foreground: bool) -> Result<(), String> {
    if !foreground {
        unsafe { win32::FreeConsole() };
    }

    let sid = ipc::session_id();
    let mutex_name = win32::utf16(&format!("MultiDesk_Manager_S{sid}"));
    let mutex = unsafe { win32::CreateMutexW(ptr::null(), win32::FALSE, mutex_name.as_ptr()) };
    if mutex == win32::invalid_handle() {
        return Err(format!("CreateMutexW 失败: {}", win32::last_error()));
    }
    if win32::last_error() == win32::ERROR_ALREADY_EXISTS || is_running() {
        unsafe { win32::CloseHandle(mutex) };
        return Ok(());
    }

    let mut cfg = config::load_config()?;
    // 软件模拟后端（Win7/8/8.1）需要先确保桌面状态文件存在
    vdesktop::backend_init()?;
    let (guids, _) = vdesktop::snapshot()?;
    // 启动时不再自动新建桌面补齐配置数量：此前「补齐」逻辑会在每次重启时
    // 悄悄创建桌面（用户未做任何操作桌面却变多）。改为以系统实际桌面数为准。
    cfg.desktop_count = guids.len().clamp(1, MAX_DESKTOPS);
    config::ensure_hotkeys(&mut cfg);
    config::save_config(&cfg)?;
    update_hotkey_snapshot(&cfg);

    let hwnd = create_message_window();
    MANAGER_HWND.store(hwnd, Ordering::Relaxed);
    let state = Arc::new(Mutex::new(ManagerState {
        config: cfg,
        exe_path: std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?,
        hwnd,
        config_mtime: config::config_mtime(),
        shutting_down: false,
    }));

    let listener_state = Arc::clone(&state);
    thread::spawn(move || pipe_server_loop(listener_state));
    let watcher_state = Arc::clone(&state);
    thread::spawn(move || watcher_loop(watcher_state));
    thread::spawn(watchdog_loop);

    let hook = unsafe {
        win32::SetWindowsHookExW(
            win32::WH_KEYBOARD_LL,
            keyboard_hook,
            win32::GetModuleHandleW(ptr::null()),
            0,
        )
    };
    if hook == 0 {
        return Err(format!(
            "SetWindowsHookExW(WH_KEYBOARD_LL) 失败: {}",
            win32::last_error()
        ));
    }

    if lock(&state).config.show_tray_icon {
        add_tray_icon();
    }

    let mut msg: win32::MSG = unsafe { std::mem::zeroed() };
    loop {
        let ret = unsafe { win32::GetMessageW(&mut msg, 0, 0, 0) };
        if ret <= 0 || msg.message == WM_APP_EXIT {
            break;
        }
        if msg.message == WM_APP_MENU {
            show_tray_menu();
            continue;
        }
        if msg.message == win32::WM_APP_KEY {
            // 热键动作放到工作线程执行：涉及密码弹窗/虚拟桌面 COM，主线程
            // 绝不创建窗口或阻塞，避免输入法 TSF 死锁冻结托盘与热键。
            // 切换类动作不持状态锁：密码弹窗可能长时间打开，持锁会阻塞
            // 其他命令与热键，造成动作排队、密码框连环弹出。
            let action = msg.wParam;
            let st = Arc::clone(&state);
            thread::spawn(move || {
                let result = if action <= MAX_DESKTOPS {
                    switch_to(action)
                } else {
                    match action {
                        ACTION_NEXT => switch_relative(1),
                        ACTION_PREV => switch_relative(-1),
                        ACTION_NEW => {
                            // 新建桌面选项弹窗在锁外收集，避免持锁弹窗。
                            // Some(Some("")) = 创建不加密桌面（空密码标记）；
                            // None/Some(None) = 用户取消，不创建任何桌面。
                            let choice = match ui::ask_new_desktop() {
                                None | Some(None) => return,
                                Some(Some(c)) if c.is_empty() => None,
                                Some(Some(pwd)) => Some(pwd),
                            };
                            let mut st = lock(&st);
                            if st.shutting_down {
                                return;
                            }
                            add_desktop(&mut st, choice)
                        }
                        _ => {
                            let mut st = lock(&st);
                            if st.shutting_down {
                                return;
                            }
                            handle_action_locked(&mut st, action)
                        }
                    }
                };
                if let Err(e) = result {
                    eprintln!("热键执行失败: {e}");
                }
            });
            continue;
        }
        unsafe {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
    }

    remove_tray_icon();
    unsafe { win32::UnhookWindowsHookEx(hook) };
    {
        let mut st = lock(&state);
        st.shutting_down = true;
    }
    unsafe { win32::CloseHandle(mutex) };
    Ok(())
}

unsafe extern "system" fn message_wnd_proc(
    hwnd: win32::HWND,
    msg: win32::UINT,
    wparam: win32::WPARAM,
    lparam: win32::LPARAM,
) -> win32::LRESULT {
    if msg == win32::WM_CLOSE {
        // 窗口被外部请求关闭时走统一退出路径，确保托盘图标与钩子被清理。
        win32::PostMessageW(hwnd, WM_APP_EXIT, 0, 0);
        return 0;
    }
    if msg == win32::WM_APP_TRAY {
        // Explorer 用 SendMessage 直接调用窗口过程投递托盘回调，不会进入 GetMessageW 主循环。
        let ev = lparam as u32;
        let is_click = ev == win32::WM_RBUTTONDOWN
            || ev == win32::WM_RBUTTONUP
            || ev == win32::WM_LBUTTONDOWN
            || ev == win32::WM_LBUTTONUP;
        // 兼容不同 Windows 版本只发 DOWN 或只发 UP，并用 400ms 防抖合并一次点击。
        let now = unsafe { win32::GetTickCount64() } as i64;
        let last = LAST_TRAY_MENU.load(Ordering::Relaxed);
        if is_click && now.saturating_sub(last) > 400 {
            LAST_TRAY_MENU.store(now, Ordering::Relaxed);
            // Explorer 对托盘图标的点击是同步 SendMessage 进 WndProc 的；
            // 立刻返回，把弹出菜单交给主循环，防止与 Shell_NotifyIcon/COM 互等死锁。
            win32::PostMessageW(hwnd, WM_APP_MENU, 0, 0);
        }
        return 0;
    }
    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_message_window() -> isize {
    let class_name = win32::utf16("MultiDeskManagerClass");
    let wnd_name = win32::utf16("MultiDeskManager");
    unsafe {
        let hinstance = win32::GetModuleHandleW(ptr::null());
        let wc = win32::WNDCLASSW {
            style: 0,
            lpfnWndProc: message_wnd_proc,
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
        // WS_POPUP：无标题栏。托盘菜单弹出前会临时 ShowWindow 此窗口，
        // 若用默认 WS_OVERLAPPED（带标题栏），0 尺寸窗口的标题条会在
        // 屏幕左上角闪现 "MultiDeskManager" 字样。
        win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            wnd_name.as_ptr(),
            win32::WS_POPUP,
            0,
            0,
            0,
            0,
            0,
            0,
            hinstance,
            ptr::null(),
        )
    }
}

fn persist(st: &mut ManagerState) {
    if let Err(e) = config::save_config(&st.config) {
        eprintln!("保存配置失败: {e}");
    }
    st.config_mtime = config::config_mtime();
}

/// 使配置热键与实际虚拟桌面数量保持一致，并刷新钩子快照。
fn sync_with_system(st: &mut ManagerState, count: usize) {
    let changed = st.config.desktop_count != count;
    st.config.desktop_count = count.clamp(1, MAX_DESKTOPS);
    config::ensure_hotkeys(&mut st.config);
    for i in (count + 1)..=MAX_DESKTOPS {
        st.config.hotkeys.remove(&config::desktop_key(i));
    }
    update_hotkey_snapshot(&st.config);
    if changed {
        persist(st);
    }
}

fn switch_to(slot: usize) -> Result<String, String> {
    let (guids, current) = vdesktop::snapshot()?;
    if slot == 0 || slot > guids.len() {
        return Err(format!(
            "桌面 {slot} 不存在（当前共 {} 个桌面）",
            guids.len()
        ));
    }
    let target = &guids[slot - 1];
    if *target == current {
        return Ok(format!("已在桌面 {slot}"));
    }
    let cfg = config::load_config().unwrap_or_default();
    if let Some(blob) = cfg.desktop_passwords.get(&vdesktop::guid_key(target)) {
        if !ui::verify_encrypted(slot, blob)? {
            return Ok(format!("已取消切换到桌面 {slot}"));
        }
    }
    vdesktop::switch_to(slot - 1)?;
    Ok(format!("已切换到桌面 {slot}"))
}

fn switch_relative(delta: isize) -> Result<String, String> {
    let (guids, current) = vdesktop::snapshot()?;
    let n = guids.len() as isize;
    if n == 0 {
        return Err("没有可用桌面".into());
    }
    let pos = guids.iter().position(|g| *g == current).unwrap_or(0) as isize;
    let next = ((pos + delta).rem_euclid(n)) as usize;
    switch_to(next + 1)
}

/// 新建桌面。「加密与否」的弹窗必须由调用方在锁外先行收集
/// （见 execute_command 的 add/ui_add_desktop 分支），避免持锁弹窗阻塞其他命令。
fn add_desktop(st: &mut ManagerState, choice: Option<String>) -> Result<String, String> {
    let (before, origin) = vdesktop::snapshot()?;
    if before.len() >= MAX_DESKTOPS {
        return Err(format!("最多支持 {MAX_DESKTOPS} 个桌面"));
    }
    let new_guid = vdesktop::create_desktop()?;
    let (after, now_current) = vdesktop::snapshot()?;
    let slot = after.len();
    sync_with_system(st, slot);
    // Shell 创建桌面时会自动跳到新桌面；随后弹窗销毁引发的前台重分配又把
    // 桌面「拽」回原桌面，造成来回跳。改为：创建后立即切回原桌面并稳定
    // 驻留，不停留在新建桌面上。
    if now_current != origin {
        if let Some(idx) = after.iter().position(|g| *g == origin) {
            vdesktop::switch_to(idx)?;
        }
    }
    if let Some(pwd) = choice {
        let cipher = password::encrypt(&pwd)?;
        st.config
            .desktop_passwords
            .insert(vdesktop::guid_key(&new_guid), cipher);
        persist(st);
        Ok(format!("新建加密桌面 {slot} 成功"))
    } else {
        Ok(format!("新建桌面 {slot} 成功"))
    }
}

fn remove_desktop(st: &mut ManagerState, slot: usize) -> Result<String, String> {
    let (guids, _) = vdesktop::snapshot()?;
    if slot == 0 || slot > guids.len() {
        return Err(format!(
            "桌面 {slot} 不存在（当前共 {} 个桌面）",
            guids.len()
        ));
    }
    let removed_key = vdesktop::guid_key(&guids[slot - 1]);
    vdesktop::remove_desktop(slot - 1)?;
    let (after, _) = vdesktop::snapshot()?;
    sync_with_system(st, after.len());
    if st.config.desktop_passwords.remove(&removed_key).is_some() {
        persist(st);
    }
    Ok(format!("已删除桌面 {slot}，当前共 {} 个桌面", after.len()))
}

fn open_settings(st: &ManagerState) -> Result<String, String> {
    // 已打开时直接激活，避免重复点击产生多个设置窗口
    let cls = win32::utf16("MultiDeskSettingsClass");
    let existing = unsafe { win32::FindWindowW(cls.as_ptr(), ptr::null()) };
    if existing != 0 {
        unsafe {
            win32::ShowWindow(existing, win32::SW_RESTORE);
            win32::SetForegroundWindow(existing);
        }
        return Ok("快捷键设置已打开".into());
    }
    let args = format!("--settings-ui --pipe \"{}\"", ipc::pipe_name());
    spawn_self(&st.exe_path, &args)
}

fn spawn_self(exe: &std::path::Path, args: &str) -> Result<String, String> {
    let mut cmd = win32::utf16(&format!("\"{}\" {}", exe.display(), args));
    let app = win32::utf16(&exe.to_string_lossy());
    let mut si: win32::STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<win32::STARTUPINFOW>() as u32;
    let mut pi: win32::PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        win32::CreateProcessW(
            app.as_ptr(),
            cmd.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            win32::FALSE,
            0,
            ptr::null(),
            ptr::null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err(format!("CreateProcessW 失败: {}", win32::last_error()));
    }
    unsafe {
        win32::CloseHandle(pi.hThread);
        win32::CloseHandle(pi.hProcess);
    }
    Ok("已打开快捷键设置".into())
}

/// 仅处理需要状态锁的动作（删除当前桌面/打开设置）。切换、新建等涉及
/// 密码/选项弹窗的动作必须锁外执行，
/// 见 run() 的 WM_APP_KEY 分支与 execute_command。
fn handle_action_locked(st: &mut ManagerState, action: usize) -> Result<String, String> {
    match action {
        ACTION_CLOSE => {
            let (guids, current) = vdesktop::snapshot()?;
            let slot = guids
                .iter()
                .position(|g| *g == current)
                .map(|i| i + 1)
                .unwrap_or(1);
            remove_desktop(st, slot)
        }
        ACTION_SETTINGS => open_settings(st),
        _ => Ok(String::new()),
    }
}

fn status_text() -> String {
    let (guids, current) = match vdesktop::snapshot() {
        Ok(v) => v,
        Err(e) => return format!("错误: {e}"),
    };
    let cfg = config::load_config().unwrap_or_default();
    let current_slot = guids.iter().position(|g| *g == current).map(|i| i + 1);
    let mut lines = vec![
        format!(
            "当前虚拟桌面: 桌面 {} ({})",
            current_slot.unwrap_or(0),
            vdesktop::short_id(&current)
        ),
        format!("虚拟桌面总数: {}", guids.len()),
        "桌面列表:".into(),
    ];
    for (i, id) in guids.iter().enumerate() {
        let slot = i + 1;
        let mark = if Some(slot) == current_slot { " *" } else { "" };
        let hk = cfg
            .hotkeys
            .get(&config::desktop_key(slot))
            .map(config::format_hotkey)
            .unwrap_or_else(|| "-".into());
        lines.push(format!(
            "  {slot}{mark}: {}  热键={hk}",
            vdesktop::short_id(id)
        ));
    }
    lines.push("动作热键:".into());
    for key in [
        config::KEY_NEW_DESKTOP,
        config::KEY_CLOSE_DESKTOP,
        config::KEY_NEXT_DESKTOP,
        config::KEY_PREV_DESKTOP,
        config::KEY_SETTINGS,
    ] {
        if let Some(hk) = cfg.hotkeys.get(key) {
            lines.push(format!(
                "  {}: {}",
                config::label_for(key),
                config::format_hotkey(hk)
            ));
        }
    }
    lines.join("\n")
}

/// 返回 (响应文本, 是否需要退出)
///
/// 不再全程持有状态锁：涉及密码弹窗的命令（switch/add/ui_encrypt/ui_decrypt）
/// 先在锁外弹窗收集输入，再短暂持锁读写配置。此前 handle_connection 在整个
/// 弹窗期间持有锁，导致弹窗打开时所有 IPC 命令与热键阻塞排队，
/// 弹窗关闭后排队动作连环执行、密码框反复弹出。
fn execute_command(state: &Shared, cmd: &str) -> (String, bool) {
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    let Some(first) = parts.first() else {
        return ("空命令".into(), false);
    };
    let res = match (*first).to_ascii_lowercase().as_str() {
        "list" | "status" => Ok(status_text()),
        "switch" => parts
            .get(1)
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or_else(|| "用法: switch <桌面编号>".to_string())
            .and_then(switch_to),
        "next" => switch_relative(1),
        "prev" => switch_relative(-1),
        "add" | "ui_add_desktop" => {
            // Some(Some("")) = 创建不加密桌面（空密码标记）；
            // None/Some(None) = 用户取消，不创建。
            let choice = match ui::ask_new_desktop() {
                None | Some(None) => return ("已取消新建桌面".into(), false),
                Some(Some(c)) if c.is_empty() => None,
                Some(Some(pwd)) => Some(pwd),
            };
            let mut st = lock(state);
            if st.shutting_down {
                return ("MultiDesk 正在退出".into(), false);
            }
            add_desktop(&mut st, choice)
        }
        "remove" | "close" => {
            let slot = match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
                Some(s) => s,
                None => vdesktop::snapshot()
                    .ok()
                    .and_then(|(guids, current)| {
                        guids.iter().position(|g| *g == current).map(|i| i + 1)
                    })
                    .unwrap_or(1),
            };
            let mut st = lock(state);
            remove_desktop(&mut st, slot)
        }
        "reload" => match config::load_config() {
            Ok(mut cfg) => {
                match vdesktop::snapshot() {
                    Ok((guids, _)) => cfg.desktop_count = guids.len().clamp(1, MAX_DESKTOPS),
                    Err(e) => return (format!("错误: {e}"), false),
                }
                let mut st = lock(state);
                config::ensure_hotkeys(&mut cfg);
                st.config = cfg;
                st.config_mtime = config::config_mtime();
                update_hotkey_snapshot(&st.config);
                if st.config.show_tray_icon {
                    add_tray_icon();
                } else {
                    remove_tray_icon();
                }
                Ok("配置已重新加载".into())
            }
            Err(e) => Err(e),
        },
        "settings" => {
            let st = lock(state);
            open_settings(&st)
        }
        "ui_set_hotkey" => {
            let key = parts.get(1).copied().unwrap_or("");
            let text = parts.get(2).copied().unwrap_or("");
            match (config::parse_hotkey(text), {
                let st = lock(state);
                st.config.hotkeys.contains_key(key)
            }) {
                (Ok(hk), true) => {
                    let mut st = lock(state);
                    let conflict = st
                        .config
                        .hotkeys
                        .iter()
                        .find(|(k, v)| *k != key && **v == hk)
                        .map(|(k, _)| k.clone());
                    if let Some(other) = conflict {
                        Err(format!("热键 {} 与 {} 冲突", text, other))
                    } else {
                        st.config.hotkeys.insert(key.to_string(), hk);
                        update_hotkey_snapshot(&st.config);
                        persist(&mut st);
                        Ok(format!("已保存 {} = {}", config::label_for(key), text))
                    }
                }
                (Err(e), _) => Err(format!("无效热键: {e}")),
                (_, false) => Err(format!("未知设置项: {key}")),
            }
        }
        "ui_remove_desktop" => match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
            Some(slot) => {
                let mut st = lock(state);
                remove_desktop(&mut st, slot)
            }
            None => Err("用法: ui_remove_desktop <slot>".into()),
        },
        "ui_encrypt_desktop" => match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
            Some(slot) => {
                let (guids, _) = match vdesktop::snapshot() {
                    Ok(v) => v,
                    Err(e) => return (format!("错误: {e}"), false),
                };
                if slot == 0 || slot > guids.len() {
                    return (
                        format!("桌面 {slot} 不存在（当前共 {} 个桌面）", guids.len()),
                        false,
                    );
                }
                // 密码弹窗在锁外执行，避免阻塞其他命令与热键。
                match ui::ask_new_password(slot) {
                    None => Ok("已取消设置密码".into()),
                    Some(pwd) => match password::encrypt(&pwd) {
                        Ok(cipher) => {
                            let mut st = lock(state);
                            st.config
                                .desktop_passwords
                                .insert(vdesktop::guid_key(&guids[slot - 1]), cipher);
                            persist(&mut st);
                            Ok(format!("已为桌面 {slot} 设置密码"))
                        }
                        Err(e) => Err(e),
                    },
                }
            }
            None => Err("用法: ui_encrypt_desktop <slot>".into()),
        },
        "ui_decrypt_desktop" => match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
            Some(slot) => {
                let (guids, _) = match vdesktop::snapshot() {
                    Ok(v) => v,
                    Err(e) => return (format!("错误: {e}"), false),
                };
                if slot == 0 || slot > guids.len() {
                    return (
                        format!("桌面 {slot} 不存在（当前共 {} 个桌面）", guids.len()),
                        false,
                    );
                }
                let key = vdesktop::guid_key(&guids[slot - 1]);
                let blob = {
                    let st = lock(state);
                    st.config.desktop_passwords.get(&key).cloned()
                };
                match blob {
                    None => Ok(format!("桌面 {slot} 未加密")),
                    // 验证弹窗在锁外执行。
                    Some(blob) => match ui::verify_encrypted(slot, &blob) {
                        Ok(false) => Ok("已取消取消加密".into()),
                        Ok(true) => {
                            let mut st = lock(state);
                            st.config.desktop_passwords.remove(&key);
                            persist(&mut st);
                            Ok(format!("已取消桌面 {slot} 的加密"))
                        }
                        Err(e) => Err(e),
                    },
                }
            }
            None => Err("用法: ui_decrypt_desktop <slot>".into()),
        },
        "ui_set_option" => {
            let name = parts.get(1).copied().unwrap_or("");
            let val = parts.get(2).copied().unwrap_or("");
            let b = match val.to_ascii_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            match (name, b) {
                ("show_tray_icon", Some(v)) => {
                    {
                        let mut st = lock(state);
                        st.config.show_tray_icon = v;
                        persist(&mut st);
                    }
                    if v {
                        add_tray_icon();
                    } else {
                        remove_tray_icon();
                    }
                    Ok("已保存 show_tray_icon".into())
                }
                ("launch_shell", Some(_)) => {
                    Ok("原生虚拟桌面共享系统任务栏，无需此选项（已忽略）".into())
                }
                _ => Err("用法: ui_set_option <show_tray_icon> <true|false>".into()),
            }
        }
        "exit" | "quit" => Ok("MultiDesk 正在退出".into()),
        "help" => Ok(
            "命令: list | switch <n> | next | prev | add | remove [n] | reload | settings | exit"
                .into(),
        ),
        other => Err(format!("未知命令: {other}")),
    };
    let shutdown = matches!(*first, "exit" | "quit") && res.is_ok();
    (res.unwrap_or_else(|e| format!("错误: {e}")), shutdown)
}

fn handle_connection(h: isize, state: &Shared) {
    let mut shutdown = false;
    while let Ok(hdr) = ipc::read_header(h) {
        match hdr.kind {
            ipc::KIND_HELLO => {}
            ipc::KIND_CMD => {
                let mut payload = vec![0u8; hdr.a as usize];
                if ipc::read_exact(h, &mut payload).is_err() {
                    break;
                }
                let cmd = String::from_utf8_lossy(&payload);
                let cmd = cmd.into_owned();
                // 命令直接在连接线程执行（含密码弹窗）：主线程只负责消息泵，
                // 绝不创建窗口，避免输入法 TSF 跨进程死锁冻结托盘/热键/退出。
                // 状态锁由 execute_command 按需短暂持有，弹窗期间不持锁，
                // 否则弹窗打开时所有命令与热键都会阻塞排队。
                let (resp, do_shutdown) = execute_command(state, &cmd);
                let _ = ipc::send_text(h, ipc::KIND_RESP, &resp);
                unsafe { win32::FlushFileBuffers(h) };
                shutdown = do_shutdown;
                break;
            }
            _ => break,
        }
    }
    unsafe {
        win32::DisconnectNamedPipe(h);
        win32::CloseHandle(h);
    }
    if shutdown {
        let hwnd = lock(state).hwnd;
        unsafe { win32::PostMessageW(hwnd, WM_APP_EXIT, 0, 0) };
    }
}

/// 看门狗：工作线程每 5 秒探测主线程是否在泵消息；卡死时落盘日志便于事后定位。
/// （此前排查发现：密码框触发的 TSF/IME 跨进程死锁会让主线程整体冻结，
/// 托盘、热键、退出全部失灵且不留任何痕迹。）
fn watchdog_loop() {
    static HUNG_LOGGED: AtomicI64 = AtomicI64::new(0);
    loop {
        thread::sleep(Duration::from_millis(5000));
        let hwnd = MANAGER_HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            continue;
        }
        let mut res: usize = 0;
        let ok = unsafe {
            win32::SendMessageTimeoutW(
                hwnd,
                win32::WM_NULL,
                0,
                0,
                win32::SMTO_ABORTIFHUNG,
                4000,
                &mut res,
            )
        };
        if ok == 0 && HUNG_LOGGED.swap(1, Ordering::Relaxed) == 0 {
            watchdog_log("主线程疑似卡死：连续 4 秒无消息响应");
        } else if ok != 0 && HUNG_LOGGED.swap(0, Ordering::Relaxed) == 1 {
            watchdog_log("主线程已恢复消息响应");
        }
    }
}

fn watchdog_log(msg: &str) {
    use std::io::Write as _;
    use std::time::{SystemTime, UNIX_EPOCH};
    let path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("multidesk-hang.log")));
    let Some(path) = path else { return };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[unix {secs}] {msg}");
    }
}

fn pipe_server_loop(state: Shared) {
    loop {
        if lock(&state).shutting_down {
            break;
        }
        let h = match ipc::create_server_pipe() {
            Ok(h) => h,
            Err(e) => {
                eprintln!("管道创建失败: {e}");
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        let connected = unsafe { win32::ConnectNamedPipe(h, ptr::null()) };
        if connected == 0 && win32::last_error() != win32::ERROR_PIPE_CONNECTED {
            unsafe { win32::CloseHandle(h) };
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let st = Arc::clone(&state);
        thread::spawn(move || handle_connection(h, &st));
    }
}

fn watcher_loop(state: Shared) {
    let mut known_count = vdesktop::snapshot().map(|(g, _)| g.len()).unwrap_or(1);
    loop {
        thread::sleep(Duration::from_millis(500));
        let (shutting_down, last_mtime) = {
            let st = lock(&state);
            (st.shutting_down, st.config_mtime)
        };
        if shutting_down {
            break;
        }
        let mtime = config::config_mtime();
        let mut tray_wanted = None;
        if mtime != last_mtime {
            match config::load_config() {
                Ok(mut cfg) => {
                    // 读取期间若文件又被写入（如设置密码），跳过本轮，下一轮重新加载
                    if config::config_mtime() != mtime {
                        continue;
                    }
                    let (guids, _) = match vdesktop::snapshot() {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    cfg.desktop_count = guids.len().clamp(1, MAX_DESKTOPS);
                    config::ensure_hotkeys(&mut cfg);
                    // 仅短时间持锁更新内存快照；COM 与 Shell_NotifyIcon 都在锁外执行，
                    // 避免与主线程/Explorer 的托盘回调形成互等死锁。
                    {
                        let mut st = lock(&state);
                        if st.config_mtime != last_mtime {
                            continue;
                        }
                        st.config = cfg;
                        st.config_mtime = mtime;
                        update_hotkey_snapshot(&st.config);
                        tray_wanted = Some(st.config.show_tray_icon);
                    }
                }
                Err(e) => eprintln!("配置重载失败: {e}"),
            }
        }
        if let Some(show) = tray_wanted {
            if show {
                add_tray_icon();
            } else {
                remove_tray_icon();
            }
        }
        // 用户在任务视图手动增删桌面时同步热键表，不自动删除桌面
        if let Ok((guids, _)) = vdesktop::snapshot() {
            if guids.len() != known_count {
                known_count = guids.len();
                let mut st = lock(&state);
                sync_with_system(&mut st, guids.len());
            }
        }
    }
}
