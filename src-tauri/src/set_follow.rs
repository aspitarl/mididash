/*
 * Follow the Ableton Live set: watch Live's window title and tell the frontend the set name.
 * The frontend saves the current project and opens <set>.json from the same folder.
 * Title parsing is ported from harmkit (elation-station harmkit/src/presets.rs).
 */

use crate::app;

pub const EVT_ABLETON_SET: &str = "ableton-set";

/// The last set name seen, so the frontend can ask for it at startup (the first event may come
/// before the window listens).
static CURRENT_SET: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn current_set() -> String {
    CURRENT_SET.lock().map(|s| s.clone()).unwrap_or_default()
}

/// The set name in a Live window title: "<set>[*] - Ableton Live 12 Suite" (also the older
/// "Ableton Live 12 Suite - <set>"). A trailing "*" (unsaved) and a " [project]" suffix are dropped.
pub fn set_name_from_title(title: &str) -> Option<String> {
    let t = title.trim();
    let set = if let Some(idx) = t.find(" - Ableton Live") {
        &t[..idx]
    } else {
        let rest = t.strip_prefix("Ableton Live")?;
        rest.split_once(" - ")?.1
    };
    let set = set.split(" [").next().unwrap_or(set);
    let set = set.trim().trim_end_matches('*').trim();
    if set.is_empty() { None } else { Some(set.to_string()) }
}

/// Window titles of Ableton Live processes in `tasklist /v /fo csv /nh` output.
pub fn ableton_titles_from_tasklist(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix('"')?.strip_suffix('"')?;
            let fields: Vec<&str> = line.split("\",\"").collect();
            if fields.len() < 9 || !fields[0].starts_with("Ableton Live") {
                return None;
            }
            let title = fields[8].trim();
            if title.is_empty() || title == "N/A" { None } else { Some(title.to_string()) }
        })
        .collect()
}

/// The set name in a list of window titles: the first one that is a Live main window. Nothing may
/// follow Live's own name, so a browser tab "Docs - Ableton Live 12 Suite - Firefox" doesn't count.
/// Same rule as harmkit's `set_from_window_titles`.
pub fn set_from_window_titles(titles: &[String]) -> Option<String> {
    titles.iter().find_map(|t| {
        let idx = t.find(" - Ableton Live")?;
        let rest = &t[idx + 3..];
        let rest = rest.split(" [").next().unwrap_or(rest);
        if rest.contains(" - ") {
            return None;
        }
        set_name_from_title(t)
    })
}

/// Titles of the visible top-level windows (EnumWindows: well under a millisecond; `tasklist /v`
/// took 10-30 s on Lee's PCs, 2026-12-15).
#[cfg(windows)]
pub fn visible_window_titles() -> Vec<String> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible};
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive for the whole EnumWindows call.
        let titles = &mut *(lparam as *mut Vec<String>);
        if IsWindowVisible(hwnd) != 0 {
            let len = GetWindowTextLengthW(hwnd);
            if len > 0 {
                let mut buf = vec![0u16; len as usize + 1];
                let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                if n > 0 {
                    titles.push(String::from_utf16_lossy(&buf[..n as usize]));
                }
            }
        }
        1
    }
    let mut titles: Vec<String> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), &mut titles as *mut Vec<String> as LPARAM);
    }
    titles
}

/// Read Live's window title once a second and emit EVT_ABLETON_SET when the set changes.
/// Windows only; elsewhere it does nothing.
pub fn spawn_watcher() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        let mut last: Option<String> = None;
        loop {
            if let Some(name) = set_from_window_titles(&visible_window_titles()) {
                if last.as_deref() != Some(name.as_str()) {
                    last = Some(name.clone());
                    if let Ok(mut cur) = CURRENT_SET.lock() {
                        *cur = name.clone();
                    }
                    app::emit(EVT_ABLETON_SET, name);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_set_name_from_live_12_titles() {
        assert_eq!(set_name_from_title("Funky Bass - Ableton Live 12 Suite").as_deref(), Some("Funky Bass"));
        assert_eq!(set_name_from_title("Funky Bass* - Ableton Live 12 Suite").as_deref(), Some("Funky Bass"));
        assert_eq!(set_name_from_title("A - B - Ableton Live 12 Suite").as_deref(), Some("A - B"));
        assert_eq!(set_name_from_title("Ableton Live 12 Suite - Old Order").as_deref(), Some("Old Order"));
        assert_eq!(set_name_from_title("Notepad"), None);
    }

    #[test]
    fn set_from_window_titles_takes_live_main_windows_only() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(set_from_window_titles(&t(&["Inbox - Mail", "Severance - Ableton Live 12 Suite"])).as_deref(), Some("Severance"));
        assert_eq!(set_from_window_titles(&t(&["Docs - Ableton Live 12 Suite - Google Chrome"])), None);
        assert_eq!(set_from_window_titles(&t(&["Sands - v2 - Ableton Live 12 Suite"])).as_deref(), Some("Sands - v2"));
    }

    #[test]
    fn finds_live_titles_in_tasklist_output() {
        let out = "\"Ableton Live 12 Suite.exe\",\"123\",\"Console\",\"1\",\"900,000 K\",\"Running\",\"PC\\\\Lee\",\"0:10:00\",\"Sands of Meditation* - Ableton Live 12 Suite\"\n\
                   \"notepad.exe\",\"5\",\"Console\",\"1\",\"9 K\",\"Running\",\"PC\\\\Lee\",\"0:00:01\",\"x.txt - Notepad\"\n";
        let titles = ableton_titles_from_tasklist(out);
        assert_eq!(titles, vec!["Sands of Meditation* - Ableton Live 12 Suite".to_string()]);
        assert_eq!(set_name_from_title(&titles[0]).as_deref(), Some("Sands of Meditation"));
    }
}
