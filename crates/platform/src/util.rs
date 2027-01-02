//! Small helpers shared by the other modules.
use smooth_core::color::{rgb, Contrast};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// Text of a fixed-size, zero-terminated buffer.
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}
/// A file that another program keeps. Nobody promises how long it is, and one that is far too long is as good as none.
pub fn read(path: impl AsRef<Path>) -> Option<String> {
    read_up_to(path.as_ref(), 8 << 20)
}
fn read_up_to(path: &Path, most: u64) -> Option<String> {
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(most + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= most).then(|| String::from_utf8_lossy(&b).into_owned())
}
/// Take over a string allocated by COM.
pub fn take(p: PWSTR) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// `%LOCALAPPDATA%\Smooth-I`, or `SMOOTH_HOME` for tests and portable use.
/// Migrates existing data from `%LOCALAPPDATA%\Smooth U` on first run while keeping the old folder as a backup.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SMOOTH_HOME") {
        return p.into();
    }
    static MIGRATED: std::sync::Once = std::sync::Once::new();
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let target = base.join(smooth_core::APP);
    MIGRATED.call_once(|| {
        let _ = migrate_dir(&base.join("Smooth U"), &target);
    });
    target
}

/// Copy a legacy data directory into `dst` atomically via a sibling staging folder,
/// only when `dst` does not exist yet. Keeps `src` intact as a backup.
fn migrate_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() || !src.is_dir() {
        return Ok(());
    }
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    let staging = dst.with_file_name(format!("{name}.migrating"));
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    if let Err(e) = copy_tree(src, &staging).and_then(|_| std::fs::rename(&staging, dst)) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
const EPOCH: i64 = 11_644_473_600;
/// Seconds of local time for a moment in UTC, daylight saving included.
pub fn to_local(utc: i64) -> i64 {
    unsafe {
        let t = ((utc + EPOCH) * 10_000_000) as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut s, mut l, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        if FileTimeToSystemTime(&ft, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut l).is_err() || SystemTimeToFileTime(&l, &mut out).is_err() {
            return utc;
        }
        ((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH
    }
}
pub fn local_now() -> i64 {
    to_local(now())
}

pub fn reg_u32(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn reg_bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        let mut n = 0u32;
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some(v)
    }
}
/// The names of the keys under a key.
pub fn reg_keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // No key has a longer name.
            let (mut b, mut n) = ([0u16; 256], 256);
            while RegEnumKeyExW(k, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                out.push(String::from_utf16_lossy(&b[..n as usize]));
                n = 256;
            }
            let _ = RegCloseKey(k);
        }
    }
    out
}
pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    Some(utf16(&reg_bytes(root, path, name)?))
}
/// Text the way Windows keeps it, up to the first zero.
pub fn utf16(b: &[u8]) -> String {
    text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
}
/// Which Windows this is.
/// Live host backdrop blur requires Windows 11 (build 22000+).
pub fn win11() -> bool {
    build() >= 22000
}
/// Which Windows this is.
pub fn build() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0))
}
/// Whether glass can show the windows behind it. Windows 10 needs a call without documentation for that, see `see_behind`.
pub fn live_glass() -> bool {
    win11() || build() >= 19041 && !BLIND.load(Ordering::Relaxed)
}
/// Set when that call has failed.
static BLIND: AtomicBool = AtomicBool::new(false);
/// Let a new window of Windows 10 show what is behind it. Has to come before anything is drawn there. Says whether it worked.
pub fn see_behind(h: isize) -> bool {
    #[repr(C)]
    struct Accent {
        state: i32,
        flags: u32,
        colour: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        which: u32,
        data: *mut Accent,
        size: usize,
    }
    type Set = unsafe extern "system" fn(HWND, *mut Attribute) -> BOOL;
    // WCA_ACCENT_POLICY and ACCENT_ENABLE_HOSTBACKDROP.
    let mut accent = Accent { state: 5, flags: 0, colour: 0, animation: 0 };
    let mut what = Attribute { which: 19, data: &mut accent, size: size_of::<Accent>() };
    let ok = !win11()
        && live_glass()
        && unsafe {
            let set = GetModuleHandleW(w!("user32.dll")).ok().and_then(|m| GetProcAddress(m, s!("SetWindowCompositionAttribute")));
            set.is_some_and(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(f)(hwnd(h), &mut what).as_bool())
        };
    BLIND.store(!ok, Ordering::Relaxed);
    ok
}
pub fn reg_set_text(root: HKEY, path: &str, name: &str, value: &str) -> Result<()> {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2).ok() }
}
pub fn reg_set_u32(root: HKEY, path: &str, name: &str, value: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_DWORD.0, Some(&value as *const _ as _), 4).ok() }
}
pub fn reg_set_bytes(root: HKEY, path: &str, name: &str, value: &[u8]) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_BINARY.0, Some(value.as_ptr() as _), value.len() as u32).ok() }
}
pub fn reg_delete(root: HKEY, path: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name));
    }
}

/// Removes a key and everything in it.
pub fn reg_delete_tree(root: HKEY, path: &str) {
    unsafe {
        let _ = RegDeleteTreeW(root, &HSTRING::from(path));
    }
}
/// The old eight-letter form of a path, which has no spaces; the path itself where there is none.
pub fn short_path(p: &std::path::Path) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
    let long = p.to_string_lossy();
    if n == 0 || n >= b.len() || !long.contains(' ') {
        long.into_owned()
    } else {
        text(&b[..n])
    }
}

/// Whether decimals are written with a comma, as the region settings of Windows have it.
pub fn decimal_comma() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sDecimal").is_some_and(|d| d == ",")
}
/// Whether points part the thousands of a number there.
pub fn thousand_points() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sThousand").is_some_and(|d| d == ".")
}

/// What the region settings of Windows say about something, with the changes the user made to them.
fn region(what: u32) -> String {
    let mut b = [0u16; 80];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut b)) };
    text(&b)
}
/// The first of the ten digits Windows writes the numbers of a language with, if that is the one of the region. Arabic has
/// others in Egypt than in Morocco.
pub fn zero_digit(language: &str) -> Option<char> {
    if region(LOCALE_SISO639LANGNAME) != language {
        return None;
    }
    let plain = region(LOCALE_IDIGITSUBSTITUTION) == "1";
    region(LOCALE_SNATIVEDIGITS).chars().next().map(|c| if plain { '0' } else { c })
}

/// The day a week begins with where the user is: 0 = Monday … 6 = Sunday.
pub fn first_day() -> usize {
    region(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0)
}

/// A date the way Windows writes it on its own taskbar, with the changes the user made to that.
pub fn short_date(d: smooth_core::date::Date) -> String {
    let day = SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDay: d.d as u16, ..Default::default() };
    let mut b = [0u16; 128];
    unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&day), PCWSTR::null(), Some(&mut b), PCWSTR::null()) };
    text(&b)
}

/// Choices the user made in Windows that the shell follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub h24: bool,
    /// The language Windows is in, one of `i18n::locales`.
    pub language: &'static str,
    /// The accent colour of Windows as `0xrrggbb`. Programs with moving wallpapers can keep it in step with the picture.
    pub accent: Option<u32>,
}
/// The language Windows shows itself in, such as `pl-PL`. The region is set on its own there and says nothing about it.
fn ui_language() -> String {
    language_name(unsafe { GetUserDefaultUILanguage() })
}
fn language_name(id: u16) -> String {
    let mut name = [0u16; 85];
    unsafe { LCIDToLocaleName(id as u32, Some(&mut name), 0) };
    text(&name)
}
/// The languages of the keyboards the user can switch between.
pub fn typed_languages() -> Vec<String> {
    let mut all = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 32];
    let n = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList(Some(&mut all)) };
    all.iter().take(n.max(0) as usize).map(|k| language_name(k.0 as usize as u16)).collect()
}
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Whether Windows and the apps are dark, and not only one of them.
pub fn all_dark() -> bool {
    ["SystemUsesLightTheme", "AppsUseLightTheme"].iter().all(|v| reg_u32(HKEY_CURRENT_USER, PERSONALIZE, v) == Some(0))
}
/// Make Windows and the apps dark or light, and tell them. That waits for each of them, so it needs a thread.
pub fn set_all_dark(dark: bool) {
    for v in ["SystemUsesLightTheme", "AppsUseLightTheme"] {
        let _ = reg_set_u32(HKEY_CURRENT_USER, PERSONALIZE, v, !dark as u32);
    }
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None) };
}

/// The colours of the contrast theme, while one is on.
pub fn contrast() -> Option<Contrast> {
    unsafe {
        let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some(&mut h as *mut _ as _), Default::default()).ok()?;
        // Kept as 0x00bbggrr.
        let c = |i| rgb(GetSysColor(i).swap_bytes() >> 8);
        h.dwFlags.contains(HCF_HIGHCONTRASTON).then(|| Contrast {
            window: c(COLOR_WINDOW),
            text: c(COLOR_WINDOWTEXT),
            highlight: c(COLOR_HIGHLIGHT),
            highlight_text: c(COLOR_HIGHLIGHTTEXT),
            link: c(COLOR_HOTLIGHT),
        })
    }
}
pub fn system_look() -> SystemLook {
    unsafe {
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
        let h24 = reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sShortTime").is_none_or(|f| f.contains('H'));
        SystemLook {
            dark: reg_u32(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme") != Some(1),
            transparency: reg_u32(HKEY_CURRENT_USER, PERSONALIZE, "EnableTransparency") != Some(0),
            animations: anim.as_bool(),
            h24,
            language: smooth_core::i18n::detect(&ui_language()),
            // Kept as 0xaabbggrr.
            accent: reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor").map(|c| c.swap_bytes() >> 8),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: isize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub primary: bool,
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(l.0 as *mut Vec<Monitor>);
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() {
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let r = i.monitorInfo.rcMonitor;
                out.push(Monitor {
                    id: m.0 as isize,
                    name: text(&i.szDevice),
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    scale: dx as f32 / 96.0,
                    primary: i.monitorInfo.dwFlags & 1 != 0,
                });
            }
            true.into()
        }
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.x, m.y));
    v
}
/// What a monitor is called.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorName {
    /// Names the device and where it is plugged in. Unlike `Monitor::name` it survives a restart.
    pub path: String,
    /// The one it gives itself. Empty when it does not, as with many built-in ones.
    pub label: String,
}
/// By `Monitor::name`. Those that Windows says nothing about are missing.
pub fn monitor_names() -> HashMap<String, MonitorName> {
    let mut out = HashMap::new();
    unsafe {
        let mut paths = vec![];
        // One may be plugged in between the two calls.
        for _ in 0..3 {
            let (mut np, mut nm) = (0, 0);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
                return out;
            }
            paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let e = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None);
            paths.truncate(if e.is_ok() { np as usize } else { 0 });
            if e != ERROR_INSUFFICIENT_BUFFER {
                break;
            }
        }
        for p in &paths {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            s.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            (s.header.adapterId, s.header.id) = (p.sourceInfo.adapterId, p.sourceInfo.id);
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            (t.header.adapterId, t.header.id) = (p.targetInfo.adapterId, p.targetInfo.id);
            if DisplayConfigGetDeviceInfo(&mut s.header) == 0 && DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
                let path = text(&t.monitorDevicePath);
                if !path.is_empty() {
                    // Of two that show the same picture the first speaks for both.
                    out.entry(text(&s.viewGdiDeviceName)).or_insert(MonitorName { path, label: text(&t.monitorFriendlyDeviceName).trim().to_owned() });
                }
            }
        }
    }
    out
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
/// Whether a key was pressed since this was last asked, whoever has the keyboard.
pub fn pressed(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) != 0 }
}
pub fn monitor_at(x: i32, y: i32) -> isize {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Open anything the shell can open: a path, a link, `ms-settings:` pages.
pub fn open(target: &str) -> bool {
    run(target, "", false)
}
pub fn run(target: &str, args: &str, admin: bool) -> bool {
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        // Asked without a window of ours in front, Windows takes it for something in the background, and its question
        // waits minimized on the taskbar that is out of sight.
        let owner = admin.then(|| GetForegroundWindow()).filter(|w| crate::wins::pid(*w) == GetCurrentProcessId());
        let r = ShellExecuteW(owner, if admin { w!("runas") } else { w!("open") }, &HSTRING::from(target), &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}
/// Open a file with the program that changes such files.
pub fn edit(path: &str) -> bool {
    unsafe { ShellExecuteW(None, w!("edit"), &HSTRING::from(path), None, None, SW_SHOWNORMAL).0 as isize > 32 }
}
/// The full path of a program that comes with Windows. By its name alone Windows would look next to our own file first,
/// and that may still be in the folder for downloads.
pub fn system(name: &str) -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemDirectoryW(Some(&mut b)) };
    format!("{}\\{name}", text(&b))
}
/// Explorer is the one that lies elsewhere.
pub fn explorer() -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemWindowsDirectoryW(Some(&mut b)) };
    format!("{}\\explorer.exe", text(&b))
}
/// What Win+E opens: Explorer, or the folder of the user where another program has put itself in charge of folders.
pub fn files() -> String {
    let taken = |class: &str| reg_text(HKEY_CLASSES_ROOT, &format!(r"{class}\shell\open\command"), "").is_some_and(|c| !by_explorer(&c));
    let home = std::env::var("USERPROFILE").ok().filter(|p| Path::new(p).is_dir());
    home.filter(|_| taken("Folder") || taken("Directory")).unwrap_or_else(explorer)
}
fn by_explorer(command: &str) -> bool {
    let program = smooth_core::removal::split(command, |p| Path::new(p).is_file()).0.to_lowercase();
    program.is_empty() || program.rsplit(['\\', '/']).next() == Some("explorer.exe")
}
/// Show a file selected in its folder.
pub fn reveal(path: &str) {
    run(&explorer(), &format!("/select,\"{path}\""), false);
}

/// Windows asks before it does this, and says so when it did not work. Blocks, as `recycle` does.
pub fn empty_recycle_bin() {
    for_dialogs();
    unsafe {
        let _ = SHEmptyRecycleBinW(None, None, 0);
    }
}
/// Move files where they can be brought back from. Windows asks whatever it asks in Explorer, above all before they are
/// gone for good, as on many a stick or network drive. `false` if they are still there.
pub fn recycle(files: &[String]) -> bool {
    if files.is_empty() || !files.iter().all(|f| can_go(f)) {
        return false;
    }
    for_dialogs();
    // An empty one ends the list.
    let list: Vec<u16> = files.iter().flat_map(|f| f.encode_utf16().chain([0])).chain([0]).collect();
    let flags = FOF_ALLOWUNDO | FOF_WANTNUKEWARNING;
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(list.as_ptr()), fFlags: flags.0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}
/// Not a whole drive, and nothing that would be looked for in the folder we happen to be in.
fn can_go(file: &str) -> bool {
    let p = Path::new(file);
    p.is_absolute() && p.file_name().is_some()
}
/// The dialogs of Windows want a thread of the old kind.
fn for_dialogs() {
    unsafe {
        CoUninitialize();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Bring a window to the front and give it the keyboard.
pub fn foreground(w: HWND) {
    unsafe {
        let before = GetForegroundWindow();
        if before == w || !IsWindow(Some(w)).as_bool() {
            return;
        }
        // The switcher normally leaves the keyboard with the previous app. Ask as the sender of the last
        // input in that case. Windows can accept the input and still refuse the change of foreground.
        let nothing = [INPUT { r#type: INPUT_MOUSE, ..Default::default() }];
        let request = || SendInput(&nothing, size_of::<INPUT>() as i32) == 1;
        if crate::wins::pid(before) != GetCurrentProcessId() {
            request();
        }
        // Another thread may still be processing a successful request. See wins::Activation::check.
        if SetForegroundWindow(w).as_bool() || GetForegroundWindow() != before {
            return;
        }
        // A key release can race the input above. Renew permission once on refusal.
        if request() && SetForegroundWindow(w).as_bool() {
            return;
        }
        if GetForegroundWindow() == before {
            SwitchToThisWindow(w, true);
        }
    }
}

/// Take over what was changed in the variables of the user and the system. What is started from here gets ours.
pub fn renew_environment() {
    use std::sync::Mutex;
    use windows::Win32::Security::*;
    use windows::Win32::System::Environment::*;
    /// The names from last time, to know which ones are gone since.
    static LAST: Mutex<Vec<String>> = Mutex::new(vec![]);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let vars = unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut t).is_err() {
            return;
        }
        let mut block = std::ptr::null_mut();
        let made = CreateEnvironmentBlock(&mut block, Some(t), false);
        let _ = CloseHandle(t);
        if made.is_err() {
            return;
        }
        let vars = variables(block as *const u16);
        let _ = DestroyEnvironmentBlock(block);
        vars
    };
    let set = |k: &str, v: Option<&str>| unsafe {
        let value = v.map(HSTRING::from);
        let _ = SetEnvironmentVariableW(&HSTRING::from(k), value.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())));
    };
    for k in last.iter().filter(|k| !vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(k))) {
        set(k, None);
    }
    for (k, v) in &vars {
        set(k, Some(v));
    }
    *last = vars.into_iter().map(|(k, _)| k).collect();
}
/// Takes apart lines of `NAME=value`, each with a zero at its end and an empty one after the last.
///
/// # Safety
/// `p` has to point at such a block.
unsafe fn variables(mut p: *const u16) -> Vec<(String, String)> {
    let mut out = vec![];
    unsafe {
        while *p != 0 {
            let start = PCWSTR(p);
            let line = start.as_wide();
            p = p.add(line.len() + 1);
            // The folder of each drive is kept under names that begin with the sign itself.
            if let Some((k, v)) = String::from_utf16_lossy(line).split_once('=').filter(|(k, _)| !k.is_empty()) {
                out.push((k.into(), v.into()));
            }
        }
    }
    out
}

pub fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        f();
    });
    if let Err(e) = r {
        eprintln!("cannot start a thread: {e}");
    }
}

/// Ends the thread this runs on, here and now. What it holds stays as it is.
pub fn end_thread() -> ! {
    unsafe { ExitThread(0) }
}
/// Ends the program, here and now, without the goodbyes of the libraries: after a panic nobody knows what state they are in.
pub fn end_process(code: u32) -> ! {
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::abort()
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
/// When a process has begun, if it is still running.
pub fn started(pid: u32) -> Option<SystemTime> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut from, mut to, mut kernel, mut user) = Default::default();
        let r = GetProcessTimes(p, &mut from, &mut to, &mut kernel, &mut user);
        // Somebody may still hold on to one that has ended.
        let mut code = 0;
        let ended = GetExitCodeProcess(p, &mut code).is_err() || code != STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(p);
        r.ok()?;
        if ended {
            return None;
        }
        let t = (from.dwHighDateTime as u64) << 32 | from.dwLowDateTime as u64;
        UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(t.checked_sub(EPOCH as u64 * 10_000_000)? * 100))
    }
}
/// A process, the one that started it, and so on. Ends before Explorer, which starts most programs and
/// has windows of its own.
pub fn ancestry(pid: u32) -> Vec<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = std::collections::HashMap::new();
    unsafe {
        if let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(s, &mut e).is_ok();
            while more {
                if !text(&e.szExeFile).eq_ignore_ascii_case("explorer.exe") {
                    all.insert(e.th32ProcessID, e.th32ParentProcessID);
                }
                more = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
    }
    // Numbers are used again, so this could go in circles: each is taken out.
    let (mut out, mut at) = (vec![], pid);
    while let Some(parent) = all.remove(&at) {
        out.push(at);
        at = parent;
    }
    out
}
/// SHA-256 in small hexadecimal letters; empty if Windows cannot say.
pub fn sha256(b: &[u8]) -> String {
    use windows::Win32::Security::Cryptography::*;
    let mut sum = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut sum) }.is_ok();
    sum.iter().filter(|_| ok).map(|b| format!("{b:02x}")).collect()
}
pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

pub(crate) fn last_input() -> Option<u32> {
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut i).as_bool().then_some(i.dwTime)
    }
}
/// Seconds since the last key press or mouse move.
pub fn idle_seconds() -> u32 {
    let last = last_input().unwrap_or(0);
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(last) / 1000
}

pub fn user_name() -> String {
    use windows::Win32::Security::Authentication::Identity::*;
    unsafe {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if GetUserNameExW(NameDisplay, Some(PWSTR(b.as_mut_ptr())), &mut n) && n > 0 {
            return text(&b);
        }
    }
    std::env::var("USERNAME").unwrap_or_default()
}

/// The picture of the account, if one was ever chosen. Windows keeps it as files of several sizes.
pub fn account_picture() -> Option<String> {
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{}", own_sid()?);
    ["Image192", "Image208", "Image240", "Image448", "Image96"].into_iter().filter_map(|n| reg_text(HKEY_LOCAL_MACHINE, &key, n)).find(|p| Path::new(p).is_file())
}
/// The number of the account, the way the registry writes it.
fn own_sid() -> Option<String> {
    use windows::Win32::Security::*;
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        // As long as the longest one there can be.
        let mut b = [0u64; 16];
        let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut 0);
        let _ = CloseHandle(t);
        r.ok()?;
        let sid = (*(b.as_ptr() as *const TOKEN_USER)).User.Sid;
        let who = (*GetSidIdentifierAuthority(sid)).Value.iter().fold(0, |n, b| n << 8 | *b as u64);
        let parts = (0..*GetSidSubAuthorityCount(sid) as u32).map(|i| *GetSidSubAuthority(sid, i));
        Some(parts.fold(format!("S-1-{who}"), |s, p| format!("{s}-{p}")))
    }
}

pub mod session {
    //! Lock, sleep, hibernate, sign out, restart, shut down.
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::*;
    use windows::Win32::System::Power::*;
    use windows::Win32::System::Shutdown::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const HIBERFILE_REDUCED: u8 = 1;

    pub fn lock() {
        unsafe {
            let _ = LockWorkStation();
        }
    }
    pub fn sign_out() {
        unsafe {
            let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    fn allow() -> Result<()> {
        unsafe {
            let mut t = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t)?;
            let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
            p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let r = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None);
            let _ = CloseHandle(t);
            r
        }
    }
    /// Whether the computer sleeps in Modern Standby. Such a one refuses to be suspended: it sleeps as soon as its screens
    /// are off.
    fn modern_standby() -> bool {
        let mut can = SYSTEM_POWER_CAPABILITIES::default();
        unsafe { GetPwrCapabilities(&mut can) && can.AoAc && !can.SystemS3 }
    }
    pub fn sleep() {
        let _ = allow();
        std::thread::spawn(|| unsafe {
            if !modern_standby() {
                SetSuspendState(false, false, false);
                return;
            }
            // The hand is still on the mouse, and moving it would switch the screens on again.
            std::thread::sleep(std::time::Duration::from_millis(700));
            // Any window that leaves the answer to Windows will do.
            if let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) {
                SendMessageW(h, WM_SYSCOMMAND, Some(WPARAM(SC_MONITORPOWER as usize)), Some(LPARAM(2)));
                let _ = DestroyWindow(h);
            }
        });
    }
    pub fn hibernate() {
        let _ = allow();
        std::thread::spawn(|| unsafe { SetSuspendState(true, false, false) });
    }
    /// Whether Windows can do it, and nobody has taken it out of the power menu of Windows.
    pub fn can_hibernate() -> bool {
        const MENU: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FlyoutMenuSettings";
        let mut c = SYSTEM_POWER_CAPABILITIES::default();
        // The small file is only good for a fast start.
        let able = unsafe { GetPwrCapabilities(&mut c) } && c.SystemS4 && c.HiberFilePresent && c.HiberFileType != HIBERFILE_REDUCED;
        able && super::reg_u32(super::HKEY_LOCAL_MACHINE, MENU, "ShowHibernateOption") != Some(0)
    }
    /// With `recovery`, Windows shows its recovery options before it starts again.
    pub fn restart(recovery: bool) {
        let _ = allow();
        let how = EWX_REBOOT | EWX_RESTARTAPPS;
        unsafe {
            let _ = ExitWindowsEx(if recovery { how | EWX_BOOTOPTIONS } else { how }, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    pub fn shut_down() {
        let _ = allow();
        unsafe {
            let _ = ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED);
        }
    }
}

/// Maps a Simplified or Traditional Chinese character to its uppercase ASCII pinyin initial (`'A'..='Z'`),
/// returning `None` for non-CJK characters or rare characters outside GB2312 Level-1.
pub fn pinyin_initial(c: char) -> Option<char> {
    if !('\u{4E00}'..='\u{9FFF}').contains(&c) && !('\u{3400}'..='\u{4DBF}').contains(&c) {
        return None;
    }
    let simplified = simplify_chinese(&c.to_string());
    let wide: Vec<u16> = simplified.chars().next().unwrap_or(c).encode_utf16(&mut [0u16; 2]).to_vec();
    let mut out = [0u8; 4];
    let n = unsafe { WideCharToMultiByte(936, 0, &wide, Some(&mut out), None, None) };
    if n != 2 || !(0xA1..=0xFE).contains(&out[1]) {
        return None;
    }
    let code = u16::from_be_bytes([out[0], out[1]]);
    if !(0xB0A1..=0xD7F9).contains(&code) {
        return None;
    }
    const BOUNDS: [(u16, char); 23] = [
        (0xB0A1, 'A'),
        (0xB0C5, 'B'),
        (0xB2C1, 'C'),
        (0xB4EE, 'D'),
        (0xB6EA, 'E'),
        (0xB7A2, 'F'),
        (0xB8C1, 'G'),
        (0xB9FE, 'H'),
        (0xBBF7, 'J'),
        (0xBFA6, 'K'),
        (0xC0AC, 'L'),
        (0xC2E8, 'M'),
        (0xC4C3, 'N'),
        (0xC5B6, 'O'),
        (0xC5BE, 'P'),
        (0xC6DA, 'Q'),
        (0xC8BB, 'R'),
        (0xC8F6, 'S'),
        (0xCBFA, 'T'),
        (0xCDDA, 'W'),
        (0xCEF4, 'X'),
        (0xD1B9, 'Y'),
        (0xD4D1, 'Z'),
    ];
    let idx = BOUNDS.partition_point(|&(start, _)| start <= code).checked_sub(1)?;
    Some(BOUNDS[idx].1)
}

/// Maps Traditional Chinese characters to Simplified Chinese using Windows NLS, leaving other scripts intact.
pub fn simplify_chinese(s: &str) -> String {
    if s.is_ascii() {
        return s.to_owned();
    }
    let src: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        let len = LCMapStringEx(w!("zh-CN"), LCMAP_SIMPLIFIED_CHINESE, &src, None, None, None, LPARAM(0));
        if len <= 0 {
            return s.to_owned();
        }
        let mut dst = vec![0u16; len as usize];
        let written = LCMapStringEx(w!("zh-CN"), LCMAP_SIMPLIFIED_CHINESE, &src, Some(&mut dst), None, None, LPARAM(0));
        if written <= 0 {
            return s.to_owned();
        }
        String::from_utf16_lossy(&dst[..written as usize])
    }
}

/// Hand memory that was freed, but kept at hand by the heaps, back to the system.
pub fn give_back() {
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::SystemServices::*;
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of_val(&how));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_whole_drive_goes_to_the_recycle_bin() {
        assert!([r"C:\a.txt", r"D:\Old things\", r"\\server\share\a.txt"].iter().all(|f| super::can_go(f)));
        assert!(![r"D:\", "D:", r"\\server\share", r"\\server\share\", "a.txt", r"\a.txt", r"D:\a\..", ""].iter().any(|f| super::can_go(f)));
    }
    #[test]
    fn a_file_that_is_too_long_is_not_read() {
        let p = std::env::temp_dir().join(format!("smooth-read-{}", std::process::id()));
        std::fs::write(&p, "12345").unwrap();
        assert_eq!((super::read_up_to(&p, 5).as_deref(), super::read_up_to(&p, 4)), (Some("12345"), None));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(super::read(&p), None);
    }
    #[test]
    fn the_number_of_the_account_is_the_one_in_the_registry() {
        let sid = super::own_sid().unwrap();
        assert!(!super::reg_keys(super::HKEY_USERS, &sid).is_empty());
    }
    #[test]
    fn knows_the_language_of_windows() {
        let name = super::ui_language();
        assert!(name.len() >= 2 && name.is_ascii(), "{name}");
    }
    #[test]
    fn programs_of_windows_are_where_they_should_be() {
        for f in ["cmd.exe", "taskmgr.exe", "DisplaySwitch.exe", r"WindowsPowerShell\v1.0\powershell.exe"].map(super::system).into_iter().chain([super::explorer()]) {
            assert!(std::path::Path::new(&f).is_absolute() && std::path::Path::new(&f).is_file(), "{f}");
        }
    }
    #[test]
    fn folders_may_belong_to_another_program() {
        for ours in [r"%SystemRoot%\Explorer.exe", r#""C:\Windows\explorer.exe" /root,"%1""#, "explorer.exe", ""] {
            assert!(super::by_explorer(ours), "{ours}");
        }
        for other in [r#""C:\Program Files\Arke\arke.exe" "%1""#, r#"D:\Apps\arke.exe "%1""#] {
            assert!(!super::by_explorer(other), "{other}");
        }
    }
    #[test]
    fn sums() {
        assert_eq!(super::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn variables_are_taken_apart() {
        let block: Vec<u16> = "=C:=C:\\x\0PATH=a;b=c\0EMPTY=\0\0".encode_utf16().collect();
        let of = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(unsafe { super::variables(block.as_ptr()) }, [of("PATH", "a;b=c"), of("EMPTY", "")]);
    }
    #[test]
    fn simplifies_traditional_chinese_and_keeps_other_text() {
        assert_eq!(super::simplify_chinese("他比較溫柔"), "他比较温柔");
        assert_eq!(super::simplify_chinese("軌跡 – 周杰倫"), "轨迹 – 周杰伦");
        assert_eq!(super::simplify_chinese("Hello, world! 123"), "Hello, world! 123");
        assert_eq!(super::simplify_chinese(""), "");
    }
    #[test]
    fn pinyin_initial_maps_simplified_and_traditional_chinese() {
        assert_eq!(super::pinyin_initial('微'), Some('W'));
        assert_eq!(super::pinyin_initial('网'), Some('W'));
        assert_eq!(super::pinyin_initial('網'), Some('W'));
        assert_eq!(super::pinyin_initial('剪'), Some('J'));
        assert_eq!(super::pinyin_initial('騰'), Some('T'));
        assert_eq!(super::pinyin_initial('爱'), Some('A'));
        assert_eq!(super::pinyin_initial('桌'), Some('Z'));
        assert_eq!(super::pinyin_initial('A'), None);
        assert_eq!(super::pinyin_initial('7'), None);
        // GBK/4 extension Hanzi with lead byte 0xB0..=0xD7 and trail byte < 0xA1 must NOT map to a random letter.
        let mut gbk4_checked = 0;
        for cp in 0x4E00u32..=0x9FFF {
            let Some(ch) = char::from_u32(cp) else { continue };
            let simplified = super::simplify_chinese(&ch.to_string());
            let c = simplified.chars().next().unwrap_or(ch);
            let wide: Vec<u16> = c.encode_utf16(&mut [0u16; 2]).to_vec();
            let mut out = [0u8; 4];
            let n = unsafe { super::WideCharToMultiByte(936, 0, &wide, Some(&mut out), None, None) };
            if n == 2 && (0xB0..=0xD7).contains(&out[0]) && out[1] < 0xA1 {
                assert_eq!(super::pinyin_initial(ch), None, "GBK/4 char {ch} (0x{:02X}{:02X}) must return None", out[0], out[1]);
                gbk4_checked += 1;
            }
        }
        assert!(gbk4_checked > 100, "expected GBK/4 test coverage, checked {gbk4_checked}");
    }
    #[test]
    fn migrate_dir_copies_once_without_deleting_source_or_overwriting_target() {
        let base = std::env::temp_dir().join(format!("smooth-i-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("Smooth U");
        let dst = base.join("Smooth-I");
        std::fs::create_dir_all(src.join("calendars")).unwrap();
        std::fs::write(src.join("config.toml"), "ok = true").unwrap();
        std::fs::write(src.join("calendars").join("a.ics"), "VCALENDAR").unwrap();

        // Existing stale staging directory is cleared cleanly before migrating.
        let staging = base.join("Smooth-I.migrating");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("stale.tmp"), "old").unwrap();

        super::migrate_dir(&src, &dst).unwrap();
        assert!(!staging.exists(), "staging folder should be renamed away");
        assert!(!dst.join("stale.tmp").exists(), "stale files must not survive");
        assert_eq!(std::fs::read_to_string(dst.join("config.toml")).unwrap(), "ok = true");
        assert_eq!(std::fs::read_to_string(dst.join("calendars").join("a.ics")).unwrap(), "VCALENDAR");
        assert!(src.join("config.toml").exists());

        // Existing destination must not be overwritten.
        std::fs::write(dst.join("config.toml"), "ok = false").unwrap();
        super::migrate_dir(&src, &dst).unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("config.toml")).unwrap(), "ok = false");

        let _ = std::fs::remove_dir_all(&base);
    }
}
