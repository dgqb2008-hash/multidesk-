//! 配置与热键表示：手写最小 TOML 子集解析，零外部依赖。
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

use crate::win32;

pub const KEY_NEW_DESKTOP: &str = "action.new_desktop";
pub const KEY_CLOSE_DESKTOP: &str = "action.close_desktop";
pub const KEY_NEXT_DESKTOP: &str = "action.next_desktop";
pub const KEY_PREV_DESKTOP: &str = "action.prev_desktop";
pub const KEY_SETTINGS: &str = "action.settings";

pub const MAX_DESKTOPS: usize = 20;

pub fn desktop_key(index: usize) -> String {
    format!("desktop.{index}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

impl Hotkey {
    pub fn new(mods: u32, vk: impl Into<u32>) -> Self {
        Self {
            mods,
            vk: vk.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub desktop_count: usize,
    pub launch_shell: bool,
    pub show_tray_icon: bool,
    pub hotkeys: BTreeMap<String, Hotkey>,
    /// 桌面 GUID -> DPAPI 加密后的密码密文（Base64）
    pub desktop_passwords: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut hotkeys = BTreeMap::new();
        for i in 1..=3 {
            hotkeys.insert(
                desktop_key(i),
                Hotkey::new(win32::MOD_ALT, b'0' as u32 + i as u32),
            );
        }
        hotkeys.insert(KEY_NEW_DESKTOP.into(), Hotkey::new(win32::MOD_ALT, b'N'));
        hotkeys.insert(KEY_CLOSE_DESKTOP.into(), Hotkey::new(win32::MOD_ALT, b'W'));
        hotkeys.insert(
            KEY_NEXT_DESKTOP.into(),
            Hotkey::new(win32::MOD_ALT, win32::VK_RIGHT),
        );
        hotkeys.insert(
            KEY_PREV_DESKTOP.into(),
            Hotkey::new(win32::MOD_ALT, win32::VK_LEFT),
        );
        hotkeys.insert(KEY_SETTINGS.into(), Hotkey::new(win32::MOD_ALT, b'0'));
        Self {
            desktop_count: 3,
            launch_shell: true,
            show_tray_icon: true,
            hotkeys,
            desktop_passwords: BTreeMap::new(),
        }
    }
}

pub fn config_path() -> PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    // 优先使用 exe 同目录的 config.toml；否则向上查找已有配置（便于开发时放在项目根目录）
    let mut candidate = path.clone();
    for _ in 0..3 {
        let cfg = candidate.join("config.toml");
        if cfg.exists() {
            return cfg;
        }
        if !candidate.pop() {
            break;
        }
    }
    path.join("config.toml")
}

pub fn load_config() -> Result<Config, String> {
    let path = config_path();
    if !path.exists() {
        let cfg = Config::default();
        save_config(&cfg)?;
        return Ok(cfg);
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("读取配置 {} 失败: {e}", path.display()))?;
    parse_toml(&text)
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    validate(cfg)?;
    let path = config_path();
    fs::write(&path, serialize_toml(cfg))
        .map_err(|e| format!("写入配置 {} 失败: {e}", path.display()))
}

pub fn config_mtime() -> Option<std::time::SystemTime> {
    fs::metadata(config_path()).and_then(|m| m.modified()).ok()
}

pub fn validate(cfg: &Config) -> Result<(), String> {
    if cfg.desktop_count == 0 || cfg.desktop_count > MAX_DESKTOPS {
        return Err(format!("desktop_count 必须在 1..={MAX_DESKTOPS} 之间"));
    }
    let mut seen: HashMap<Hotkey, &String> = HashMap::new();
    for (name, hk) in &cfg.hotkeys {
        if is_modifier_vk(hk.vk) {
            return Err(format!("热键 {name} 的主键不能是修饰键"));
        }
        if let Some(prev) = seen.insert(*hk, name) {
            return Err(format!(
                "热键 {} 与 {} 冲突 ({})",
                name,
                prev,
                format_hotkey(hk)
            ));
        }
    }
    Ok(())
}

/// 确保每个桌面和每个动作都有唯一热键；用于新增桌面或扩容后补齐。
pub fn ensure_hotkeys(cfg: &mut Config) {
    let used: Vec<Hotkey> = cfg.hotkeys.values().copied().collect();
    let pick = |preferred: Hotkey| -> Hotkey {
        if !used.contains(&preferred) {
            return preferred;
        }
        for digit in 1..=9u32 {
            let candidate = Hotkey::new(win32::MOD_ALT, b'0' as u32 + digit);
            if !used.contains(&candidate) {
                return candidate;
            }
        }
        for f in 1..=12u32 {
            let candidate = Hotkey::new(win32::MOD_ALT | win32::MOD_CONTROL, 0x6F + f);
            if !used.contains(&candidate) {
                return candidate;
            }
        }
        preferred
    };

    for i in 1..=cfg.desktop_count {
        let key = desktop_key(i);
        cfg.hotkeys
            .entry(key)
            .or_insert_with(|| pick(Hotkey::new(win32::MOD_ALT, b'0' as u32 + (i as u32).min(9))));
    }
    let defaults = [
        (KEY_NEW_DESKTOP, Hotkey::new(win32::MOD_ALT, b'N')),
        (KEY_CLOSE_DESKTOP, Hotkey::new(win32::MOD_ALT, b'W')),
        (
            KEY_NEXT_DESKTOP,
            Hotkey::new(win32::MOD_ALT, win32::VK_RIGHT),
        ),
        (
            KEY_PREV_DESKTOP,
            Hotkey::new(win32::MOD_ALT, win32::VK_LEFT),
        ),
        (KEY_SETTINGS, Hotkey::new(win32::MOD_ALT, b'0')),
    ];
    for (key, hk) in defaults {
        if !cfg.hotkeys.contains_key(key) {
            cfg.hotkeys.insert(key.to_string(), pick(hk));
        }
    }
}

pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        win32::VK_SHIFT
            | win32::VK_CONTROL
            | win32::VK_MENU
            | win32::VK_LSHIFT
            | win32::VK_RSHIFT
            | win32::VK_LCONTROL
            | win32::VK_RCONTROL
            | win32::VK_LMENU
            | win32::VK_RMENU
            | win32::VK_LWIN
            | win32::VK_RWIN
    )
}

pub fn parse_hotkey(s: &str) -> Result<Hotkey, String> {
    let parts: Vec<&str> = s.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return Err("空热键".into());
    }
    let mut mods = 0u32;
    for part in &parts[..parts.len() - 1] {
        let m = match part.to_ascii_lowercase().as_str() {
            "alt" => win32::MOD_ALT,
            "ctrl" | "control" => win32::MOD_CONTROL,
            "shift" => win32::MOD_SHIFT,
            "win" | "super" | "meta" => win32::MOD_WIN,
            other => return Err(format!("未知修饰键 '{other}'")),
        };
        mods |= m;
    }
    let key = parts[parts.len() - 1];
    let vk = parse_vk(key)?;
    if is_modifier_vk(vk) {
        return Err(format!("'{key}' 不能作为主键"));
    }
    Ok(Hotkey::new(mods, vk))
}

fn parse_vk(key: &str) -> Result<u32, String> {
    let upper = key.to_ascii_uppercase();
    if let Some(hex) = upper.strip_prefix("VK_0X") {
        return u32::from_str_radix(hex, 16)
            .map_err(|_| format!("无效虚拟键码 '{key}'"))
            .and_then(|v| {
                if v > 0xFF {
                    Err(format!("虚拟键码超出范围 '{key}'"))
                } else {
                    Ok(v)
                }
            });
    }
    if let Some(num) = upper.strip_prefix("VK_") {
        if let Ok(v) = num.parse::<u32>() {
            if (1..=0xFF).contains(&v) {
                return Ok(v);
            }
        }
    }
    let named: &[(&str, u32)] = &[
        ("BACKSPACE", win32::VK_BACK),
        ("TAB", win32::VK_TAB),
        ("ENTER", win32::VK_RETURN),
        ("RETURN", win32::VK_RETURN),
        ("ESC", win32::VK_ESCAPE),
        ("ESCAPE", win32::VK_ESCAPE),
        ("SPACE", win32::VK_SPACE),
        ("PAGEUP", win32::VK_PRIOR),
        ("PRIOR", win32::VK_PRIOR),
        ("PAGEDOWN", win32::VK_NEXT),
        ("NEXT", win32::VK_NEXT),
        ("END", win32::VK_END),
        ("HOME", win32::VK_HOME),
        ("LEFT", win32::VK_LEFT),
        ("UP", win32::VK_UP),
        ("RIGHT", win32::VK_RIGHT),
        ("DOWN", win32::VK_DOWN),
        ("INSERT", win32::VK_INSERT),
        ("INS", win32::VK_INSERT),
        ("DELETE", win32::VK_DELETE),
        ("DEL", win32::VK_DELETE),
        ("APPS", win32::VK_APPS),
        ("MENU", win32::VK_APPS),
        ("BACKQUOTE", 0xC0),
        ("MINUS", 0xBD),
        ("EQUALS", 0xBB),
        ("LBRACKET", 0xDB),
        ("RBRACKET", 0xDD),
        ("SEMICOLON", 0xBA),
        ("QUOTE", 0xDE),
        ("COMMA", 0xBC),
        ("PERIOD", 0xBE),
        ("SLASH", 0xBF),
        ("BACKSLASH", 0xDC),
    ];
    for (name, vk) in named {
        if upper == *name {
            return Ok(*vk);
        }
    }
    if let Some(fnum) = upper.strip_prefix('F') {
        if let Ok(n) = fnum.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Ok(0x6F + n);
            }
        }
    }
    let bytes = upper.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        return Ok(bytes[0] as u32);
    }
    match key {
        "`" => Ok(0xC0),
        "-" => Ok(0xBD),
        "=" => Ok(0xBB),
        "[" => Ok(0xDB),
        "]" => Ok(0xDD),
        ";" => Ok(0xBA),
        "'" => Ok(0xDE),
        "," => Ok(0xBC),
        "." => Ok(0xBE),
        "/" => Ok(0xBF),
        "\\" => Ok(0xDC),
        _ => Err(format!("未知键名 '{key}'")),
    }
}

pub fn format_hotkey(hk: &Hotkey) -> String {
    let mut out = String::new();
    if hk.mods & win32::MOD_CONTROL != 0 {
        out.push_str("Ctrl+");
    }
    if hk.mods & win32::MOD_ALT != 0 {
        out.push_str("Alt+");
    }
    if hk.mods & win32::MOD_SHIFT != 0 {
        out.push_str("Shift+");
    }
    if hk.mods & win32::MOD_WIN != 0 {
        out.push_str("Win+");
    }
    out.push_str(&format_vk(hk.vk));
    out
}

fn format_vk(vk: u32) -> String {
    let named: &[(u32, &str)] = &[
        (win32::VK_BACK, "Backspace"),
        (win32::VK_TAB, "Tab"),
        (win32::VK_RETURN, "Enter"),
        (win32::VK_ESCAPE, "Esc"),
        (win32::VK_SPACE, "Space"),
        (win32::VK_PRIOR, "PageUp"),
        (win32::VK_NEXT, "PageDown"),
        (win32::VK_END, "End"),
        (win32::VK_HOME, "Home"),
        (win32::VK_LEFT, "Left"),
        (win32::VK_UP, "Up"),
        (win32::VK_RIGHT, "Right"),
        (win32::VK_DOWN, "Down"),
        (win32::VK_INSERT, "Insert"),
        (win32::VK_DELETE, "Delete"),
        (win32::VK_APPS, "Apps"),
        (0xC0, "`"),
        (0xBD, "-"),
        (0xBB, "="),
        (0xDB, "["),
        (0xDD, "]"),
        (0xBA, ";"),
        (0xDE, "'"),
        (0xBC, ","),
        (0xBE, "."),
        (0xBF, "/"),
        (0xDC, "\\"),
    ];
    for (v, name) in named {
        if *v == vk {
            return (*name).to_string();
        }
    }
    if (0x70..=0x87).contains(&vk) {
        return format!("F{}", vk - 0x6F);
    }
    if (b'0' as u32..=b'9' as u32).contains(&vk) || (b'A' as u32..=b'Z' as u32).contains(&vk) {
        return (vk as u8 as char).to_string();
    }
    format!("VK_0x{vk:02X}")
}

pub fn label_for(key: &str) -> String {
    if let Some(n) = key.strip_prefix("desktop.") {
        return format!("切换到桌面 {n}");
    }
    match key {
        KEY_NEW_DESKTOP => "新建桌面".into(),
        KEY_CLOSE_DESKTOP => "关闭当前桌面".into(),
        KEY_NEXT_DESKTOP => "切换到下一个桌面".into(),
        KEY_PREV_DESKTOP => "切换到上一个桌面".into(),
        KEY_SETTINGS => "打开快捷键设置".into(),
        other => other.to_string(),
    }
}

pub fn parse_toml(text: &str) -> Result<Config, String> {
    let mut cfg = Config {
        desktop_count: 3,
        launch_shell: true,
        show_tray_icon: true,
        hotkeys: BTreeMap::new(),
        desktop_passwords: BTreeMap::new(),
    };
    let mut section = String::new();
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("第 {line_no} 行语法错误: {raw}"));
        };
        let k = k.trim().trim_matches('"');
        let v = v.trim();
        match section.as_str() {
            "general" => match k {
                "desktop_count" => {
                    cfg.desktop_count = v
                        .parse::<usize>()
                        .map_err(|_| format!("第 {line_no} 行 desktop_count 必须是整数"))?;
                }
                "launch_shell" => {
                    cfg.launch_shell = parse_bool(v)
                        .ok_or_else(|| format!("第 {line_no} 行 launch_shell 必须是 true/false"))?;
                }
                "show_tray_icon" => {
                    cfg.show_tray_icon = parse_bool(v).ok_or_else(|| {
                        format!("第 {line_no} 行 show_tray_icon 必须是 true/false")
                    })?;
                }
                _ => {}
            },
            "hotkeys" => {
                let raw_hk = v.trim_matches('"');
                let hk = parse_hotkey(raw_hk)
                    .map_err(|e| format!("第 {line_no} 行热键 {k} 无效: {e}"))?;
                cfg.hotkeys.insert(k.to_string(), hk);
            }
            "desktop_passwords" => {
                let val = v.trim_matches('"');
                if !val.is_empty() {
                    cfg.desktop_passwords.insert(k.to_string(), val.to_string());
                }
            }
            _ => {}
        }
    }
    validate(&cfg)?;
    Ok(cfg)
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub fn serialize_toml(cfg: &Config) -> String {
    let mut out =
        String::from("# MultiDesk 配置文件\n# 热键格式: [Ctrl+][Alt+][Shift+][Win+]<键名>\n\n");
    out.push_str("[general]\n");
    out.push_str(&format!("desktop_count = {}\n", cfg.desktop_count));
    out.push_str(&format!("show_tray_icon = {}\n", cfg.show_tray_icon));
    out.push_str("\n[hotkeys]\n");
    for (k, hk) in &cfg.hotkeys {
        out.push_str(&format!("\"{k}\" = \"{}\"\n", format_hotkey(hk)));
    }
    if !cfg.desktop_passwords.is_empty() {
        out.push_str("\n[desktop_passwords]\n");
        for (guid, cipher) in &cfg.desktop_passwords {
            out.push_str(&format!("\"{guid}\" = \"{cipher}\"\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_roundtrip() {
        let cases = [
            "Alt+1",
            "Ctrl+Shift+F5",
            "Alt+Win+Left",
            "Ctrl+Alt+PageDown",
            "Alt+-",
            "Alt+\\",
        ];
        for s in cases {
            let hk = parse_hotkey(s).unwrap();
            assert_eq!(format_hotkey(&hk), s, "roundtrip failed for {s}");
        }
    }

    #[test]
    fn reject_invalid_hotkeys() {
        assert!(parse_hotkey("Alt").is_err());
        assert!(parse_hotkey("Alt+Alt").is_err());
        assert!(parse_hotkey("Foo+1").is_err());
        assert!(parse_hotkey("").is_err());
    }

    #[test]
    fn toml_roundtrip() {
        let cfg = Config::default();
        let text = serialize_toml(&cfg);
        let parsed = parse_toml(&text).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn detect_hotkey_conflict() {
        let mut cfg = Config::default();
        cfg.hotkeys
            .insert("extra".into(), Hotkey::new(win32::MOD_ALT, b'1'));
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn desktop_passwords_toml_roundtrip() {
        let mut cfg = Config::default();
        cfg.desktop_passwords.insert(
            "23833229-21F5-47FA-B4BB-156362A2F239".into(),
            "QUJDRA==".into(),
        );
        let parsed = parse_toml(&serialize_toml(&cfg)).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn ensure_hotkeys_fills_new_desktop() {
        let mut cfg = Config {
            desktop_count: 5,
            ..Default::default()
        };
        ensure_hotkeys(&mut cfg);
        assert!(cfg.hotkeys.contains_key(&desktop_key(4)));
        assert!(cfg.hotkeys.contains_key(&desktop_key(5)));
        assert!(validate(&cfg).is_ok());
    }
}
