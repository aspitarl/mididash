use serde::{Deserialize, Serialize};
use serde_json::{Error, Value};
use std::collections::HashMap;
use std::error::Error as StdErr;
use crate::devices::device::Device;

/*
 * Guider: forces notes into a scale.
 *
 * Ports: in "*" (notes and everything else, passed through), in "scale" (scale messages), out "*".
 * Scale messages on the "scale" port: CC on channel 16 (status 0xBF)
 *   CC 118 = root pitch class (0-11)
 *   CC 119 = scale intervals 0-5 relative to the root, bit i = interval i
 *   CC 120 = scale intervals 6-11 relative to the root, bit i = interval i + 6; commits root and intervals
 * Note-offs release the note that the note-on was mapped to, even if the scale changed in between.
 *
 * Mono (off by default): one note per channel, last key wins. Releasing the newest key brings back
 * the most recent key still held, snapped to the current scale. Releasing an older key is silent.
 */

pub const SCALE_CHANNEL: u8 = 15; // MIDI channel 16
pub const CC_ROOT: u8 = 118;
pub const CC_MASK_LO: u8 = 119;
pub const CC_MASK_HI: u8 = 120;
pub const PORT_SCALE: &str = "scale";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Snap {
    Down,
    Up,
    Nearest,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GuiderSettings {
    pub root: u8,
    /// 12 bits, bit i set = interval i above the root is in the scale. 0 = pass notes through.
    pub intervals: u16,
    pub snap: Snap,
    #[serde(default)]
    pub mono: bool,
}

#[derive(Serialize)]
pub struct Guider {
    pub id: String,
    pub class: String,
    pub root: u8,
    pub intervals: u16,
    pub snap: Snap,
    pub mono: bool,
    #[serde(skip_serializing)]
    pending_root: u8,
    #[serde(skip_serializing)]
    pending_lo: u16,
    /// (channel, input note) -> output note it was sent as
    #[serde(skip_serializing)]
    held: HashMap<(u8, u8), u8>,
    /// how many held keys sound each (channel, output note)
    #[serde(skip_serializing)]
    sounding: HashMap<(u8, u8), u32>,
    /// mono: keys held per channel, oldest first, with their velocity
    #[serde(skip_serializing)]
    mono_stack: HashMap<u8, Vec<(u8, u8)>>,
    /// mono: the note sounding per channel
    #[serde(skip_serializing)]
    mono_sounding: HashMap<u8, u8>,
    /// note-offs to send before the next output, after a mono on/off switch
    #[serde(skip_serializing)]
    pending_out: Vec<Vec<u8>>,
}

/// Natural minor, the default (matches the Ableton Scale devices in the sets).
pub const MINOR: u16 = 0b0101_1010_1101; // intervals 0 2 3 5 7 8 10

impl Guider {
    pub fn new(id: &str) -> Self {
        Guider {
            id: String::from(id),
            class: String::from("guider"),
            root: 0,
            intervals: MINOR,
            snap: Snap::Down,
            mono: false,
            pending_root: 0,
            pending_lo: MINOR & 0x3F,
            held: HashMap::new(),
            sounding: HashMap::new(),
            mono_stack: HashMap::new(),
            mono_sounding: HashMap::new(),
            pending_out: vec![],
        }
    }

    /// Note-offs for everything sounding, and forget all held keys.
    fn release_all(&mut self) -> Vec<Vec<u8>> {
        let mut offs: Vec<Vec<u8>> = self.sounding.keys().map(|&(ch, n)| vec![0x80 | ch, n, 0]).collect();
        offs.extend(self.mono_sounding.iter().map(|(&ch, &n)| vec![0x80 | ch, n, 0]));
        offs.sort();
        self.held.clear();
        self.sounding.clear();
        self.mono_stack.clear();
        self.mono_sounding.clear();
        offs
    }

    fn mono_on(&mut self, status: u8, key: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let stack = self.mono_stack.entry(ch).or_default();
        stack.retain(|&(k, _)| k != key);
        stack.push((key, vel));
        let mut out = vec![];
        if let Some(prev) = self.mono_sounding.remove(&ch) {
            out.push(("*".to_string(), vec![0x80 | ch, prev, 0]));
        }
        let mapped = self.snap_note(key);
        self.mono_sounding.insert(ch, mapped);
        out.push(("*".to_string(), vec![status, mapped, vel]));
        out
    }

    fn mono_off(&mut self, status: u8, key: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let Some(stack) = self.mono_stack.get_mut(&ch) else { return vec![] };
        let Some(pos) = stack.iter().position(|&(k, _)| k == key) else { return vec![] };
        let was_newest = pos + 1 == stack.len();
        stack.remove(pos);
        if !was_newest {
            return vec![];
        }
        let back = stack.last().copied();
        let mut out = vec![];
        if let Some(m) = self.mono_sounding.remove(&ch) {
            out.push(("*".to_string(), vec![status, m, vel]));
        }
        if let Some((k, v)) = back {
            let mapped = self.snap_note(k);
            self.mono_sounding.insert(ch, mapped);
            out.push(("*".to_string(), vec![0x90 | ch, mapped, v]));
        }
        out
    }

    fn in_scale(&self, note: i32) -> bool {
        let interval = (note - self.root as i32).rem_euclid(12);
        self.intervals & (1 << interval) != 0
    }

    /// Map a note into the scale. Notes in the scale, and all notes when the scale is empty, are unchanged.
    pub fn snap_note(&self, note: u8) -> u8 {
        let n = note as i32;
        if self.intervals & 0x0FFF == 0 || self.in_scale(n) {
            return note;
        }
        let down = (1..12).map(|d| n - d).find(|&m| self.in_scale(m));
        let up = (1..12).map(|d| n + d).find(|&m| self.in_scale(m));
        let pick = match self.snap {
            Snap::Down => down.filter(|&m| m >= 0).or(up),
            Snap::Up => up.filter(|&m| m <= 127).or(down),
            Snap::Nearest => match (down, up) {
                (Some(d), Some(u)) => if u - n < n - d { Some(u) } else { Some(d) },
                (d, u) => d.or(u),
            },
        };
        let m = pick.unwrap_or(n);
        if (0..=127).contains(&m) { m as u8 } else { note }
    }

    fn on_scale_message(&mut self, bytes: &[u8]) {
        if bytes.len() != 3 || bytes[0] != 0xB0 | SCALE_CHANNEL {
            return;
        }
        let value = bytes[2] as u16;
        match bytes[1] {
            CC_ROOT => self.pending_root = (value % 12) as u8,
            CC_MASK_LO => self.pending_lo = value & 0x3F,
            CC_MASK_HI => {
                self.root = self.pending_root;
                self.intervals = self.pending_lo | ((value & 0x3F) << 6);
            }
            _ => {}
        }
    }

    fn note_on(&mut self, status: u8, note: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let mut out = vec![];
        // a repeated note-on for a key already held: release its old mapping first
        out.extend(self.note_off(0x80 | ch, note, 0));
        let mapped = self.snap_note(note);
        self.held.insert((ch, note), mapped);
        let count = self.sounding.entry((ch, mapped)).or_insert(0);
        *count += 1;
        if *count == 1 {
            out.push(("*".to_string(), vec![status, mapped, vel]));
        }
        out
    }

    fn note_off(&mut self, status: u8, note: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let Some(mapped) = self.held.remove(&(ch, note)) else {
            return vec![];
        };
        if let Some(count) = self.sounding.get_mut(&(ch, mapped)) {
            *count -= 1;
            if *count == 0 {
                self.sounding.remove(&(ch, mapped));
                return vec![("*".to_string(), vec![status, mapped, vel])];
            }
        }
        vec![]
    }
}

impl Device for Guider {
    fn get_id(&self) -> &str { &self.id }
    fn get_class(&self) -> &str { &self.class }
    fn destroy(&mut self) {}
    fn get_data(&mut self, _key: String) -> Result<Option<Value>, String> { Ok(None) }

    fn set_data(&mut self, key: String, data: Value) -> Result<(), String> {
        if key == "settings" {
            let s: GuiderSettings = serde_json::from_value(data)
                .map_err(|err| format!("Failed to deserialize guider settings {}", err))?;
            self.root = s.root % 12;
            self.intervals = s.intervals & 0x0FFF;
            self.snap = s.snap;
            if s.mono != self.mono {
                let offs = self.release_all();
                self.pending_out.extend(offs);
                self.mono = s.mono;
            }
            self.pending_root = self.root;
            self.pending_lo = self.intervals & 0x3F;
        }
        Ok(())
    }

    fn delete_data(&mut self, _key: String) -> Result<(), String> { Ok(()) }
    fn init(&mut self) -> Result<(), Box<dyn StdErr>> { Ok(()) }

    fn serialize(&self) -> Result<Value, Error> {
        serde_json::to_value(self)
    }

    fn process(
        &mut self,
        bytes: &Vec<u8>,
        _from: &str,
        _to: &str,
        _from_port: &str,
        to_port: &str
    ) -> Vec<(String, Vec<u8>)> {
        if to_port == PORT_SCALE {
            self.on_scale_message(bytes);
            return vec![];
        }
        let mut out: Vec<(String, Vec<u8>)> = self.pending_out.drain(..).map(|b| ("*".to_string(), b)).collect();
        out.extend(self.route(bytes));
        out
    }
}

impl Guider {
    fn route(&mut self, bytes: &Vec<u8>) -> Vec<(String, Vec<u8>)> {
        if bytes.len() == 3 && self.mono {
            let kind = bytes[0] & 0xF0;
            let ch = bytes[0] & 0x0F;
            match kind {
                0x90 if bytes[2] > 0 => return self.mono_on(bytes[0], bytes[1], bytes[2]),
                0x90 | 0x80 => return self.mono_off(bytes[0], bytes[1], bytes[2]),
                0xA0 => {
                    // aftertouch only from the newest key, on the sounding note
                    let newest = self.mono_stack.get(&ch).and_then(|s| s.last()).map(|&(k, _)| k);
                    return match (newest, self.mono_sounding.get(&ch)) {
                        (Some(k), Some(&m)) if k == bytes[1] => vec![("*".to_string(), vec![bytes[0], m, bytes[2]])],
                        _ => vec![],
                    };
                }
                _ => {}
            }
        }
        if bytes.len() == 3 {
            let kind = bytes[0] & 0xF0;
            let ch = bytes[0] & 0x0F;
            match kind {
                0x90 if bytes[2] > 0 => return self.note_on(bytes[0], bytes[1], bytes[2]),
                0x90 | 0x80 => return self.note_off(bytes[0], bytes[1], bytes[2]),
                0xA0 => {
                    // poly aftertouch follows the key's mapped note
                    let mapped = self.held.get(&(ch, bytes[1])).copied().unwrap_or(bytes[1]);
                    return vec![("*".to_string(), vec![bytes[0], mapped, bytes[2]])];
                }
                _ => {}
            }
        }
        vec![("*".to_string(), bytes.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut Guider, port: &str, bytes: &[u8]) -> Vec<Vec<u8>> {
        g.process(&bytes.to_vec(), "x", "g", "*", port).into_iter().map(|(_, b)| b).collect()
    }

    fn set_scale(g: &mut Guider, root: u8, intervals: u16) {
        run(g, PORT_SCALE, &[0xBF, CC_ROOT, root]);
        run(g, PORT_SCALE, &[0xBF, CC_MASK_LO, (intervals & 0x3F) as u8]);
        run(g, PORT_SCALE, &[0xBF, CC_MASK_HI, (intervals >> 6) as u8]);
    }

    #[test]
    fn default_is_c_minor_snapping_down_like_the_ableton_sets() {
        // the saved Scale device mapping in the sets: 1->0, 4->3, 6->5, 9->8, 11->10
        let g = Guider::new("g");
        let expect = [0, 0, 2, 3, 3, 5, 5, 7, 8, 8, 10, 10];
        for pc in 0..12u8 {
            assert_eq!(g.snap_note(60 + pc) - 60, expect[pc as usize], "pc {}", pc);
        }
    }

    #[test]
    fn snap_up_and_nearest() {
        let mut g = Guider::new("g");
        g.snap = Snap::Up;
        assert_eq!(g.snap_note(61), 62);
        assert_eq!(g.snap_note(71), 72);
        g.snap = Snap::Nearest;
        // C major: C# is 1 from C and 1 from D, ties go down
        g.intervals = 0b1010_1011_0101;
        assert_eq!(g.snap_note(61), 60);
        assert_eq!(g.snap_note(66), 65);
    }

    #[test]
    fn empty_scale_passes_through() {
        let mut g = Guider::new("g");
        g.intervals = 0;
        assert_eq!(g.snap_note(61), 61);
    }

    #[test]
    fn edges_of_the_note_range_stay_valid() {
        let mut g = Guider::new("g");
        g.root = 1; // C# minor: C (note 0) is out of scale and nothing is below it, so it goes up
        assert_eq!(g.snap_note(0), 1);
        // G9 (127) in C# minor is out of scale; snapping up would pass 127, so it goes down
        g.snap = Snap::Up;
        assert_eq!(g.snap_note(127), 126);
    }

    #[test]
    fn scale_message_sets_root_and_intervals_on_commit() {
        let mut g = Guider::new("g");
        // D major: intervals 0 2 4 5 7 9 11
        let major = 0b1010_1011_0101;
        run(&mut g, PORT_SCALE, &[0xBF, CC_ROOT, 2]);
        run(&mut g, PORT_SCALE, &[0xBF, CC_MASK_LO, (major & 0x3F) as u8]);
        assert_eq!(g.root, 0, "nothing applies before CC 120");
        run(&mut g, PORT_SCALE, &[0xBF, CC_MASK_HI, (major >> 6) as u8]);
        assert_eq!((g.root, g.intervals), (2, major));
        assert_eq!(g.snap_note(63), 62); // D# -> D
        assert_eq!(g.snap_note(66), 66); // F# in D major
    }

    #[test]
    fn scale_cc_on_the_main_port_passes_through() {
        let mut g = Guider::new("g");
        assert_eq!(run(&mut g, "*", &[0xBF, CC_ROOT, 2]), vec![vec![0xBF, CC_ROOT, 2]]);
        assert_eq!(g.root, 0);
    }

    #[test]
    fn note_off_releases_the_mapped_note_after_a_scale_change() {
        let mut g = Guider::new("g");
        assert_eq!(run(&mut g, "*", &[0x90, 61, 100]), vec![vec![0x90, 60, 100]]);
        set_scale(&mut g, 1, MINOR); // now C# is the root
        assert_eq!(run(&mut g, "*", &[0x80, 61, 0]), vec![vec![0x80, 60, 0]]);
    }

    #[test]
    fn two_keys_on_one_note_release_once_both_are_up() {
        let mut g = Guider::new("g");
        assert_eq!(run(&mut g, "*", &[0x90, 60, 100]), vec![vec![0x90, 60, 100]]);
        assert!(run(&mut g, "*", &[0x90, 61, 90]).is_empty()); // C# -> C, already sounding
        assert!(run(&mut g, "*", &[0x90, 60, 0]).is_empty()); // note-on velocity 0 = off
        assert_eq!(run(&mut g, "*", &[0x80, 61, 0]), vec![vec![0x80, 60, 0]]);
    }

    #[test]
    fn channels_are_separate() {
        let mut g = Guider::new("g");
        assert_eq!(run(&mut g, "*", &[0x90, 61, 100]), vec![vec![0x90, 60, 100]]);
        assert_eq!(run(&mut g, "*", &[0x91, 61, 100]), vec![vec![0x91, 60, 100]]);
        assert_eq!(run(&mut g, "*", &[0x81, 61, 0]), vec![vec![0x81, 60, 0]]);
        assert_eq!(run(&mut g, "*", &[0x80, 61, 0]), vec![vec![0x80, 60, 0]]);
    }

    #[test]
    fn unknown_note_off_is_dropped_and_other_messages_pass() {
        let mut g = Guider::new("g");
        assert!(run(&mut g, "*", &[0x80, 61, 0]).is_empty());
        assert_eq!(run(&mut g, "*", &[0xB0, 21, 64]), vec![vec![0xB0, 21, 64]]);
        assert_eq!(run(&mut g, "*", &[0xE0, 0, 64]), vec![vec![0xE0, 0, 64]]);
        assert_eq!(run(&mut g, "*", &[0xF8]), vec![vec![0xF8]]);
    }

    #[test]
    fn mono_new_key_cuts_the_old_one() {
        let mut g = Guider::new("g");
        g.mono = true;
        assert_eq!(run(&mut g, "*", &[0x90, 60, 100]), vec![vec![0x90, 60, 100]]);
        assert_eq!(run(&mut g, "*", &[0x90, 63, 90]), vec![vec![0x80, 60, 0], vec![0x90, 63, 90]]);
    }

    #[test]
    fn mono_releasing_the_newest_key_brings_back_the_older_held_note() {
        let mut g = Guider::new("g");
        g.mono = true;
        run(&mut g, "*", &[0x90, 60, 100]);
        run(&mut g, "*", &[0x90, 61, 90]); // C# -> C in C minor... same note as the held key
        run(&mut g, "*", &[0x90, 67, 80]);
        assert_eq!(run(&mut g, "*", &[0x80, 67, 0]), vec![vec![0x80, 67, 0], vec![0x90, 60, 90]]);
        assert_eq!(run(&mut g, "*", &[0x80, 61, 0]), vec![vec![0x80, 60, 0], vec![0x90, 60, 100]]);
        assert_eq!(run(&mut g, "*", &[0x80, 60, 0]), vec![vec![0x80, 60, 0]]);
    }

    #[test]
    fn mono_releasing_an_older_key_is_silent() {
        let mut g = Guider::new("g");
        g.mono = true;
        run(&mut g, "*", &[0x90, 60, 100]);
        run(&mut g, "*", &[0x90, 67, 80]);
        assert!(run(&mut g, "*", &[0x80, 60, 0]).is_empty());
        assert_eq!(run(&mut g, "*", &[0x80, 67, 0]), vec![vec![0x80, 67, 0]]);
    }

    #[test]
    fn mono_brought_back_note_uses_the_current_scale() {
        let mut g = Guider::new("g");
        g.mono = true;
        run(&mut g, "*", &[0x90, 66, 100]); // F# -> F in C minor
        run(&mut g, "*", &[0x90, 72, 100]);
        set_scale(&mut g, 2, 0b1010_1011_0101); // D major: F# is in the scale
        assert_eq!(run(&mut g, "*", &[0x80, 72, 0]), vec![vec![0x80, 72, 0], vec![0x90, 66, 100]]);
    }

    #[test]
    fn mono_channels_are_separate() {
        let mut g = Guider::new("g");
        g.mono = true;
        run(&mut g, "*", &[0x90, 60, 100]);
        assert_eq!(run(&mut g, "*", &[0x91, 67, 100]), vec![vec![0x91, 67, 100]]);
    }

    #[test]
    fn switching_mono_releases_sounding_notes_first() {
        let mut g = Guider::new("g");
        run(&mut g, "*", &[0x90, 60, 100]);
        run(&mut g, "*", &[0x90, 67, 100]);
        g.set_data("settings".into(), serde_json::json!({"root": 0, "intervals": MINOR, "snap": "down", "mono": true})).unwrap();
        assert_eq!(
            run(&mut g, "*", &[0x90, 63, 100]),
            vec![vec![0x80, 60, 0], vec![0x80, 67, 0], vec![0x90, 63, 100]]
        );
        // keys held before the switch are forgotten, their note-offs are dropped
        assert!(run(&mut g, "*", &[0x80, 60, 0]).is_empty());
    }

    #[test]
    fn settings_round_trip() {
        let mut g = Guider::new("g");
        g.set_data("settings".into(), serde_json::json!({"root": 14, "intervals": 0xFFFF, "snap": "nearest"})).unwrap();
        assert_eq!((g.root, g.intervals, g.snap), (2, 0x0FFF, Snap::Nearest));
        let v = Device::serialize(&g).unwrap();
        assert_eq!(v["snap"], "nearest");
        assert_eq!(v["class"], "guider");
    }
}
