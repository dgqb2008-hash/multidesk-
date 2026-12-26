<div align="center">

<img src="docs/images/icon.png" width="96" alt="MultiDesk 图标"/>

# MultiDesk

**Windows 全版本多桌面管理器** · 快捷键毫秒级切换 · 桌面加密 · 托盘常驻

原生 Rust 实现，无任何第三方运行时依赖，单文件 exe 仅 ~1 MB。

</div>

---

## 目录

- [功能特性](#功能特性)
- [界面预览](#界面预览)
- [系统兼容性](#系统兼容性)
- [下载与安装](#下载与安装)
- [快速上手](#快速上手)
- [功能详解](#功能详解)
- [命令行接口](#命令行接口)
- [配置文件](#配置文件)
- [工作原理](#工作原理)
- [已知限制](#已知限制)
- [从源码构建](#从源码构建)
- [项目结构](#项目结构)
- [作者与贡献](#作者与贡献)

---

## 功能特性

| 功能 | 说明 |
|------|------|
| 🖥️ **原生虚拟桌面** | 基于 Windows 10/11 系统自带的 Task View 虚拟桌面接口，与系统「任务视图」（`Win+Tab`）完全互通 |
| ⌨️ **自由热键** | 每个桌面可绑定独立热键（`Alt+1`、`Ctrl+Shift+D` 等任意组合），毫秒级全局切换 |
| 🔐 **桌面加密** | 给任意桌面设置密码，切换到该桌面时必须输入密码验证，密码错误 3 次自动取消切换 |
| 🖱️ **托盘常驻** | 右下角托盘图标右键即可切换桌面、新建桌面、打开设置；所有桌面共享同一任务栏与托盘 |
| 🗂️ **可视化管理** | 图形界面新建 / 删除桌面、改绑快捷键、开关托盘图标，即时生效 |
| 🧰 **命令行接口** | `multidesk.exe switch 2` 等 9 个子命令，方便脚本与自动化调用 |
| 💾 **零依赖部署** | 纯 Win32 API + Rust 标准库实现，无需安装 .NET / VC 运行库，复制单个 exe 即可使用 |
| 🪟 **Win7/8 兼容** | 在没有虚拟桌面功能的 Windows 7/8/8.1 上自动启用软件模拟桌面（窗口分组 + 隐藏/显示） |

## 界面预览

| 快捷键设置窗口 | 托盘右键菜单 |
|:---:|:---:|
| ![快捷键设置窗口](docs/images/settings.png) | ![托盘菜单](docs/images/tray-menu.png) |

## 系统兼容性

| 系统 | 版本 | 桌面实现方式 |
|------|------|--------------|
| Windows 11 | 21H2 (22000) ～ 25H2 (26100) 全部版本 | ✅ 原生虚拟桌面 |
| Windows 10 | 1507 (10240) / 1511 (10586) / 1607 (14393) / 1709～22H2 (16299～19045) 全部版本 | ✅ 原生虚拟桌面 |
| Windows Server | 2016 / 2019 / 2022 | ✅ 原生虚拟桌面 |
| Windows 7 / 8 / 8.1 | 全部版本 | 🧪 软件模拟桌面 |

> **说明**：`IVirtualDesktopManagerInternal` 是系统未公开的 COM 接口，其 GUID 与函数表随 Windows
> 版本变化。MultiDesk 内置了 **6 套 ABI 变体**，启动时按系统版本自动探测绑定；遇到未适配的新版本
> 会自动回退到软件模拟模式，保证程序始终可用。

## 下载与安装

**方式一：下载可执行文件（推荐普通用户）**

1. 前往 [Releases](../../releases) 页面下载最新的 `multidesk.exe`；
2. 放到任意目录（建议非系统盘，如 `D:\Tools\`）；
3. 双击运行——程序常驻托盘，无主窗口。

**方式二：从源码构建**

```bash
git clone https://github.com/<你的用户名>/MultiDesk.git
cd MultiDesk
cargo build --release
# 产物位于 target/release/multidesk.exe
```

> 需要 Rust 1.75+ 工具链（见 `rust-toolchain.toml`），仅在 Windows 上可编译。

## 快速上手

1. **启动**：双击 `multidesk.exe`，任务栏右下角出现托盘图标 🖥️；
2. **切换桌面**：按默认热键 `Alt+1` / `Alt+2` / `Alt+3`，或右键托盘图标选择桌面；
3. **新建桌面**：热键 `Alt+N`，或在设置窗口点击「新建桌面」；
4. **改快捷键**：热键 `Alt+0` 打开「快捷键设置」窗口，选中项目 →「修改快捷键」→ 按下新组合键；
5. **加密桌面**：设置窗口中选中某个桌面 → 点击「加密桌面」→ 设置密码。之后切换到该桌面需要输入密码；
6. **退出**：托盘图标右键 →「退出 MultiDesk」。

> 配置文件 `config.toml` 自动生成在 exe 同目录，删除它即可完全重置。

## 功能详解

### 1. 桌面切换

三种方式任选：

- **全局热键**：`Alt+1/2/3` 直达对应桌面，`Alt+Right` / `Alt+Left` 循环切换。热键通过低层键盘钩子实现，无窗口焦点限制，任何场景下均可触发；
- **托盘菜单**：右键托盘图标，菜单实时显示所有桌面、当前桌面（✓）与各自的热键：

  ![托盘菜单](docs/images/tray-menu.png)

- **命令行**：`multidesk.exe switch 2` / `next` / `prev`。

所有桌面共享系统任务栏与通知区域——切换桌面后托盘图标、任务栏按钮**始终可见**，不会像第三方「分身桌面」软件那样切换后托盘消失。

### 2. 新建 / 删除桌面

设置窗口中点击「**新建桌面**」（或热键 `Alt+N`），弹出选项：

![新建桌面弹窗](docs/images/dialog-new-desktop.png)

- 直接点「**创建**」→ 新建普通桌面（新建后**停留在当前桌面**，不会跳到新桌面）；
- 勾选「**加密新桌面**」并输入两次密码 → 新建加密桌面；
- 点「**取消**」→ 不创建任何桌面。

「**删除选中桌面**」用于删除列表中选中的桌面；托盘菜单的快捷键 `Alt+W` 关闭当前桌面。删除加密桌面时其密码配置同步清除。

### 3. 快捷键设置

热键 `Alt+0`（或托盘菜单「快捷键设置...」）打开管理窗口：

![快捷键设置窗口](docs/images/settings.png)

- 列表中每个条目显示「名称 → 当前热键」；
- 选中条目后点「**修改快捷键**」进入捕获模式，按下任意组合键即完成绑定；冲突时自动提示并拒绝；
- 「**显示托盘图标**」复选框可随时开关托盘；
- 底部按钮从左到右：修改快捷键 / 新建桌面 / 删除选中桌面 / 重载 / 加密桌面（动态：选中已加密桌面时自动变为「取消加密」，未选中时置灰）；
- 窗口为固定尺寸（470×470），不支持拖拽缩放。

### 4. 桌面加密 🔐

**设置密码**：设置窗口选中未加密桌面 →「加密桌面」→ 输入两次密码：

![设置桌面密码](docs/images/dialog-encrypt.png)

**切换验证**：切换到加密桌面时弹出验证框，输入正确密码后完成切换：

![输入桌面密码](docs/images/dialog-verify.png)

- 密码输错会提示重试，**连续 3 次错误**自动取消本次切换；
- 点「取消」直接留在当前桌面；
- 「取消加密」需要输入一次该桌面的现有密码确认身份。

**安全机制**：

- 密码使用 Windows **DPAPI**（`CryptProtectData`）加密后存入 `config.toml`，仅当前系统当前用户可解密，配置文件中不存在明文；
- 密码以「桌面 GUID」为键存储——桌面在任务视图中的排序变化不影响密码绑定；
- 加密桌面阻止的是**同一物理机上的随手切换**（家人、同事借用电脑等场景），不是针对恶意攻击者的安全边界。

### 5. 托盘与后台

- 托盘图标左键 / 右键均可弹出菜单；
- 程序内置**看门狗线程**：主线程一旦卡死会自动记录日志到 exe 目录的 `multidesk-hang.log`，方便排查；
- 针对输入法（TSF）跨进程死锁做了专项防御（进程级禁用 IME + 密码框防死锁），托盘与热键不会因输入法交互而冻结。

## 命令行接口

```text
multidesk.exe                 启动 Manager（后台驻留；已在运行则打印状态）
multidesk.exe list            查看虚拟桌面与热键
multidesk.exe switch <n>      切换到桌面 n
multidesk.exe next / prev     切换到下 / 上一个桌面
multidesk.exe add             新建桌面（弹出加密选项）
multidesk.exe remove [n]      关闭桌面 n（默认当前桌面）
multidesk.exe settings        打开快捷键设置窗口
multidesk.exe reload          重新加载 config.toml
multidesk.exe exit            退出 MultiDesk
multidesk.exe --foreground    前台启动（保留控制台输出，便于调试）
```

示例：

```text
C:\> multidesk.exe list
当前虚拟桌面: 桌面 1 (20FA5510)
虚拟桌面总数: 3
桌面列表:
  1 *: 20FA5510  热键=Alt+1
  2: B52D5454  热键=Alt+2
  3: 0C6EDE10  热键=Alt+3
```

## 配置文件

程序首次运行自动生成 `config.toml`（完整示例见 [`config.example.toml`](config.example.toml)）：

```toml
[general]
desktop_count = 3        # 桌面编号数量（与系统实际桌面数自动同步）
show_tray_icon = true    # 是否显示托盘图标

[hotkeys]
"desktop.1" = "Alt+1"           # 桌面 1 直达热键
"desktop.2" = "Alt+2"
"desktop.3" = "Alt+3"
"action.new_desktop" = "Alt+N"  # 新建桌面
"action.close_desktop" = "Alt+W"# 关闭当前桌面
"action.next_desktop" = "Alt+Right"
"action.prev_desktop" = "Alt+Left"
"action.settings" = "Alt+0"     # 打开设置窗口
```

**热键格式**：`[Ctrl+][Alt+][Shift+][Win+]<键名>`，键名支持
`0-9`、`A-Z`、`F1-F24`、`Left/Right/Up/Down`、`Enter`、`Esc`、`Space`、`PageUp/PageDown` 等。

> 加密桌面的密码以 DPAPI 密文存放在 `[desktop_passwords]` 段，请勿手工编辑。

## 工作原理

### Windows 10/11：原生虚拟桌面

```
┌─────────────┐   低层键盘钩子    ┌──────────────────────┐
│  全局热键    │ ──────────────▶ │ Manager 主循环        │
│ 托盘 / CLI   │ ──命名管道 IPC──▶│  (单进程多线程)       │
└─────────────┘                 └──────────┬───────────┘
                                           │ COM（专用 STA 套间线程）
                                           ▼
                             ┌──────────────────────────┐
                             │ ImmersiveShell           │
                             │ IVirtualDesktopManager   │
                             │ Internal（未公开接口）    │
                             └──────────────────────────┘
```

- 通过 `IServiceProvider::QueryService` 获取 Shell 内部的 `IVirtualDesktopManagerInternal` 接口，调用其 `GetDesktops` / `GetCurrentDesktop` / `SwitchDesktop` / `CreateDesktop` / `RemoveDesktop` 完成枚举与切换——与系统任务视图是**同一套桌面**；
- 该接口的 IID 与 vtable 在 Win10 1507 / 1607 / 1709-19045 / Server 2022 / Win11 21H2-23H2 / Win11 24H2+ 各不相同，程序内置 6 套变体并在启动时**无害探测**绑定；
- 所有 COM 调用固定投递到一条**常驻 STA 套间线程**执行，规避线程生命周期与 Shell 异步处理之间的竞态（否则会出现「密码正确却切不过去」「切换随机失效」等问题）；
- 切换采用「发起 → 校验 → 800ms 稳定确认 → 自适应重试」机制，密码弹窗销毁引发的前台重分配不会再把桌面「拽」回去。

### Windows 7/8/8.1：软件模拟

系统没有虚拟桌面功能时，自动切换为**软件模拟后端**：

- 为每个「虚拟桌面」生成持久化 GUID 身份（保存在 `software-desktops.txt`）；
- 切换 = 按「窗口归属桌面」对全系统顶层窗口做隐藏 / 显示，自动过滤工具窗口、属主窗口、Shell 窗口与本程序自身窗口；
- 切走之后新出现的窗口自动归入切走前的桌面，与原生体验一致。

## 已知限制

| 场景 | 表现 | 原因 |
|------|------|------|
| Win10/11 + 管理员权限运行的窗口 | 普通权限的 MultiDesk 无法切换走该窗口所在桌面 / 无法移动它 | Windows 完整性级别（UIPI）限制，以管理员身份运行 MultiDesk 可解决 |
| Win7/8 软件模拟 + 全屏独占程序（部分游戏/视频） | 切换时独占窗口可能不响应隐藏 | 独占模式绕过常规窗口管理 |
| 软件模拟模式下多显示器 | 所有显示器整体切换 | 模拟后端按窗口分组，不区分显示器 |
| 修改热键冲突 | 自动拒绝并提示 | 热键表内不允许重复组合键 |

## 从源码构建

```bash
# 1. 安装 Rust（https://rustup.rs）
rustup default stable

# 2. 构建
cargo build --release

# 3. 运行测试 / 代码检查
cargo test
cargo clippy --all-targets
```

- 工具链版本锁定见 `rust-toolchain.toml`；
- 图标资源由 `assets/` 下的脚本与 `build.rs` 在编译期生成嵌入；
- 产物为单个 `target/release/multidesk.exe`，无任何外部 DLL 依赖。

## 项目结构

```text
MultiDesk/
├── src/
│   ├── main.rs        # 入口：模式分派（Manager / 设置窗口 / CLI 子命令）
│   ├── manager.rs     # 管理器：热键钩子、托盘、IPC 管道服务、命令调度、看门狗
│   ├── vdesktop.rs    # 虚拟桌面门面：后端分派（原生/软件模拟）+ 6 套 COM ABI 变体探测
│   ├── sdesktop.rs    # Win7/8 软件模拟后端（窗口分组 + 持久化 GUID）
│   ├── settings.rs    # 快捷键设置窗口（纯 Win32 控件）
│   ├── ui.rs          # 密码弹窗 / 新建桌面弹窗（纯 Win32）
│   ├── config.rs      # 配置加载保存、热键解析与冲突检测
│   ├── password.rs    # DPAPI 加密 / 解密
│   ├── ipc.rs         # 命名管道 IPC 协议
│   └── win32.rs       # Win32 API 手工绑定（无 windows-rs 依赖）
├── assets/            # 图标资源与生成脚本
├── docs/images/       # README 截图
├── config.example.toml
└── Cargo.toml
```

## 作者与贡献

作者：**ﺴﻬ漫度ﺴ時光ﺴ** · 联系 Q 群：**1147689415**

欢迎提交 Issue 与 Pull Request：

1. Fork 本仓库并创建特性分支；
2. 提交前请确保 `cargo fmt`、`cargo clippy --all-targets` 与 `cargo test` 全部通过；
3. 涉及系统版本兼容性的改动请注明实测的 Windows 版本号（build 号）。

## 许可证

本项目基于 [MIT License](LICENSE) 开源。
