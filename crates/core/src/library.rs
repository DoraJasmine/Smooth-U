//! Automatic app categorization and companion-tool suite folding for the Start App Library.
use crate::applist::letter_with;
use crate::search::fold;
use std::collections::{BTreeMap, HashMap};

/// High-level categories shown as cards in the Start App Library, in fixed display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppCategory {
    Dev,
    Ai,
    Web,
    Social,
    Media,
    Creative,
    Games,
    System,
    Other,
}

impl AppCategory {
    pub const ALL: &'static [AppCategory] =
        &[AppCategory::Dev, AppCategory::Ai, AppCategory::Web, AppCategory::Social, AppCategory::Media, AppCategory::Creative, AppCategory::Games, AppCategory::System, AppCategory::Other];

    /// English i18n lookup key for this category.
    pub fn key(self) -> &'static str {
        match self {
            AppCategory::Dev => "Development & terminal",
            AppCategory::Ai => "AI & productivity",
            AppCategory::Web => "Browsers & web",
            AppCategory::Social => "Social & chat",
            AppCategory::Media => "Media & entertainment",
            AppCategory::Creative => "Design & creative",
            AppCategory::Games => "Games",
            AppCategory::System => "System & utilities",
            AppCategory::Other => "Other",
        }
    }
}

/// Metadata borrowed from an installed app for folding and categorization.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppRef<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub target: &'a str,
    pub place: &'a str,
    pub folder: &'a str,
    pub shared: bool,
    pub initial: Option<char>,
}

/// A top-level entry in the App Library or folded Grid: either a single app or a folded suite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryItem {
    App(usize),
    Suite { id: String, name: String, members: Vec<usize> },
}

impl LibraryItem {
    pub fn label<'a>(&'a self, apps: &'a [AppRef<'a>]) -> &'a str {
        match self {
            LibraryItem::App(i) => apps[*i].name,
            LibraryItem::Suite { name, .. } => name.as_str(),
        }
    }
    pub fn first_index(&self) -> usize {
        match self {
            LibraryItem::App(i) => *i,
            LibraryItem::Suite { members, .. } => members[0],
        }
    }
}

/// A populated category card in the App Library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryCard {
    pub category: AppCategory,
    pub items: Vec<LibraryItem>,
}

fn norm(s: &str) -> String {
    s.trim().chars().map(fold).collect()
}

/// Strips redundant architecture suffixes like ` (64-bit)` from Start Menu folder names.
pub fn clean_folder_name(folder: &str) -> String {
    let mut s = folder.trim();
    for suffix in [" (64-bit)", " (32-bit)", " (x64)", " (x86)", " (ARM64)"] {
        if let Some(head) = s.strip_suffix(suffix) {
            s = head.trim_end();
        }
    }
    s.to_string()
}

/// Returns `true` when an app looks like a subsidiary/companion utility rather than a primary app.
pub fn is_companion(a: &AppRef<'_>) -> bool {
    if a.shared {
        return true;
    }
    let low = a.name.to_lowercase();
    const PATTERNS: &[&str] = &[
        "uninstall",
        "卸载",
        "manual",
        "documentation",
        "readme",
        "release notes",
        "license",
        "licence",
        "assistant ",
        "linguist",
        "designer",
        "verifier",
        "prompt",
        "updater",
        "repair",
        "diagnostic",
        "crash reporter",
        "command line",
        "help",
        "帮助",
    ];
    PATTERNS.iter().any(|p| low.contains(p))
}

/// Returns `(normalized_dir, original_leaf)` if `target` lives in a dedicated app directory (never a shared OS/browser/root directory).
fn dedicated_dir(target: &str) -> Option<(String, String)> {
    let t = target.trim().trim_matches('"');
    let sep = t.rfind(['\\', '/'])?;
    let dir = t[..sep].trim_end_matches(['\\', '/']);
    if dir.len() <= 3 {
        return None;
    }
    let low = dir.to_lowercase().replace('/', "\\");
    // Exclude shared Windows/system, browser PWA proxy, and top-level root folders.
    if low.ends_with("\\windows")
        || low.ends_with("\\system32")
        || low.ends_with("\\syswow64")
        || low.ends_with("\\program files")
        || low.ends_with("\\program files (x86)")
        || low.ends_with("\\common files")
        || low.ends_with("\\programdata")
        || low.ends_with("\\appdata\\local")
        || low.ends_with("\\appdata\\roaming")
        || low.ends_with("\\appdata\\local\\programs")
        || low.ends_with("\\desktop")
        || low.ends_with("\\downloads")
        || low.ends_with("\\application")
    {
        return None;
    }
    if low.contains("\\windows\\system32\\") || low.contains("\\windows\\syswow64\\") {
        return None;
    }
    let leaf = dir.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    Some((low, leaf))
}

fn sort_suite_members(apps: &[AppRef<'_>], members: &mut [usize]) {
    members.sort_by_cached_key(|&i| (is_companion(&apps[i]), norm(apps[i].name), i));
}

/// Folds multi-shortcut Start Menu folders and same-directory companion utilities into `LibraryItem::Suite`.
pub fn fold_suites(apps: &[AppRef<'_>], use_folders: bool) -> Vec<LibraryItem> {
    fold_suites_with(apps, use_folders, |_| None)
}
pub fn fold_suites_with(apps: &[AppRef<'_>], use_folders: bool, cjk: impl Fn(char) -> Option<char>) -> Vec<LibraryItem> {
    let mut assigned = vec![false; apps.len()];
    let mut out = vec![];

    // Pass 1: Group Start Menu folders with >= 2 shortcuts.
    if use_folders {
        let mut by_folder: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, a) in apps.iter().enumerate() {
            if !a.folder.trim().is_empty() {
                by_folder.entry(norm(&clean_folder_name(a.folder))).or_default().push(i);
            }
        }
        for (key, mut members) in by_folder {
            if members.len() >= 2 {
                for &i in &members {
                    assigned[i] = true;
                }
                let name = clean_folder_name(apps[members[0]].folder);
                sort_suite_members(apps, &mut members);
                out.push(LibraryItem::Suite { id: format!("folder:{key}"), name, members });
            }
        }
    }

    // Pass 2: Fold remaining companion utilities sharing a dedicated install directory with sibling apps.
    let mut by_dir: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
    for (i, a) in apps.iter().enumerate() {
        if !assigned[i] {
            if let Some((dir, leaf)) = dedicated_dir(a.target) {
                by_dir.entry(dir).or_insert_with(|| (leaf, vec![])).1.push(i);
            }
        }
    }
    for (dir, (leaf, mut members)) in by_dir {
        if members.len() >= 2 && members.iter().any(|&i| is_companion(&apps[i])) {
            for &i in &members {
                assigned[i] = true;
            }
            sort_suite_members(apps, &mut members);
            let name = if !is_companion(&apps[members[0]]) {
                apps[members[0]].name.to_string()
            } else if !leaf.is_empty() {
                leaf
            } else {
                apps[members[0]].name.to_string()
            };
            out.push(LibraryItem::Suite { id: format!("dir:{dir}"), name, members });
        }
    }

    // Remaining standalone apps.
    for (i, &used) in assigned.iter().enumerate() {
        if !used {
            out.push(LibraryItem::App(i));
        }
    }

    out.sort_by_cached_key(|item| {
        let label = item.label(apps);
        let (group, ch) = letter_with(label, &cjk);
        (group, ch, norm(label), item.first_index())
    });
    out
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn has_word(haystack: &str, word: &str) -> bool {
    haystack.split(|c: char| !c.is_alphanumeric()).any(|w| w == word)
}

/// Rule-based offline categorization for one app.
pub fn categorize_app(a: &AppRef<'_>) -> AppCategory {
    let id_low = a.id.to_lowercase();
    if id_low.starts_with("steam:") {
        return AppCategory::Games;
    }
    let file_low = a.target.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let stem = file_low.strip_suffix(".exe").unwrap_or(&file_low);
    let name_low = a.name.to_lowercase();
    let combined = format!("{name_low} {} {stem} {id_low}", a.folder.to_lowercase());

    // Games
    if contains_any(
        &combined,
        &[
            "steam",
            "epic games",
            "wegame",
            "xbox",
            "riot client",
            "battle.net",
            "minecraft",
            "genshin",
            "原神",
            "崩坏",
            "鸣潮",
            "valorant",
            "league of legends",
            "英雄联盟",
            "ubisoft",
            "ea app",
            "gog galaxy",
            "playnite",
            "game bar",
            "warcraft",
            "starcraft",
        ],
    ) {
        return AppCategory::Games;
    }

    // Social & chat
    if contains_any(
        &combined,
        &[
            "wechat",
            "weixin",
            "微信",
            "企业微信",
            "wxwork",
            "tencent\\qq",
            "qqnt",
            "dingtalk",
            "钉钉",
            "feishu",
            "飞书",
            "lark",
            "discord",
            "telegram",
            "slack",
            "teams",
            "whatsapp",
            "outlook",
            "thunderbird",
            "zoom",
            "腾讯会议",
            "wemeet",
        ],
    ) || has_word(&name_low, "qq")
        || has_word(&name_low, "tim")
        || stem == "tim"
    {
        return AppCategory::Social;
    }

    // Media & entertainment
    if contains_any(
        &combined,
        &[
            "qq音乐",
            "qqmusic",
            "网易云音乐",
            "cloudmusic",
            "spotify",
            "apple music",
            "酷狗",
            "kugou",
            "汽水音乐",
            "sodamusic",
            "波点",
            "foobar",
            "splayer",
            "potplayer",
            "quicktime",
            "bilibili",
            "哔哩哔哩",
            "爱奇艺",
            "iqiyi",
            "腾讯视频",
            "优酷",
            "youtube",
            "netflix",
            "media player",
            "媒体播放器",
            "movies & tv",
            "电影和电视",
            "music",
            "音乐",
        ],
    ) || has_word(&name_low, "vlc")
        || has_word(&name_low, "mpv")
        || has_word(&name_low, "iina")
        || matches!(stem, "vlc" | "mpv" | "iina")
    {
        return AppCategory::Media;
    }

    // Design & creative
    if contains_any(
        &combined,
        &[
            "photoshop",
            "illustrator",
            "premiere",
            "after effects",
            "lightroom",
            "indesign",
            "adobe",
            "figma",
            "blender",
            "davinci",
            "capcut",
            "jianying",
            "剪映",
            "gimp",
            "inkscape",
            "krita",
            "audacity",
            "paint.net",
            "mspaint",
            "画图",
            "canva",
            "obs studio",
            "obs64",
            "cinema 4d",
            "autocad",
            "sketchup",
            "photos",
            "照片",
        ],
    ) {
        return AppCategory::Creative;
    }

    // Development & terminal
    if contains_any(
        &combined,
        &[
            "visual studio",
            "vscode",
            "vs code",
            "cursor",
            "windsurf",
            "antigravity",
            "kettu",
            "jetbrains",
            "intellij",
            "pycharm",
            "webstorm",
            "clion",
            "goland",
            "rider",
            "rustrover",
            "android studio",
            "xcode",
            "anaconda",
            "miniconda",
            "python",
            "jupyter",
            "git ",
            "github",
            "gitbash",
            "sourcetree",
            "docker",
            "wsl",
            "ubuntu",
            "debian",
            "terminal",
            "终端",
            "powershell",
            "cmd.exe",
            "命令提示符",
            "qt ",
            "cmake",
            "mingw",
            "msys",
            "windows kits",
            "sdk",
            "windbg",
            "application verifier",
            "postman",
            "insomnia",
            "apifox",
            "dbeaver",
            "navicat",
            "datagrip",
            "wireshark",
            "fiddler",
            "charles",
            "termius",
            "mobaxterm",
            "xshell",
            "putty",
            "winscp",
            "filezilla",
            "sublime",
            "neovim",
            "zed",
            "helix",
            "codex",
            "claude code",
            "opencode",
            "cc switch",
            "ai session",
            "argus",
            "ansys",
            "matlab",
            "comsol",
            "labview",
            "keil",
            "stm32",
            "vivado",
            "quartus",
        ],
    ) || has_word(&name_low, "fork")
        || matches!(stem, "code" | "wt" | "cmd" | "pwsh" | "fork")
    {
        return AppCategory::Dev;
    }

    // Browsers & web
    if contains_any(
        &combined,
        &[
            "microsoft edge",
            "msedge",
            "chrome",
            "firefox",
            "brave",
            "opera",
            "vivaldi",
            "zen browser",
            "tor browser",
            "360浏览器",
            "夸克",
            "clash",
            "v2ray",
            "sing-box",
            "mihomo",
            "flclash",
            "tailscale",
            "wireguard",
            "openvpn",
            "zerotier",
            "internet download",
            "motrix",
            "qbittorrent",
            "aria2",
            "迅雷",
            "thunder",
            "百度网盘",
            "阿里云盘",
            "onedrive",
            "dropbox",
            "google drive",
        ],
    ) || has_word(&name_low, "arc") && !contains_any(&combined, &["intel", "control", "graphics", "driver"])
        || has_word(&name_low, "idm")
        || matches!(stem, "arc" | "idman")
    {
        return AppCategory::Web;
    }

    // AI & productivity
    if contains_any(
        &combined,
        &[
            "chatgpt",
            "claude",
            "deepseek",
            "doubao",
            "豆包",
            "kimi",
            "cherry studio",
            "chatbox",
            "ollama",
            "lm studio",
            "copilot",
            "perplexity",
            "gemini",
            "notion",
            "obsidian",
            "typora",
            "logseq",
            "onenote",
            "evernote",
            "印象笔记",
            "有道云笔记",
            "excel",
            "powerpoint",
            "wps",
            "libreoffice",
            "acrobat",
            "foxit",
            "sumatrapdf",
            "pdf",
            "everything",
            "listary",
            "flow launcher",
            "utools",
            "calibre",
            "anki",
            "xmind",
            "mindmanager",
            "todo",
            "calendar",
            "日历",
            "邮件",
            "mail",
            "notes",
            "便笺",
            "记事本",
            "notepad",
        ],
    ) || has_word(&name_low, "word")
        || has_word(&name_low, "arke")
        || matches!(stem, "winword" | "arke")
    {
        return AppCategory::Ai;
    }

    // System & utilities
    if contains_any(
        &combined,
        &[
            "settings",
            "设置",
            "control panel",
            "控制面板",
            "task manager",
            "任务管理器",
            "registry",
            "注册表",
            "device manager",
            "设备管理器",
            "disk management",
            "calculator",
            "计算器",
            "snipping",
            "截图",
            "pixpin",
            "snipaste",
            "powertoys",
            "7-zip",
            "7zfm",
            "winrar",
            "bandizip",
            "nanazip",
            "cpu-z",
            "gpu-z",
            "hwinfo",
            "crystaldisk",
            "aida64",
            "benchmark",
            "nvidia",
            "geforce",
            "amd software",
            "intel",
            "brother",
            "print",
            "打印",
            "logitech",
            "razer",
            "corsair",
            "vmware",
            "virtualbox",
            "hyper-v",
            "sandbox",
            "rufus",
            "ventoy",
            "wiztree",
            "spacesniffer",
            "geek uninstaller",
            "bcuninstaller",
            "ccleaner",
            "firewall",
            "defender",
            "security",
            "安全中心",
            "时钟",
            "clock",
            "天气",
            "weather",
            "录音机",
            "recorder",
            "放大镜",
            "narrator",
            "remote desktop",
            "远程桌面",
            "mstsc",
            "parsec",
            "sunshine",
            "moonlight",
            "todesk",
            "向日葵",
            "rustdesk",
            "smooth u",
        ],
    ) || id_low.starts_with("microsoft.windows")
    {
        return AppCategory::System;
    }

    AppCategory::Other
}

/// Categorizes a folded `LibraryItem`. For suites, checks the suite name itself first, then falls back to members.
pub fn categorize(apps: &[AppRef<'_>], item: &LibraryItem) -> AppCategory {
    match item {
        LibraryItem::App(i) => categorize_app(&apps[*i]),
        LibraryItem::Suite { name, members, .. } => {
            let by_name = categorize_app(&AppRef { name, ..Default::default() });
            if by_name != AppCategory::Other {
                return by_name;
            }
            members.iter().map(|&i| categorize_app(&apps[i])).find(|&c| c != AppCategory::Other).unwrap_or(AppCategory::Other)
        }
    }
}

/// Builds non-empty category cards in canonical display order, ranking items within each card by `usage_rank`
/// (lower rank = more frequently/recently used), then alphabetically.
pub fn build_library(apps: &[AppRef<'_>], use_folders: bool, usage_rank: &HashMap<&str, usize>) -> Vec<CategoryCard> {
    build_library_with(apps, use_folders, usage_rank, |_| None)
}
pub fn build_library_with(apps: &[AppRef<'_>], use_folders: bool, usage_rank: &HashMap<&str, usize>, cjk: impl Fn(char) -> Option<char>) -> Vec<CategoryCard> {
    let items = fold_suites_with(apps, use_folders, &cjk);
    let mut buckets: BTreeMap<AppCategory, Vec<LibraryItem>> = BTreeMap::new();
    for item in items {
        let cat = categorize(apps, &item);
        buckets.entry(cat).or_default().push(item);
    }
    let rank_of = |item: &LibraryItem| -> usize {
        match item {
            LibraryItem::App(i) => usage_rank.get(apps[*i].id).copied().unwrap_or(usize::MAX),
            LibraryItem::Suite { members, .. } => members.iter().filter_map(|&i| usage_rank.get(apps[i].id).copied()).min().unwrap_or(usize::MAX),
        }
    };
    let mut out = vec![];
    for &cat in AppCategory::ALL {
        let Some(mut list) = buckets.remove(&cat) else { continue };
        if list.is_empty() {
            continue;
        }
        list.sort_by_cached_key(|item| {
            let label = item.label(apps);
            let (group, ch) = letter_with(label, &cjk);
            (rank_of(item), group, ch, norm(label), item.first_index())
        });
        out.push(CategoryCard { category: cat, items: list });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app<'a>(id: &'a str, name: &'a str, target: &'a str, folder: &'a str, shared: bool) -> AppRef<'a> {
        AppRef { id, name, target, place: "", folder, shared, initial: None }
    }

    #[test]
    fn folds_start_menu_folders_and_cleans_arch_suffix() {
        let apps = [
            app("p1", "Anaconda Prompt", r"C:\Windows\System32\cmd.exe", "Anaconda3 (64-bit)", true),
            app("p2", "Anaconda PowerShell Prompt", r"C:\Windows\System32\powershell.exe", "Anaconda3 (64-bit)", true),
            app("p3", "Anaconda Navigator", r"C:\Anaconda3\pythonw.exe", "Anaconda3 (64-bit)", false),
            app("solo", "Edge", r"C:\Program Files\Edge\msedge.exe", "Microsoft", false),
        ];
        let items = fold_suites(&apps, true);
        assert_eq!(items.len(), 2);
        let LibraryItem::Suite { id, name, members } = &items[0] else { panic!("expected suite, got {items:?}") };
        assert_eq!(id, "folder:anaconda3");
        assert_eq!(name, "Anaconda3");
        // Primary (non-companion) app comes first inside the suite.
        assert_eq!(members[0], 2);
        assert_eq!(members.len(), 3);
        assert_eq!(items[1], LibraryItem::App(3));
    }

    #[test]
    fn absorbs_same_directory_companions_without_touching_system_dirs() {
        let apps = [
            app("qt1", "Qt Creator", r"C:\Qt\Tools\qtcreator.exe", "", false),
            app("qt2", "Assistant 5.15.2", r"C:\Qt\Tools\assistant.exe", "", false),
            app("qt3", "Uninstall Qt", r"C:\Qt\Tools\maint.exe", "", false),
            // System32 tools must NEVER be folded together even if one looks like a companion.
            app("sys1", "Notepad", r"C:\Windows\System32\notepad.exe", "", false),
            app("sys2", "Command Prompt", r"C:\Windows\System32\cmd.exe", "", true),
            app("pf1", "App One", r"C:\Program Files\app1.exe", "", false),
            app("pf2", "Uninstall App One", r"C:\Program Files\uninst.exe", "", false),
            // Browser PWA Application directories must never fold unrelated PWAs.
            app("pwa1", "GitHub", r"C:\Program Files\Google\Chrome\Application\chrome_proxy.exe", "", true),
            app("pwa2", "YouTube", r"C:\Program Files\Google\Chrome\Application\chrome_proxy.exe", "", true),
        ];
        let items = fold_suites(&apps, true);
        let qt = items.iter().find(|i| matches!(i, LibraryItem::Suite { name, .. } if name == "Qt Creator")).expect("Qt suite");
        assert_eq!(qt, &LibraryItem::Suite { id: r"dir:c:\qt\tools".into(), name: "Qt Creator".into(), members: vec![0, 1, 2] });
        // System32, Program Files root, and browser PWA proxy apps stay standalone.
        assert!(items.contains(&LibraryItem::App(3)));
        assert!(items.contains(&LibraryItem::App(4)));
        assert!(items.contains(&LibraryItem::App(5)));
        assert!(items.contains(&LibraryItem::App(6)));
        assert!(items.contains(&LibraryItem::App(7)));
        assert!(items.contains(&LibraryItem::App(8)));
    }

    #[test]
    fn duplicate_suite_names_keep_distinct_ids_and_chinese_suite_sorts_by_own_name() {
        let apps = [
            app("a1", "Uninstall A", r"C:\ToolA\Bin\uninst.exe", "", false),
            app("a2", "Help A", r"C:\ToolA\Bin\help.exe", "", false),
            app("b1", "Uninstall B", r"C:\ToolB\Bin\uninst.exe", "", false),
            app("b2", "Help B", r"C:\ToolB\Bin\help.exe", "", false),
            app("t1", "QQ音乐", r"C:\Tencent\qqm.exe", "腾讯软件", false),
            app("t2", "WeGame", r"C:\Tencent\wegame.exe", "腾讯软件", false),
            app("z1", "Zoom", r"C:\Zoom\zoom.exe", "", false),
        ];
        let pinyin = |c: char| match c {
            '腾' => Some('T'),
            _ => None,
        };
        let items = fold_suites_with(&apps, true, pinyin);
        let bins: Vec<&str> = items
            .iter()
            .filter_map(|it| match it {
                LibraryItem::Suite { id, name, .. } if name == "Bin" => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(bins.len(), 2, "two distinct Bin dirs preserve casing and get distinct ids");
        assert_ne!(bins[0], bins[1]);
        // 腾讯软件 ('T') must sort before Zoom ('Z') even though its members are ASCII 'Q' and 'W'.
        let pos_t = items.iter().position(|it| matches!(it, LibraryItem::Suite { name, .. } if name == "腾讯软件")).unwrap();
        let pos_z = items.iter().position(|it| *it == LibraryItem::App(6)).unwrap();
        assert!(pos_t < pos_z, "腾讯软件 ('T') must sort before Zoom ('Z')");
    }

    #[test]
    fn short_tokens_do_not_miscategorize_unrelated_apps_and_uppercase_exe_matches() {
        assert_eq!(categorize_app(&app("qt", "QuickTime Player", r"C:\QT\QuickTimePlayer.exe", "", false)), AppCategory::Media);
        assert_eq!(categorize_app(&app("sr", "Windows Search", r"C:\Windows\search.exe", "", false)), AppCategory::Other);
        assert_eq!(categorize_app(&app("ia", "Intel Arc Control", r"C:\Intel\ArcControl.exe", "", false)), AppCategory::System);
        assert_eq!(categorize_app(&app("pw", "1Password", r"C:\1Password\1Password.exe", "", false)), AppCategory::Other);
        assert_eq!(categorize_app(&app("dd", "Darkest Dungeon", r"C:\Games\dd.exe", "", false)), AppCategory::Other);
        assert_eq!(categorize_app(&app("cmd", "Console", r"C:\Windows\System32\CMD.EXE", "", false)), AppCategory::Dev);
        assert_eq!(categorize_app(&app("tim", "TIM", r"C:\Tencent\TIM\TIM.exe", "", false)), AppCategory::Social);
        assert_eq!(categorize_app(&app("arc", "Arc", r"C:\Arc\Arc.exe", "", false)), AppCategory::Web);
        assert_eq!(categorize_app(&app("vlc", "VLC media player", r"C:\VLC\vlc.exe", "", false)), AppCategory::Media);
        let ansys = [app("a1", "ARC Configuration 2023 R1", r"C:\Ansys\rsm\mpv_cfg.exe", "Ansys 2023 R1", false), app("a2", "Workbench 2023 R1", r"C:\Ansys\wb.exe", "Ansys 2023 R1", false)];
        let items = fold_suites(&ansys, true);
        assert_eq!(items.len(), 1);
        assert_eq!(categorize(&ansys, &items[0]), AppCategory::Dev);
    }

    #[test]
    fn categorizes_global_chinese_and_steam_apps_and_ranks_by_usage() {
        let apps = [
            app("steam:570", "Dota 2", "", "", false),
            app("code", "Visual Studio Code", r"C:\Users\u\VSCode\Code.exe", "", false),
            app("antigravity", "Antigravity", r"C:\Apps\Antigravity\agy.exe", "", false),
            app("wx", "微信", r"C:\WeChat\WeChat.exe", "", false),
            app("qqm", "QQ音乐", r"C:\QQMusic\QQMusic.exe", "", false),
            app("edge", "Microsoft Edge", r"C:\Edge\msedge.exe", "", false),
            app("arke", "Arke", r"C:\Arke\arke.exe", "", false),
            app("bro", "Brother Print Utility", r"C:\Brother\print.exe", "", false),
            app("ps", "Adobe Photoshop", r"C:\Adobe\ps.exe", "", false),
        ];
        assert_eq!(categorize_app(&apps[0]), AppCategory::Games);
        assert_eq!(categorize_app(&apps[1]), AppCategory::Dev);
        assert_eq!(categorize_app(&apps[2]), AppCategory::Dev);
        assert_eq!(categorize_app(&apps[3]), AppCategory::Social);
        assert_eq!(categorize_app(&apps[4]), AppCategory::Media);
        assert_eq!(categorize_app(&apps[5]), AppCategory::Web);
        assert_eq!(categorize_app(&apps[6]), AppCategory::Ai);
        assert_eq!(categorize_app(&apps[7]), AppCategory::System);
        assert_eq!(categorize_app(&apps[8]), AppCategory::Creative);

        let usage: HashMap<&str, usize> = [("code", 0), ("antigravity", 1)].into();
        let lib = build_library(&apps, true, &usage);
        // Empty `Other` category is omitted.
        assert!(lib.iter().all(|c| c.category != AppCategory::Other));
        let dev = lib.iter().find(|c| c.category == AppCategory::Dev).unwrap();
        // Usage rank puts VS Code (rank 0) ahead of Antigravity (rank 1) despite alphabetical order.
        assert_eq!(dev.items, vec![LibraryItem::App(1), LibraryItem::App(2)]);
    }
}
