//! 最小 Win32 FFI 绑定（零外部依赖，仅面向 Windows x86_64 / x86）。
#![allow(
    non_camel_case_types,
    non_snake_case,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::ffi::{c_int, c_void};
use std::ptr;

pub type BOOL = c_int;
pub type DWORD = u32;
pub type WORD = u16;
pub type UINT = u32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type HANDLE = isize;
pub type HWND = isize;
pub type HDESK = isize;
pub type HHOOK = isize;
pub type HINSTANCE = isize;
pub type HMODULE = isize;
pub type HICON = isize;
pub type HCURSOR = isize;
pub type HBRUSH = isize;
pub type HFONT = isize;
pub type HDC = isize;
pub type HMENU = isize;
pub type LPCWSTR = *const u16;
pub type LPWSTR = *mut u16;
pub type WND_PROC = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;
pub type HOOK_PROC = unsafe extern "system" fn(c_int, WPARAM, LPARAM) -> LRESULT;

pub const TRUE: BOOL = 1;
pub const FALSE: BOOL = 0;
pub const INFINITE: DWORD = 0xFFFF_FFFF;

pub const ERROR_FILE_NOT_FOUND: DWORD = 2;
pub const ERROR_ALREADY_EXISTS: DWORD = 183;
pub const ERROR_PIPE_BUSY: DWORD = 231;
pub const ERROR_PIPE_NOT_CONNECTED: DWORD = 233;
pub const ERROR_NO_DATA: DWORD = 232;
pub const ERROR_BROKEN_PIPE: DWORD = 109;
pub const ERROR_PIPE_CONNECTED: DWORD = 535;
pub const ERROR_MORE_DATA: DWORD = 234;

pub const GENERIC_READ: DWORD = 0x8000_0000;
pub const GENERIC_WRITE: DWORD = 0x4000_0000;
pub const OPEN_EXISTING: DWORD = 3;
pub const CREATE_ALWAYS: DWORD = 2;
pub const FILE_ATTRIBUTE_NORMAL: DWORD = 0x0000_0080;
pub const FILE_FLAG_OVERLAPPED: DWORD = 0x4000_0000;
pub const PIPE_ACCESS_DUPLEX: DWORD = 0x0000_0003;
pub const PIPE_TYPE_MESSAGE: DWORD = 0x0000_0004;
pub const PIPE_READMODE_MESSAGE: DWORD = 0x0000_0002;
pub const PIPE_WAIT: DWORD = 0;
pub const PIPE_UNLIMITED_INSTANCES: DWORD = 255;
pub const PROCESS_QUERY_LIMITED_INFORMATION: DWORD = 0x0000_1000;
pub const PROCESS_TERMINATE: DWORD = 0x0000_0001;

pub const STARTF_USESHOWWINDOW: DWORD = 0x0000_0001;
pub const SW_HIDE: c_int = 0;
pub const SW_SHOWNORMAL: c_int = 1;
pub const SW_RESTORE: c_int = 9;
pub const SW_SHOW: c_int = 5;
pub const GWL_STYLE: c_int = -16;
pub const GWL_EXSTYLE: c_int = -20;
pub const GW_OWNER: UINT = 4;

pub const DESKTOP_READOBJECTS: DWORD = 0x0001;
pub const DESKTOP_CREATEWINDOW: DWORD = 0x0002;
pub const DESKTOP_CREATEMENU: DWORD = 0x0004;
pub const DESKTOP_HOOKCONTROL: DWORD = 0x0008;
pub const DESKTOP_ENUMERATE: DWORD = 0x0040;
pub const DESKTOP_WRITEOBJECTS: DWORD = 0x0080;
pub const DESKTOP_SWITCHDESKTOP: DWORD = 0x0100;
pub const DESKTOP_ALL_ACCESS: DWORD = 0x000F_01FF;
pub const DF_ALLOWOTHERACCOUNTHOOK: DWORD = 0x0001;
pub const UOI_NAME: c_int = 2;
pub const WAIT_OBJECT_0: DWORD = 0x0000_0000;
pub const WAIT_TIMEOUT: DWORD = 0x0000_0102;

pub const WH_KEYBOARD_LL: c_int = 13;
pub const HC_ACTION: c_int = 0;
pub const KF_REPEAT: DWORD = 0x4000_0000;
pub const KF_UP: DWORD = 0x8000_0000;

pub const WM_NULL: UINT = 0x0000;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_RBUTTONDOWN: UINT = 0x0204;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_COMMAND: UINT = 0x0111;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_KEYUP: UINT = 0x0101;
pub const WM_SYSKEYDOWN: UINT = 0x0104;
pub const WM_SYSKEYUP: UINT = 0x0105;
pub const WM_SETTEXT: UINT = 0x000C;
pub const WM_GETTEXT: UINT = 0x000D;
pub const WM_GETTEXTLENGTH: UINT = 0x000E;
pub const WM_SETFONT: UINT = 0x0030;
pub const WM_CTLCOLORBTN: UINT = 0x0135;
pub const WM_CTLCOLORSTATIC: UINT = 0x0138;
pub const SPI_GETNONCLIENTMETRICS: UINT = 0x0029;
pub const WHITE_BRUSH: c_int = 0;
pub const TRANSPARENT: c_int = 1;
pub const FW_NORMAL: c_int = 400;
pub const DEFAULT_GUI_FONT: c_int = 17;
pub const WM_APP: UINT = 0x8000;
pub const WM_APP_TRAY: UINT = WM_APP + 0x10;
pub const WM_APP_KEY: UINT = WM_APP + 2;
pub const WM_APP_CAPTURE: UINT = WM_APP + 3;
/// 唤醒 vdesktop 专用 STA 套间线程处理新作业。
pub const WM_APP_JOB_WAKE: UINT = WM_APP + 4;

pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;

pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_INSERT: u32 = 0x2D;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
pub const VK_APPS: u32 = 0x5D;
pub const VK_LSHIFT: u32 = 0xA0;
pub const VK_RSHIFT: u32 = 0xA1;
pub const VK_LCONTROL: u32 = 0xA2;
pub const VK_RCONTROL: u32 = 0xA3;
pub const VK_LMENU: u32 = 0xA4;
pub const VK_RMENU: u32 = 0xA5;

pub const WS_OVERLAPPED: DWORD = 0x0000_0000;
pub const WS_POPUP: DWORD = 0x8000_0000;
pub const WS_VISIBLE: DWORD = 0x1000_0000;
pub const WS_CAPTION: DWORD = 0x00C0_0000;
pub const WS_SYSMENU: DWORD = 0x0008_0000;
pub const WS_THICKFRAME: DWORD = 0x0004_0000;
pub const WS_MINIMIZEBOX: DWORD = 0x0002_0000;
pub const WS_MAXIMIZEBOX: DWORD = 0x0001_0000;
pub const WS_BORDER: DWORD = 0x0080_0000;
pub const WS_CHILD: DWORD = 0x4000_0000;
pub const WS_TABSTOP: DWORD = 0x0001_0000;
pub const WS_VSCROLL: DWORD = 0x0020_0000;
pub const WS_OVERLAPPEDWINDOW: DWORD =
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
pub const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
pub const WS_EX_TOPMOST: DWORD = 0x0000_0008;
pub const CW_USEDEFAULT: c_int = i32::MIN;

pub const BS_PUSHBUTTON: DWORD = 0x0000_0000;
pub const BS_DEFPUSHBUTTON: DWORD = 0x0000_0001;
pub const BS_AUTOCHECKBOX: DWORD = 0x0000_0003;
pub const BM_GETCHECK: u32 = 0x00F0;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const BST_CHECKED: usize = 1;
pub const BST_UNCHECKED: usize = 0;
pub const LBS_NOTIFY: DWORD = 0x0000_0001;
pub const LBS_SORT: DWORD = 0x0000_0002;
pub const ES_AUTOHSCROLL: DWORD = 0x0000_0080;
pub const ES_PASSWORD: DWORD = 0x0000_0020;
pub const EN_CHANGE: usize = 0x0300;
pub const IDOK: usize = 1;
pub const IDCANCEL: usize = 2;
pub const SS_LEFT: DWORD = 0x0000_0000;
pub const SM_CXSCREEN: c_int = 0;
pub const SM_CYSCREEN: c_int = 1;
pub const MF_STRING: UINT = 0x0000_0000;
pub const MF_SEPARATOR: UINT = 0x0000_0800;
pub const MF_CHECKED: UINT = 0x0000_0008;
pub const TPM_LEFTALIGN: UINT = 0x0000_0000;
pub const TPM_RETURNCMD: UINT = 0x0000_0100;
pub const TPM_RIGHTBUTTON: UINT = 0x0000_0002;

pub const NIM_ADD: DWORD = 0;
pub const NIM_MODIFY: DWORD = 1;
pub const NIM_DELETE: DWORD = 2;
pub const NIF_MESSAGE: UINT = 0x0000_0001;
pub const NIF_ICON: UINT = 0x0000_0002;
pub const NIF_TIP: UINT = 0x0000_0004;
pub const IDI_APPLICATION: usize = 32512;
/// 嵌入 PE 资源的主程序图标（RT_GROUP_ICON id=1）
pub const IDI_MULTIDESK: usize = 1;
/// 嵌入 PE 资源的托盘运行图标（RT_GROUP_ICON id=2，带运行中状态点）
pub const IDI_MULTIDESK_TRAY: usize = 2;
pub const IDC_ARROW: usize = 32512;
pub const WM_SETICON: UINT = 0x0080;
pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;
pub const MB_ICONINFORMATION: UINT = 0x0000_0040;
pub const MB_ICONERROR: UINT = 0x0000_0010;
pub const MB_OK: UINT = 0x0000_0000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LOGFONTW {
    pub lfHeight: c_int,
    pub lfWidth: c_int,
    pub lfEscapement: c_int,
    pub lfOrientation: c_int,
    pub lfWeight: c_int,
    pub lfItalic: u8,
    pub lfUnderline: u8,
    pub lfStrikeOut: u8,
    pub lfCharSet: u8,
    pub lfOutPrecision: u8,
    pub lfClipPrecision: u8,
    pub lfQuality: u8,
    pub lfPitchAndFamily: u8,
    pub lfFaceName: [u16; 32],
}

impl Default for LOGFONTW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
pub struct NONCLIENTMETRICSW {
    pub cbSize: UINT,
    pub iBorderWidth: c_int,
    pub iScrollWidth: c_int,
    pub iScrollHeight: c_int,
    pub iCaptionWidth: c_int,
    pub iCaptionHeight: c_int,
    pub lfCaptionFont: LOGFONTW,
    pub iSmCaptionWidth: c_int,
    pub iSmCaptionHeight: c_int,
    pub lfSmCaptionFont: LOGFONTW,
    pub iMenuWidth: c_int,
    pub iMenuHeight: c_int,
    pub lfMenuFont: LOGFONTW,
    pub lfStatusFont: LOGFONTW,
    pub lfMessageFont: LOGFONTW,
}

impl Default for NONCLIENTMETRICSW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DATA_BLOB {
    pub cbData: DWORD,
    pub pbData: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
    pub lPrivate: DWORD,
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: UINT,
    pub lpfnWndProc: WND_PROC,
    pub cbClsExtra: c_int,
    pub cbWndExtra: c_int,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: LPCWSTR,
    pub lpszClassName: LPCWSTR,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SECURITY_ATTRIBUTES {
    pub nLength: DWORD,
    pub lpSecurityDescriptor: HANDLE,
    pub bInheritHandle: BOOL,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct STARTUPINFOW {
    pub cb: DWORD,
    pub lpReserved: LPWSTR,
    pub lpDesktop: LPWSTR,
    pub lpTitle: LPWSTR,
    pub dwX: DWORD,
    pub dwY: DWORD,
    pub dwXSize: DWORD,
    pub dwYSize: DWORD,
    pub dwXCountChars: DWORD,
    pub dwYCountChars: DWORD,
    pub dwFillAttribute: DWORD,
    pub dwFlags: DWORD,
    pub wShowWindow: WORD,
    pub cbReserved2: WORD,
    pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE,
    pub hStdOutput: HANDLE,
    pub hStdError: HANDLE,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PROCESS_INFORMATION {
    pub hProcess: HANDLE,
    pub hThread: HANDLE,
    pub dwProcessId: DWORD,
    pub dwThreadId: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: DWORD,
    pub scanCode: DWORD,
    pub flags: DWORD,
    pub time: DWORD,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct GUID {
    pub Data1: u32,
    pub Data2: u16,
    pub Data3: u16,
    pub Data4: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NOTIFYICONDATAW {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub uFlags: UINT,
    pub uCallbackMessage: UINT,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: DWORD,
    pub dwStateMask: DWORD,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: UINT,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: DWORD,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

impl Default for NOTIFYICONDATAW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLastError() -> DWORD;
    pub fn SetLastError(dwErrorCode: DWORD);
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: DWORD) -> DWORD;
    pub fn TerminateProcess(hProcess: HANDLE, uExitCode: UINT) -> BOOL;
    pub fn GetExitCodeProcess(hProcess: HANDLE, lpExitCode: *mut DWORD) -> BOOL;
    pub fn OpenProcess(dwDesiredAccess: DWORD, bInheritHandle: BOOL, dwProcessId: DWORD) -> HANDLE;
    pub fn GetCurrentProcessId() -> DWORD;
    pub fn GetCurrentThreadId() -> DWORD;
    pub fn PostThreadMessageW(idThread: DWORD, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn ProcessIdToSessionId(dwProcessId: DWORD, pSessionId: *mut DWORD) -> BOOL;
    pub fn LocalFree(hMem: HANDLE) -> HANDLE;
    pub fn FreeConsole() -> BOOL;
    pub fn GetModuleHandleW(lpModuleName: LPCWSTR) -> HMODULE;
    pub fn GetCommandLineW() -> LPWSTR;
    pub fn GetTickCount64() -> u64;
    pub fn CreateProcessW(
        lpApplicationName: LPCWSTR,
        lpCommandLine: LPWSTR,
        lpProcessAttributes: *const SECURITY_ATTRIBUTES,
        lpThreadAttributes: *const SECURITY_ATTRIBUTES,
        bInheritHandles: BOOL,
        dwCreationFlags: DWORD,
        lpEnvironment: *const c_void,
        lpCurrentDirectory: LPCWSTR,
        lpStartupInfo: *const STARTUPINFOW,
        lpProcessInformation: *mut PROCESS_INFORMATION,
    ) -> BOOL;
    pub fn CreateNamedPipeW(
        lpName: LPCWSTR,
        dwOpenMode: DWORD,
        dwPipeMode: DWORD,
        nMaxInstances: DWORD,
        nOutBufferSize: DWORD,
        nInBufferSize: DWORD,
        nDefaultTimeOut: DWORD,
        lpSecurityAttributes: *const SECURITY_ATTRIBUTES,
    ) -> HANDLE;
    pub fn ConnectNamedPipe(hNamedPipe: HANDLE, lpOverlapped: *const c_void) -> BOOL;
    pub fn DisconnectNamedPipe(hNamedPipe: HANDLE) -> BOOL;
    pub fn CreateFileW(
        lpFileName: LPCWSTR,
        dwDesiredAccess: DWORD,
        dwShareMode: DWORD,
        lpSecurityAttributes: *const SECURITY_ATTRIBUTES,
        dwCreationDisposition: DWORD,
        dwFlagsAndAttributes: DWORD,
        hTemplateFile: HANDLE,
    ) -> HANDLE;
    pub fn ReadFile(
        hFile: HANDLE,
        lpBuffer: *mut c_void,
        nNumberOfBytesToRead: DWORD,
        lpNumberOfBytesRead: *mut DWORD,
        lpOverlapped: *const c_void,
    ) -> BOOL;
    pub fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const c_void,
        nNumberOfBytesToWrite: DWORD,
        lpNumberOfBytesWritten: *mut DWORD,
        lpOverlapped: *const c_void,
    ) -> BOOL;
    pub fn FlushFileBuffers(hFile: HANDLE) -> BOOL;
    pub fn CreateMutexW(
        lpMutexAttributes: *const SECURITY_ATTRIBUTES,
        bInitialOwner: BOOL,
        lpName: LPCWSTR,
    ) -> HANDLE;
    pub fn WaitNamedPipeW(lpNamedPipeName: LPCWSTR, nTimeOut: DWORD) -> BOOL;
    pub fn LoadLibraryW(lpLibFileName: LPCWSTR) -> HMODULE;
    pub fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> WORD;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: LPCWSTR,
        lpWindowName: LPCWSTR,
        dwStyle: DWORD,
        x: c_int,
        y: c_int,
        nWidth: c_int,
        nHeight: c_int,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *const c_void,
    ) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn AdjustWindowRect(lpRect: *mut RECT, dwStyle: DWORD, bMenu: BOOL) -> BOOL;
    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
    ) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn PostQuitMessage(nExitCode: c_int);
    pub fn SetWindowsHookExW(
        idHook: c_int,
        lpfn: HOOK_PROC,
        hmod: HINSTANCE,
        dwThreadId: DWORD,
    ) -> HHOOK;
    pub fn UnhookWindowsHookEx(hhk: HHOOK) -> BOOL;
    pub fn CallNextHookEx(hhk: HHOOK, nCode: c_int, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn CreateDesktopW(
        lpszDesktop: LPCWSTR,
        lpszDevice: LPCWSTR,
        pDevmode: *const c_void,
        dwFlags: DWORD,
        dwDesiredAccess: DWORD,
        lpsa: *const SECURITY_ATTRIBUTES,
    ) -> HDESK;
    pub fn OpenDesktopW(
        lpszDesktop: LPCWSTR,
        dwFlags: DWORD,
        fInherit: BOOL,
        dwDesiredAccess: DWORD,
    ) -> HDESK;
    pub fn SwitchDesktop(hDesktop: HDESK) -> BOOL;
    pub fn CloseDesktop(hDesktop: HDESK) -> BOOL;
    pub fn OpenInputDesktop(dwFlags: DWORD, fInherit: BOOL, dwDesiredAccess: DWORD) -> HDESK;
    pub fn GetThreadDesktop(dwThreadId: DWORD) -> HDESK;
    pub fn SetThreadDesktop(hDesktop: HDESK) -> BOOL;
    pub fn GetProcessWindowStation() -> HANDLE;
    pub fn GetUserObjectInformationW(
        hObj: HANDLE,
        nIndex: c_int,
        pvInfo: *mut c_void,
        nLength: DWORD,
        lpnLengthNeeded: *mut DWORD,
    ) -> BOOL;
    pub fn LoadIconW(hInstance: HINSTANCE, lpIconName: LPCWSTR) -> HICON;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: LPCWSTR) -> HCURSOR;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: UINT, uIDNewItem: usize, lpNewItem: LPCWSTR) -> BOOL;
    pub fn TrackPopupMenu(
        hMenu: HMENU,
        uFlags: UINT,
        x: c_int,
        y: c_int,
        nReserved: c_int,
        hWnd: HWND,
        prcRect: *const c_void,
    ) -> BOOL;
    pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn GetAsyncKeyState(vKey: c_int) -> i16;
    pub fn GetSystemMetrics(nIndex: c_int) -> c_int;
    pub fn EnableWindow(hWnd: HWND, bEnable: BOOL) -> BOOL;
    pub fn MessageBoxW(hWnd: HWND, lpText: LPCWSTR, lpCaption: LPCWSTR, uType: UINT) -> c_int;
    pub fn SetWindowTextW(hWnd: HWND, lpString: LPCWSTR) -> BOOL;
    pub fn GetWindowTextW(hWnd: HWND, lpString: LPWSTR, nMaxCount: c_int) -> c_int;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> c_int;
    pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn SetFocus(hWnd: HWND) -> HWND;
    pub fn GetDlgCtrlID(hWnd: HWND) -> c_int;
    pub fn GetDlgItem(hDlg: HWND, nIDDlgItem: c_int) -> HWND;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: c_int) -> BOOL;
    pub fn IsWindow(hWnd: HWND) -> BOOL;
    pub fn FindWindowW(lpClassName: LPCWSTR, lpWindowName: LPCWSTR) -> HWND;
    pub fn IsWindowVisible(hWnd: HWND) -> BOOL;
    pub fn GetWindowLongW(hWnd: HWND, nIndex: c_int) -> c_int;
    pub fn GetClassNameW(hWnd: HWND, lpClassName: LPWSTR, nMaxCount: c_int) -> c_int;
    pub fn GetWindow(hWnd: HWND, nCmd: UINT) -> HWND;
    pub fn EnumWindows(
        lpEnumFunc: Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>,
        lParam: LPARAM,
    ) -> BOOL;
    pub fn GetDesktopWindow() -> HWND;
    pub fn SystemParametersInfoW(
        uiAction: UINT,
        uiParam: UINT,
        pvParam: *mut c_void,
        fWinIni: UINT,
    ) -> BOOL;
    pub fn CreateFontIndirectW(lplf: *const LOGFONTW) -> HFONT;
    pub fn SetBkMode(hdc: HDC, iBkMode: c_int) -> c_int;
    pub fn SendMessageTimeoutW(
        hwnd: HWND,
        msg: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
        flags: UINT,
        timeout: UINT,
        result: *mut usize,
    ) -> usize;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn GetStockObject(fnObject: c_int) -> HANDLE;
    pub fn DeleteObject(hObject: HANDLE) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
}

pub type HIMC = isize;

pub const SMTO_ABORTIFHUNG: UINT = 0x0002;

/// imm32.dll 动态加载的 ImmAssociateContextEx（GNU 工具链无 imm32 导入库）。
type ImmAssociateContextExFn = unsafe extern "system" fn(HWND, HIMC, DWORD) -> BOOL;

/// imm32.dll 动态加载的 ImmDisableIME（GNU 工具链无 imm32 导入库）。
type ImmDisableIMEFn = unsafe extern "system" fn(DWORD) -> BOOL;

/// 进程启动时禁用输入法。本机部分输入法（搜狗 tsbx、微信 WeType）的 TSF
/// 跨进程同步调用会在创建窗口的线程上偶发死锁；MultiDeck 全部界面均为
/// 密码框/热键捕获，无需输入法。idThread=-1 表示进程内所有线程。
/// 必须在创建任何窗口之前调用。
pub fn imm_disable_ime_process() {
    let f = unsafe {
        let lib = LoadLibraryW(utf16("imm32.dll").as_ptr());
        if lib == 0 {
            return;
        }
        let p = GetProcAddress(lib, b"ImmDisableIME\0".as_ptr());
        if p.is_null() {
            return;
        }
        std::mem::transmute::<*mut c_void, ImmDisableIMEFn>(p)
    };
    unsafe { f(u32::MAX) };
}

/// 将窗口与输入法上下文解绑（hIMC=NULL），用于密码框禁用 IME，
/// 避免 TSF/IME 跨进程同步调用在主线程死锁（如微信输入法 WeType）。
pub fn imm_detach_ime(hwnd: HWND) {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<ImmAssociateContextExFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| unsafe {
        let lib = LoadLibraryW(utf16("imm32.dll").as_ptr());
        if lib == 0 {
            return None;
        }
        let p = GetProcAddress(lib, b"ImmAssociateContextEx\0".as_ptr());
        if p.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut c_void, ImmAssociateContextExFn>(
            p,
        ))
    });
    if hwnd == 0 {
        return;
    }
    if let Some(f) = f {
        unsafe { f(hwnd, 0, 0) };
    }
}

/// 系统版本 (major, minor, build)。RtlGetVersion 不受应用程序 manifest
/// 兼容性声明影响，Win7+ 均可用；ntdll 加载失败时返回 None。
pub fn os_version() -> Option<(u32, u32, u32)> {
    #[repr(C)]
    struct OSVERSIONINFOW {
        dwOSVersionInfoSize: u32,
        dwMajorVersion: u32,
        dwMinorVersion: u32,
        dwBuildNumber: u32,
        dwPlatformId: u32,
        szCSDVersion: [u16; 128],
    }
    type RtlGetVersionFn = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
    use std::sync::OnceLock;
    static FN: OnceLock<Option<RtlGetVersionFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| unsafe {
        let lib = LoadLibraryW(utf16("ntdll.dll").as_ptr());
        if lib == 0 {
            return None;
        }
        let p = GetProcAddress(lib, b"RtlGetVersion\0".as_ptr());
        if p.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut c_void, RtlGetVersionFn>(p))
    });
    let f = f?;
    let mut vi = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        dwMajorVersion: 0,
        dwMinorVersion: 0,
        dwBuildNumber: 0,
        dwPlatformId: 0,
        szCSDVersion: [0; 128],
    };
    if unsafe { f(&mut vi) } != 0 {
        return None;
    }
    Some((vi.dwMajorVersion, vi.dwMinorVersion, vi.dwBuildNumber))
}

pub const COINIT_APARTMENTTHREADED: DWORD = 0x0000_0002;
pub const COINIT_DISABLE_OLE1DDE: DWORD = 0x0000_0004;
pub const CLSCTX_LOCAL_SERVER: DWORD = 0x0000_0004;

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(pvReserved: *const c_void, dwCoInit: DWORD) -> i32;
    pub fn CoUninitialize();
    pub fn CoCreateGuid(pguid: *mut GUID) -> i32;
    pub fn CoCreateInstance(
        rclsid: *const GUID,
        pUnkOuter: *const c_void,
        dwClsContext: DWORD,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[inline]
pub fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
pub fn last_error() -> DWORD {
    unsafe { GetLastError() }
}

/// 将指向 NUL 结尾 UTF-16 字符串的指针拷贝为 Rust String。
pub unsafe fn string_from_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// 加载当前可执行文件内嵌的图标；资源缺失时回退到系统默认应用图标。
///
/// 通过 LoadIconW 加载的图标为系统共享资源，调用方不需要 DestroyIcon。
pub unsafe fn load_app_icon(id: usize) -> HICON {
    let hinstance = GetModuleHandleW(ptr::null());
    let icon = LoadIconW(hinstance, make_intresource(id));
    if icon != 0 {
        icon
    } else {
        LoadIconW(0, make_intresource(IDI_APPLICATION))
    }
}

/// 创建系统标准界面字体（如 Microsoft YaHei UI 9pt 常规），
/// 避免 Win32 控件在未设置字体时回退到粗重的默认 SYSTEM_FONT。
/// 调用方负责在窗口销毁后调用 DeleteObject 释放。
pub unsafe fn create_ui_font() -> HFONT {
    let mut ncm = NONCLIENTMETRICSW {
        cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    if SystemParametersInfoW(
        SPI_GETNONCLIENTMETRICS,
        ncm.cbSize,
        &mut ncm as *mut _ as *mut c_void,
        0,
    ) == 0
    {
        return GetStockObject(DEFAULT_GUI_FONT) as HFONT;
    }
    let mut lf = ncm.lfMessageFont;
    lf.lfWeight = FW_NORMAL;
    lf.lfItalic = 0;
    lf.lfUnderline = 0;
    lf.lfStrikeOut = 0;

    let font = CreateFontIndirectW(&lf);
    if font != 0 {
        font
    } else {
        GetStockObject(DEFAULT_GUI_FONT) as HFONT
    }
}

/// 从 WM_GETTEXT 结果读取窗口文本。
pub unsafe fn window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as c_int);
    string_from_wide(buf.as_ptr())
}

#[inline]
pub fn make_intresource(id: usize) -> LPCWSTR {
    id as LPCWSTR
}

#[inline]
pub fn invalid_handle() -> HANDLE {
    -1isize
}

#[inline]
pub fn null_ptr() -> *const c_void {
    ptr::null()
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn passthrough_hook(
        n_code: c_int,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        CallNextHookEx(0, n_code, wparam, lparam)
    }

    #[test]
    fn desktop_create_open_close() {
        let name = utf16(&format!("MD_SelfTest_{}", unsafe { GetCurrentProcessId() }));
        let mut h = unsafe {
            CreateDesktopW(
                name.as_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                DESKTOP_ALL_ACCESS,
                ptr::null(),
            )
        };
        if h == 0 {
            h = unsafe { OpenDesktopW(name.as_ptr(), 0, FALSE, DESKTOP_ALL_ACCESS) };
        }
        assert_ne!(h, 0, "CreateDesktopW/OpenDesktopW 失败: {}", last_error());
        let h2 = unsafe { OpenDesktopW(name.as_ptr(), 0, FALSE, DESKTOP_ALL_ACCESS) };
        assert_ne!(h2, 0, "OpenDesktopW 失败: {}", last_error());
        unsafe {
            CloseDesktop(h2);
            CloseDesktop(h);
        }
    }

    #[test]
    fn input_desktop_and_low_level_hook_available() {
        let hd = unsafe { OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS) };
        assert_ne!(hd, 0, "OpenInputDesktop 失败: {}", last_error());
        unsafe { CloseDesktop(hd) };

        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                passthrough_hook,
                GetModuleHandleW(ptr::null()),
                0,
            )
        };
        assert_ne!(
            hook,
            0,
            "SetWindowsHookExW(WH_KEYBOARD_LL) 失败: {}",
            last_error()
        );
        unsafe { UnhookWindowsHookEx(hook) };
    }
}
