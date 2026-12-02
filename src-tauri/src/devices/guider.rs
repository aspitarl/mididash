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
}

#[derive(Serialize)]
pub struct Guider {
    pub id: String,
    pub class: String,
    pub root: u8,
    pub intervals: u16,
    pub snap: Snap,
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
            pending_root: 0,
            pending_lo: MINOR & 0x3F,
            held: HashMap::new(),
            sounding: HashMap::new(),
        }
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
    fn settings_round_trip() {
        let mut g = Guider::new("g");
        g.set_data("settings".into(), serde_json::json!({"root": 14, "intervals": 0xFFFF, "snap": "nearest"})).unwrap();
        assert_eq!((g.root, g.intervals, g.snap), (2, 0x0FFF, Snap::Nearest));
        let v = Device::serialize(&g).unwrap();
        assert_eq!(v["snap"], "nearest");
        assert_eq!(v["class"], "guider");
    }
}
