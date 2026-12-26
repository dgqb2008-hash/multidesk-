//! Windows 10/11 原生虚拟桌面（Task View）COM 接口封装。
//!
//! 仅使用系统已实现的 Shell COM 对象，不创建额外 WinSta0 Desktop，
//! 因而所有虚拟桌面共享同一个 Explorer 任务栏与通知区域（右下角托盘图标常驻）。
//!
//! 内部接口 `IVirtualDesktopManagerInternal` 未公开，其 IID 与 vtable 随 Windows
//! 版本变化。这里按实测版本探测并绑定已确认的 ABI；不支持的版本返回明确错误，
//! 避免误调错位槽位造成崩溃。

use std::ffi::c_void;
use std::ptr;
use std::sync::mpsc;
use std::sync::OnceLock;

use crate::win32::{self, DWORD, GUID};

const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> GUID {
    GUID {
        Data1: d1,
        Data2: d2,
        Data3: d3,
        Data4: d4,
    }
}

const CLSID_IMMERSIVE_SHELL: GUID = guid(
    0xC2F0_3A33,
    0x21F5,
    0x47FA,
    [0xB4, 0xBB, 0x15, 0x63, 0x62, 0xA2, 0xF2, 0x39],
);
const IID_ISERVICE_PROVIDER: GUID = guid(
    0x6D51_40C1,
    0x7436,
    0x11CE,
    [0x80, 0x34, 0x00, 0xAA, 0x00, 0x60, 0x09, 0xFA],
);
const SID_VIRTUAL_DESKTOP_MANAGER_INTERNAL: GUID = guid(
    0xC5E0_CDCA,
    0x7B6E,
    0x41B2,
    [0x9F, 0xC4, 0xD9, 0x39, 0x75, 0xCC, 0x46, 0x7B],
);

/// Win10 1507/1511（build 10240/10586）：首个正式版 ABI。
/// IID 见 Grabacr07/VirtualDesktop issue #9（该 IID 自 1607 Insider 14372 起被替换），
/// vtable 与 Win10 (17763+) 同构：GetCurrentDesktop=6(2参) GetDesktops=7
/// SwitchDesktop=9(2参) CreateDesktop=10(2参) RemoveDesktop=11，
/// IVirtualDesktop IID 同为 FF72FFDD（见 stackoverflow.com/a/32417530 / VDesk）。
const IID_VDM_INTERNAL_WIN10_1507: GUID = guid(
    0xAF8D_A486,
    0x95BB,
    0x4460,
    [0xB3, 0xB7, 0x6E, 0x7A, 0x6B, 0x29, 0x62, 0xB5],
);
const IID_VDM_INTERNAL_WIN10: GUID = guid(
    0xF315_74D6,
    0xB682,
    0x4CDC,
    [0xBD, 0x56, 0x18, 0x27, 0x86, 0x0A, 0xBE, 0xC6],
);
const IID_VDM_INTERNAL_WIN10_1607: GUID = guid(
    0x9AC0_B5C8,
    0x1484,
    0x4C5B,
    [0x95, 0x33, 0x41, 0x34, 0xA0, 0xF9, 0x7C, 0xEA],
);
const IID_VDM_INTERNAL_SERVER2022: GUID = guid(
    0x094A_FE11,
    0x44F2,
    0x4BA0,
    [0x97, 0x6F, 0x29, 0xA9, 0x7E, 0x26, 0x3E, 0xE0],
);
const IID_VDM_INTERNAL_WIN11_22000: GUID = guid(
    0xB2F9_25B9,
    0x5A0F,
    0x4D2E,
    [0x9F, 0x4D, 0x2B, 0x15, 0x07, 0x59, 0x3C, 0x10],
);
const IID_VDM_INTERNAL_WIN11_24H2: GUID = guid(
    0x53F5_CA0B,
    0x158F,
    0x4124,
    [0x90, 0x0C, 0x05, 0x71, 0x58, 0x06, 0x0B, 0x27],
);

const IID_VIRTUAL_DESKTOP_WIN10: GUID = guid(
    0xFF72_FFDD,
    0xBE7E,
    0x43FC,
    [0x9C, 0x03, 0xAD, 0x81, 0x68, 0x1E, 0x88, 0xE4],
);
const IID_VIRTUAL_DESKTOP_SERVER2022: GUID = guid(
    0x62FD_F88B,
    0x11CA,
    0x4AFB,
    [0x8B, 0xD8, 0x22, 0x96, 0xDF, 0xAE, 0x49, 0xE2],
);
const IID_VIRTUAL_DESKTOP_WIN11_22000: GUID = guid(
    0x536D_3495,
    0xB208,
    0x4CC9,
    [0xAE, 0x26, 0xDE, 0x81, 0x11, 0x27, 0x5B, 0xF8],
);
const IID_VIRTUAL_DESKTOP_WIN11_24H2: GUID = guid(
    0x3F07_F4BE,
    0xB107,
    0x441A,
    [0xAF, 0x0F, 0x39, 0xD8, 0x25, 0x29, 0x07, 0x2C],
);
type HrFn2 = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type HrFn3 = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
type HrFn4 = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> i32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

/// 各系统版本的接口变体。vtable 索引与签名按社区广泛验证的实测表
/// （MScholtes/VirtualDesktop、VD.ahk、Grabacr07/VirtualDesktop）整理：
/// - Win10_1507 (10240/10586，即 Win10 1507/1511) 与 Win10 (17763-19045) 同构：
///   GetCurrentDesktop=6(2参) GetDesktops=7 SwitchDesktop=9(2参)
///   CreateDesktop=10(2参) RemoveDesktop=11
/// - Win10_1607 (14393/Server 2016) 与 Win10 (17763-19045) 同构：
///   GetCurrentDesktop=6(2参) GetDesktops=7 SwitchDesktop=9(2参)
///   CreateDesktop=10(2参) RemoveDesktop=11
/// - Server2022 (20348) 与 Win11_22000 同构：GetCurrentDesktop=6(3参)
///   GetDesktops=7(3参) SwitchDesktop=9(3参) CreateDesktop=10(3参)
///   RemoveDesktop=12
/// - Win11_24H2 (26100/25H2，亦含 23H2 3085+)：GetCurrentDesktop=6(2参)
///   GetDesktops=7(2参) SwitchDesktop=9(2参) CreateDesktop=11(2参)
///   RemoveDesktop=13
#[derive(Clone, Copy)]
enum Abi {
    Win10_1507,
    Win10,
    Win10_1607,
    Server2022,
    Win11_22000,
    Win11_24H2,
}

impl Abi {
    fn internal_iid(self) -> &'static GUID {
        match self {
            Abi::Win10_1507 => &IID_VDM_INTERNAL_WIN10_1507,
            Abi::Win10 => &IID_VDM_INTERNAL_WIN10,
            Abi::Win10_1607 => &IID_VDM_INTERNAL_WIN10_1607,
            Abi::Server2022 => &IID_VDM_INTERNAL_SERVER2022,
            Abi::Win11_22000 => &IID_VDM_INTERNAL_WIN11_22000,
            Abi::Win11_24H2 => &IID_VDM_INTERNAL_WIN11_24H2,
        }
    }

    fn desktop_iid(self) -> &'static GUID {
        match self {
            Abi::Win10_1507 | Abi::Win10 | Abi::Win10_1607 => &IID_VIRTUAL_DESKTOP_WIN10,
            Abi::Server2022 => &IID_VIRTUAL_DESKTOP_SERVER2022,
            Abi::Win11_22000 => &IID_VIRTUAL_DESKTOP_WIN11_22000,
            Abi::Win11_24H2 => &IID_VIRTUAL_DESKTOP_WIN11_24H2,
        }
    }

    /// (vtable 索引, 是否带 hWndOrMon 前置参数)
    fn current_desktop_call(self) -> (usize, bool) {
        match self {
            Abi::Win10_1507 | Abi::Win10 | Abi::Win10_1607 | Abi::Win11_24H2 => (6, false),
            Abi::Server2022 | Abi::Win11_22000 => (6, true),
        }
    }

    fn switch_call(self) -> (usize, bool) {
        match self {
            Abi::Win10_1507 | Abi::Win10 | Abi::Win10_1607 | Abi::Win11_24H2 => (9, false),
            Abi::Server2022 | Abi::Win11_22000 => (9, true),
        }
    }

    fn create_call(self) -> (usize, bool) {
        match self {
            Abi::Win10_1507 | Abi::Win10 | Abi::Win10_1607 => (10, false),
            Abi::Server2022 | Abi::Win11_22000 => (10, true),
            Abi::Win11_24H2 => (11, false),
        }
    }

    fn remove_index(self) -> usize {
        match self {
            Abi::Win10_1507 | Abi::Win10 | Abi::Win10_1607 => 11,
            Abi::Server2022 | Abi::Win11_22000 => 12,
            Abi::Win11_24H2 => 13,
        }
    }

    /// 按系统 build 号给出候选探测顺序（探测无害：IID 不匹配只是返回失败）。
    /// 23H2 的 3085 更新虽仍是 22631，但接口已换成 24H2 变体，靠探测区分。
    fn candidates_for(build: u32) -> &'static [Abi] {
        const WIN10_1507: [Abi; 1] = [Abi::Win10_1507];
        const OLD_SERVER: [Abi; 3] = [Abi::Win10, Abi::Server2022, Abi::Win10_1607];
        const OLD_CLASSIC: [Abi; 2] = [Abi::Win10, Abi::Win10_1607];
        const WIN11_CLASSIC_FIRST: [Abi; 2] = [Abi::Win11_22000, Abi::Win11_24H2];
        const WIN11_24H2_FIRST: [Abi; 2] = [Abi::Win11_24H2, Abi::Win11_22000];
        match build {
            10240..=14392 => &WIN10_1507,
            14393..=16298 => &OLD_SERVER,
            16299..=21999 => &OLD_CLASSIC,
            22000..=26099 => &WIN11_CLASSIC_FIRST,
            _ => &WIN11_24H2_FIRST,
        }
    }
}

#[inline]
fn hr_name(hr: i32) -> String {
    format!("0x{hr:08X}")
}

unsafe fn slot(ptr: *mut c_void, index: usize) -> *const c_void {
    let vtable = *(ptr as *const *const *const c_void);
    *vtable.add(index)
}

unsafe fn fn_at<F>(ptr: *mut c_void, index: usize) -> F {
    let addr = slot(ptr, index);
    std::mem::transmute_copy::<*const c_void, F>(&addr)
}

unsafe fn release(ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    let f: ReleaseFn = fn_at(ptr, 2);
    f(ptr);
}

unsafe fn query_service(
    provider: *mut c_void,
    service: *const GUID,
    riid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    let f: HrFn4 = fn_at(provider, 3);
    f(
        provider,
        service as *mut c_void,
        riid as *mut c_void,
        out as *mut c_void,
    )
}

/// 枚举得到的桌面快照，持有 COM 接口引用，Drop 时统一释放。
pub struct DesktopList {
    array: *mut c_void,
    items: Vec<*mut c_void>,
    count: u32,
}

impl DesktopList {
    pub fn len(&self) -> usize {
        self.count as usize
    }

    pub fn guid(&self, index: usize) -> Result<GUID, String> {
        if index >= self.count as usize {
            return Err(format!("桌面编号 {} 超出范围", index + 1));
        }
        let mut id: GUID = unsafe { std::mem::zeroed() };
        let hr = unsafe { win32_virtual_desktop_get_id(self.items[index], &mut id) };
        if hr < 0 {
            return Err(format!("GetID 失败: {}", hr_name(hr)));
        }
        Ok(id)
    }

    fn item(&self, index: usize) -> Result<*mut c_void, String> {
        if index >= self.count as usize {
            return Err(format!("桌面编号 {} 超出范围", index + 1));
        }
        Ok(self.items[index])
    }
}

impl Drop for DesktopList {
    fn drop(&mut self) {
        unsafe {
            for p in self.items.drain(..) {
                release(p);
            }
            release(self.array);
        }
    }
}

unsafe fn win32_virtual_desktop_get_id(desk: *mut c_void, out: *mut GUID) -> i32 {
    let f: HrFn2 = fn_at(desk, 4);
    f(desk, out as *mut c_void)
}

struct Vdm {
    ptr: *mut c_void,
    abi: Abi,
}

impl Vdm {
    unsafe fn release(&mut self) {
        release(self.ptr);
        self.ptr = ptr::null_mut();
    }

    fn get_desktops(&self) -> Result<DesktopList, String> {
        let mut array: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            let f: HrFn2 = fn_at(self.ptr, 7);
            f(self.ptr, &mut array as *mut *mut c_void as *mut c_void)
        };
        if hr < 0 || array.is_null() {
            return Err(format!("GetDesktops 失败: {}", hr_name(hr)));
        }
        unsafe {
            let mut count = 0u32;
            let f: HrFn2 = fn_at(array, 3);
            let hr = f(array, &mut count as *mut u32 as *mut c_void);
            if hr < 0 {
                release(array);
                return Err(format!("IObjectArray::GetCount 失败: {}", hr_name(hr)));
            }
            let mut items = Vec::with_capacity(count as usize);
            for i in 0..count {
                let mut desk: *mut c_void = ptr::null_mut();
                let f: HrFn4 = fn_at(array, 4);
                let hr = f(
                    array,
                    i as usize as *mut c_void,
                    self.abi.desktop_iid() as *const GUID as *mut c_void,
                    &mut desk as *mut *mut c_void as *mut c_void,
                );
                if hr < 0 || desk.is_null() {
                    for p in items.drain(..) {
                        release(p);
                    }
                    release(array);
                    return Err(format!("IObjectArray::GetAt({i}) 失败: {}", hr_name(hr)));
                }
                items.push(desk);
            }
            Ok(DesktopList {
                array,
                items,
                count,
            })
        }
    }

    fn current_guid(&self) -> Result<GUID, String> {
        let mut desk: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            let (index, with_mon) = self.abi.current_desktop_call();
            if with_mon {
                let f: HrFn3 = fn_at(self.ptr, index);
                f(
                    self.ptr,
                    ptr::null_mut(),
                    &mut desk as *mut *mut c_void as *mut c_void,
                )
            } else {
                let f: HrFn2 = fn_at(self.ptr, index);
                f(self.ptr, &mut desk as *mut *mut c_void as *mut c_void)
            }
        };
        if hr < 0 || desk.is_null() {
            return Err(format!("GetCurrentDesktop 失败: {}", hr_name(hr)));
        }
        let mut id: GUID = unsafe { std::mem::zeroed() };
        let hr2 = unsafe { win32_virtual_desktop_get_id(desk, &mut id) };
        unsafe { release(desk) };
        if hr2 < 0 {
            return Err(format!("GetID 失败: {}", hr_name(hr2)));
        }
        Ok(id)
    }

    fn switch_to(&self, desk: *mut c_void) -> Result<(), String> {
        let hr = unsafe {
            let (index, with_mon) = self.abi.switch_call();
            if with_mon {
                let f: HrFn3 = fn_at(self.ptr, index);
                f(self.ptr, ptr::null_mut(), desk)
            } else {
                let f: HrFn2 = fn_at(self.ptr, index);
                f(self.ptr, desk)
            }
        };
        if hr < 0 {
            Err(format!("SwitchDesktop 失败: {}", hr_name(hr)))
        } else {
            Ok(())
        }
    }

    fn create_desktop(&self) -> Result<GUID, String> {
        let mut desk: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            let (index, with_mon) = self.abi.create_call();
            if with_mon {
                let f: HrFn3 = fn_at(self.ptr, index);
                f(
                    self.ptr,
                    ptr::null_mut(),
                    &mut desk as *mut *mut c_void as *mut c_void,
                )
            } else {
                let f: HrFn2 = fn_at(self.ptr, index);
                f(self.ptr, &mut desk as *mut *mut c_void as *mut c_void)
            }
        };
        if hr < 0 || desk.is_null() {
            return Err(format!("CreateDesktop 失败: {}", hr_name(hr)));
        }
        let mut id: GUID = unsafe { std::mem::zeroed() };
        let hr2 = unsafe { win32_virtual_desktop_get_id(desk, &mut id) };
        unsafe { release(desk) };
        if hr2 < 0 {
            return Err(format!("GetID 失败: {}", hr_name(hr2)));
        }
        Ok(id)
    }

    fn remove_desktop(&self, desk: *mut c_void, fallback: *mut c_void) -> Result<(), String> {
        let hr = unsafe {
            let f: HrFn3 = fn_at(self.ptr, self.abi.remove_index());
            f(self.ptr, desk, fallback)
        };
        if hr < 0 {
            Err(format!("RemoveDesktop 失败: {}", hr_name(hr)))
        } else {
            Ok(())
        }
    }
}

fn with_vdm<R>(f: impl FnOnce(&Vdm) -> Result<R, String>) -> Result<R, String> {
    // COM 已由专用套间线程初始化（见 run_in_apartment），
    // 这里不再做 CoInitializeEx/CoUninitialize，避免 STA 套间
    // 反复创建销毁造成切换请求竞态丢失。
    let result = (|| -> Result<R, String> {
        let mut shell = ptr::null_mut();
        let hr = unsafe {
            win32::CoCreateInstance(
                &CLSID_IMMERSIVE_SHELL,
                ptr::null(),
                win32::CLSCTX_LOCAL_SERVER as DWORD,
                &IID_ISERVICE_PROVIDER,
                &mut shell,
            )
        };
        if hr < 0 || shell.is_null() {
            return Err(format!("获取 ImmersiveShell 失败: {}", hr_name(hr)));
        }
        let mut vdm_ptr = ptr::null_mut();
        let mut abi = None;
        let build = win32::os_version().map(|(_, _, b)| b).unwrap_or(0);
        for candidate in Abi::candidates_for(build) {
            let hr = unsafe {
                query_service(
                    shell,
                    &SID_VIRTUAL_DESKTOP_MANAGER_INTERNAL,
                    candidate.internal_iid(),
                    &mut vdm_ptr,
                )
            };
            if hr >= 0 && !vdm_ptr.is_null() {
                abi = Some(*candidate);
                break;
            }
        }
        unsafe { release(shell) };
        let Some(abi) = abi else {
            return Err(
                "当前 Windows 版本的虚拟桌面内部接口尚未适配。已支持：Windows 10 全部版本（1507/1511/1607/1709-22H2，含 LTSC/LTSB）、Windows Server 2016/2019/2022、Windows 11 全部版本；Windows 7/8/8.1 使用软件模拟桌面"
                    .into(),
            );
        };
        let mut vdm = Vdm { ptr: vdm_ptr, abi };
        let r = f(&vdm);
        unsafe { vdm.release() };
        r
    })();
    result
}

// ---------------------------------------------------------------------------
// 专用 STA 套间线程
//
// 此前每次 vdesktop 调用都在调用线程上临时 CoInitializeEx(APARTMENTTHREADED)
// → 操作 → CoUninitialize → 线程随即退出。实测发现：密码对话框线程在
// PostQuitMessage 后队列残留 WM_QUIT，且线程在 SwitchDesktop 请求被 Shell
// 处理前就退出/销毁套间，切换会随机失效（表现为「密码正确却切不过去」）。
//
// 现在所有 COM 操作统一投递到一个长驻 STA 线程执行：线程常驻消息泵，
// 套间永不销毁，彻底消除线程生命周期与 Shell 异步处理之间的竞态。
// ---------------------------------------------------------------------------

type ApartmentJob = Box<dyn FnOnce() + Send>;
static APT_SENDER: OnceLock<mpsc::Sender<ApartmentJob>> = OnceLock::new();
static APT_THREAD_ID: OnceLock<u32> = OnceLock::new();

fn apartment_main(rx: mpsc::Receiver<ApartmentJob>) {
    unsafe {
        let hr = win32::CoInitializeEx(
            ptr::null(),
            win32::COINIT_APARTMENTTHREADED | win32::COINIT_DISABLE_OLE1DDE,
        );
        if hr < 0 {
            eprintln!("虚拟桌面套间线程初始化 COM 失败: {}", hr_name(hr));
        }
    }
    // 先登记线程 id 再进入消息循环：发送方见不到 id 时必然发生在
    // 登记之前，而登记先于第一次 try_recv，作业不会漏处理。
    let _ = APT_THREAD_ID.set(unsafe { win32::GetCurrentThreadId() });
    let mut msg: win32::MSG = unsafe { std::mem::zeroed() };
    loop {
        while let Ok(job) = rx.try_recv() {
            job();
        }
        let ret = unsafe { win32::GetMessageW(&mut msg, 0, 0, 0) };
        if ret <= 0 {
            break;
        }
        unsafe {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
    }
    unsafe { win32::CoUninitialize() };
}

fn start_apartment() -> mpsc::Sender<ApartmentJob> {
    let (tx, rx) = mpsc::channel::<ApartmentJob>();
    let spawned = std::thread::Builder::new()
        .name("multidesk-vdesktop-apt".into())
        .spawn(move || apartment_main(rx));
    if let Err(e) = spawned {
        eprintln!("虚拟桌面套间线程创建失败: {e}");
    }
    tx
}

/// 在专用 STA 套间线程上执行 COM 操作并同步等待结果。
fn run_in_apartment<R: Send + 'static>(
    f: impl FnOnce() -> Result<R, String> + Send + 'static,
) -> Result<R, String> {
    let tx = APT_SENDER.get_or_init(start_apartment);
    let (rtx, rrx) = mpsc::channel();
    let job: ApartmentJob = Box::new(move || {
        let r = f();
        let _ = rtx.send(r);
    });
    tx.send(job)
        .map_err(|_| "虚拟桌面套间线程已退出".to_string())?;
    // 唤醒消息循环（GetMessage 阻塞中）；id 未登记时套间线程尚未开始
    // 循环，首次 try_recv 必能取到该作业，不会丢失。
    if let Some(tid) = APT_THREAD_ID.get() {
        unsafe {
            win32::PostThreadMessageW(*tid, win32::WM_APP_JOB_WAKE, 0, 0);
        }
    }
    match rrx.recv_timeout(std::time::Duration::from_secs(15)) {
        Ok(r) => r,
        Err(_) => Err("虚拟桌面操作超时（Shell 无响应）".into()),
    }
}

// ---------------------------------------------------------------------------
// 后端分派
//
// Windows 10+（build ≥ 10240）走上面的原生 Shell COM 接口；
// Windows 7/8/8.1（build < 10240）系统没有虚拟桌面功能，走 sdesktop
// 的「窗口分组 + 隐藏/显示」软件模拟后端。对外函数签名完全一致，
// manager/settings 无需感知差异。
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Native,
    Software,
}

static BACKEND: OnceLock<Backend> = OnceLock::new();

fn backend() -> Backend {
    *BACKEND.get_or_init(|| {
        match win32::os_version() {
            // Win7/8/8.1（build 6000-9601 及更早）：无原生虚拟桌面
            Some((_, _, build)) if build < 10_240 => Backend::Software,
            // Win10/11：先探测原生接口是否可用（IID 未适配的版本探测必然失败）。
            // 探测失败时回退软件模拟后端，保证程序在任何版本上都能启动。
            _ => {
                if probe_native().is_ok() {
                    Backend::Native
                } else {
                    eprintln!("原生虚拟桌面接口不可用，回退软件模拟桌面");
                    Backend::Software
                }
            }
        }
    })
}

/// 一次性探测当前系统是否能绑定虚拟桌面内部接口（结果由 backend 缓存）。
fn probe_native() -> Result<(), String> {
    run_in_apartment(|| with_vdm(|_vdm| Ok(())))
}

/// 后端初始化：软件模式下确保状态文件存在（管理器启动时调用一次）。
pub fn backend_init() -> Result<(), String> {
    match backend() {
        Backend::Native => Ok(()),
        Backend::Software => crate::sdesktop::ensure_init(),
    }
}

/// 返回 (桌面 GUID 列表, 当前桌面 GUID)。
pub fn snapshot() -> Result<(Vec<GUID>, GUID), String> {
    match backend() {
        Backend::Software => return crate::sdesktop::snapshot(),
        Backend::Native => {}
    }
    run_in_apartment(|| {
        with_vdm(|vdm| {
            let list = vdm.get_desktops()?;
            let mut guids = Vec::with_capacity(list.len());
            for i in 0..list.len() {
                guids.push(list.guid(i)?);
            }
            let current = vdm.current_guid()?;
            Ok((guids, current))
        })
    })
}

pub fn switch_to(index: usize) -> Result<(), String> {
    if backend() == Backend::Software {
        return crate::sdesktop::switch_to(index);
    }
    run_in_apartment(move || {
        with_vdm(|vdm| {
            let list = vdm.get_desktops()?;
            let target_guid = list.guid(index)?;
            let desk = list.item(index)?;
            // SwitchDesktop 在部分场景会被 Shell 静默忽略，或落地后立刻被
            // 「弹窗销毁引发的前台重分配」拽回原桌面（典型场景：密码弹窗
            // 刚关闭、前台激活尚未稳定）。自适应重试：反复发起切换，并要求
            // 当前桌面连续稳定停留在目标上（800ms）才算成功——正常路径
            // 切换落地即完成视觉切换，等待只影响内部确认，体感更快。
            let start = std::time::Instant::now();
            loop {
                vdm.switch_to(desk)?;
                let mut stable = 0;
                for _ in 0..8 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if vdm.current_guid()? == target_guid {
                        stable += 1;
                    } else {
                        break;
                    }
                }
                if stable >= 8 {
                    return Ok(());
                }
                if start.elapsed() > std::time::Duration::from_millis(3500) {
                    return Err("桌面切换未生效（Shell 未响应切换请求）".into());
                }
            }
        })
    })
}

pub fn create_desktop() -> Result<GUID, String> {
    if backend() == Backend::Software {
        return crate::sdesktop::create_desktop();
    }
    run_in_apartment(|| with_vdm(|vdm| vdm.create_desktop()))
}

pub fn remove_desktop(index: usize) -> Result<(), String> {
    if backend() == Backend::Software {
        return crate::sdesktop::remove_desktop(index);
    }
    run_in_apartment(move || {
        with_vdm(|vdm| {
            let list = vdm.get_desktops()?;
            if list.len() <= 1 {
                return Err("至少需要保留一个虚拟桌面".into());
            }
            let desk = list.item(index)?;
            let fallback_index = if index == 0 { 1 } else { index - 1 };
            let fallback = list.item(fallback_index)?;
            vdm.remove_desktop(desk, fallback)
        })
    })
}

pub fn short_id(id: &GUID) -> String {
    format!("{:08X}", id.Data1)
}

/// 完整 GUID 文本键，用于把桌面密码稳定绑定到具体虚拟桌面（不受桌面顺序变化影响）。
pub fn guid_key(id: &GUID) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        id.Data1,
        id.Data2,
        id.Data3,
        id.Data4[0],
        id.Data4[1],
        id.Data4[2],
        id.Data4[3],
        id.Data4[4],
        id.Data4[5],
        id.Data4[6],
        id.Data4[7]
    )
}
