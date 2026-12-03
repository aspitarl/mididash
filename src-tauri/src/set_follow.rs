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

/// Poll Live's window title every 2 seconds and emit EVT_ABLETON_SET when the set changes.
/// Windows only; elsewhere it does nothing.
pub fn spawn_watcher() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut last: Option<String> = None;
        loop {
            let output = std::process::Command::new("tasklist")
                .args(["/v", "/fo", "csv", "/nh", "/fi", "imagename eq Ableton*"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            if let Ok(out) = output {
                let text = String::from_utf8_lossy(&out.stdout);
                let set = ableton_titles_from_tasklist(&text)
                    .iter()
                    .find_map(|t| set_name_from_title(t));
                if let Some(name) = set {
                    if last.as_deref() != Some(name.as_str()) {
                        last = Some(name.clone());
                        if let Ok(mut cur) = CURRENT_SET.lock() {
                            *cur = name.clone();
                        }
                        app::emit(EVT_ABLETON_SET, name);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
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
    fn finds_live_titles_in_tasklist_output() {
        let out = "\"Ableton Live 12 Suite.exe\",\"123\",\"Console\",\"1\",\"900,000 K\",\"Running\",\"PC\\\\Lee\",\"0:10:00\",\"Sands of Meditation* - Ableton Live 12 Suite\"\n\
                   \"notepad.exe\",\"5\",\"Console\",\"1\",\"9 K\",\"Running\",\"PC\\\\Lee\",\"0:00:01\",\"x.txt - Notepad\"\n";
        let titles = ableton_titles_from_tasklist(out);
        assert_eq!(titles, vec!["Sands of Meditation* - Ableton Live 12 Suite".to_string()]);
        assert_eq!(set_name_from_title(&titles[0]).as_deref(), Some("Sands of Meditation"));
    }
}
