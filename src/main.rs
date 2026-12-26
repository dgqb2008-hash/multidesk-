//! MultiDesk：Windows 原生多桌面管理器
//!
//! 基于 Windows 10/11 虚拟桌面（Task View）接口，所有桌面共享任务栏与托盘，
//! 全局低层键盘钩子实现毫秒级热键切换，快捷键可自由改绑。
#![windows_subsystem = "windows"]

mod config;
mod ipc;
mod manager;
mod password;
mod sdesktop;
mod settings;
mod ui;
mod vdesktop;
mod win32;

fn print_help() {
    println!(
        "MultiDesk - Windows 原生多桌面管理器\n\
         \n\
         用法:\n\
           multidesk.exe                 启动 Manager（后台驻留）\n\
           multidesk.exe list            查看虚拟桌面与热键\n\
           multidesk.exe switch <n>      切换到桌面 n\n\
           multidesk.exe next / prev     切换到下/上一个桌面\n\
           multidesk.exe add             新建桌面并切换过去\n\
           multidesk.exe remove [n]      关闭桌面 n（默认当前桌面）\n\
           multidesk.exe settings        打开快捷键设置窗口\n\
           multidesk.exe reload          重新加载 config.toml\n\
           multidesk.exe exit            退出 Manager\n\
           multidesk.exe --foreground    前台启动（保留控制台，便于调试）\n\
         \n\
         配置文件位于程序同目录 config.toml；默认热键 Alt+1..Alt+3 切换桌面。\n\
         所有虚拟桌面共享系统任务栏与右下角托盘，托盘程序不会因切换而消失。"
    );
}

fn main() {
    // 必须最先调用且在创建任何窗口之前：本机输入法（搜狗/微信）的 TSF 跨进程
    // 同步调用会在创建窗口的线程上偶发死锁，曾冻结整个管理器主线程。
    // 本程序所有界面均为密码框与热键捕获，无需输入法。
    win32::imm_disable_ime_process();

    let args: Vec<String> = std::env::args().collect();
    let mut mode = "manager";
    let mut foreground = false;
    let mut cmd_parts: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--settings-ui" => mode = "settings",
            "--foreground" => foreground = true,
            "--pipe" => {
                i += 1;
            }
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("multidesk {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            other => cmd_parts.push(other.to_string()),
        }
        i += 1;
    }

    match mode {
        "settings" => {
            if let Err(e) = settings::run() {
                eprintln!("设置窗口错误: {e}");
                std::process::exit(1);
            }
        }
        _ => {
            if cmd_parts.is_empty() {
                if manager::is_running() {
                    match ipc::command("list") {
                        Ok(status) => println!("MultiDesk 已在运行\n{status}"),
                        Err(e) => eprintln!("获取状态失败: {e}"),
                    }
                } else if let Err(e) = manager::run(foreground) {
                    eprintln!("Manager 启动失败: {e}");
                    std::process::exit(1);
                }
            } else {
                let cmd = cmd_parts.join(" ");
                match ipc::command(&cmd) {
                    Ok(resp) => println!("{resp}"),
                    Err(e) => {
                        eprintln!("命令执行失败: {e}（请确认 MultiDesk 已启动）");
                        std::process::exit(1);
                    }
                }
            }
        }
    }
}
