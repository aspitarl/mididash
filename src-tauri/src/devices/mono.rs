use serde::Serialize;
use serde_json::{Error, Value};
use std::collections::{BTreeSet, HashMap};
use std::error::Error as StdErr;
use crate::devices::device::Device;

/*
 * Mono: one note per channel, last key wins.
 * Releasing the newest key brings back the most recent key still held, at its original velocity.
 * Releasing an older key is silent. Poly aftertouch only from the newest key.
 * Bypassed: everything passes (notes are tracked so they can be released when bypass changes).
 */

#[derive(Serialize)]
pub struct Mono {
    pub id: String,
    pub class: String,
    #[serde(skip_serializing)]
    bypassed: bool,
    /// keys held per channel, oldest first, with their velocity
    #[serde(skip_serializing)]
    stack: HashMap<u8, Vec<(u8, u8)>>,
    /// the note sounding per channel
    #[serde(skip_serializing)]
    sounding: HashMap<u8, u8>,
    /// notes passed through while bypassed and not yet released
    #[serde(skip_serializing)]
    passed: BTreeSet<(u8, u8)>,
}

fn out(bytes: Vec<u8>) -> (String, Vec<u8>) {
    ("*".to_string(), bytes)
}

impl Mono {
    pub fn new(id: &str) -> Self {
        Mono {
            id: String::from(id),
            class: String::from("mono"),
            bypassed: false,
            stack: HashMap::new(),
            sounding: HashMap::new(),
            passed: BTreeSet::new(),
        }
    }

    fn note_on(&mut self, status: u8, key: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let stack = self.stack.entry(ch).or_default();
        stack.retain(|&(k, _)| k != key);
        stack.push((key, vel));
        let mut res = vec![];
        if let Some(prev) = self.sounding.remove(&ch) {
            res.push(out(vec![0x80 | ch, prev, 0]));
        }
        self.sounding.insert(ch, key);
        res.push(out(vec![status, key, vel]));
        res
    }

    fn note_off(&mut self, status: u8, key: u8, vel: u8) -> Vec<(String, Vec<u8>)> {
        let ch = status & 0x0F;
        let Some(stack) = self.stack.get_mut(&ch) else { return vec![] };
        let Some(pos) = stack.iter().position(|&(k, _)| k == key) else { return vec![] };
        let was_newest = pos + 1 == stack.len();
        stack.remove(pos);
        if !was_newest {
            return vec![];
        }
        let back = stack.last().copied();
        let mut res = vec![];
        if let Some(n) = self.sounding.remove(&ch) {
            res.push(out(vec![status, n, vel]));
        }
        if let Some((k, v)) = back {
            self.sounding.insert(ch, k);
            res.push(out(vec![0x90 | ch, k, v]));
        }
        res
    }

    fn release_all(&mut self) -> Vec<(String, Vec<u8>)> {
        let mut notes: Vec<(u8, u8)> = self.sounding.iter().map(|(&ch, &n)| (ch, n)).collect();
        notes.extend(self.passed.iter().copied());
        notes.sort();
        notes.dedup();
        self.stack.clear();
        self.sounding.clear();
        self.passed.clear();
        notes.into_iter().map(|(ch, n)| out(vec![0x80 | ch, n, 0])).collect()
    }
}

impl Device for Mono {
    fn get_id(&self) -> &str { &self.id }
    fn get_class(&self) -> &str { &self.class }
    fn destroy(&mut self) {}
    fn get_data(&mut self, _key: String) -> Result<Option<Value>, String> { Ok(None) }
    fn set_data(&mut self, _key: String, _data: Value) -> Result<(), String> { Ok(()) }
    fn delete_data(&mut self, _key: String) -> Result<(), String> { Ok(()) }
    fn init(&mut self) -> Result<(), Box<dyn StdErr>> { Ok(()) }

    fn serialize(&self) -> Result<Value, Error> {
        serde_json::to_value(self)
    }

    fn handles_bypass(&self) -> bool { true }

    fn set_bypass(&mut self, bypassed: bool) -> Vec<(String, Vec<u8>)> {
        if bypassed == self.bypassed {
            return vec![];
        }
        self.bypassed = bypassed;
        self.release_all()
    }

    fn process(
        &mut self,
        bytes: &Vec<u8>,
        _from: &str,
        _to: &str,
        _from_port: &str,
        _to_port: &str
    ) -> Vec<(String, Vec<u8>)> {
        if bytes.len() == 3 {
            let kind = bytes[0] & 0xF0;
            let ch = bytes[0] & 0x0F;
            let is_on = kind == 0x90 && bytes[2] > 0;
            let is_off = kind == 0x80 || (kind == 0x90 && bytes[2] == 0);
            if self.bypassed {
                if is_on {
                    self.passed.insert((ch, bytes[1]));
                } else if is_off && !self.passed.remove(&(ch, bytes[1])) {
                    return vec![]; // released when bypass changed
                }
                return vec![out(bytes.clone())];
            }
            if is_on {
                return self.note_on(bytes[0], bytes[1], bytes[2]);
            }
            if is_off {
                return self.note_off(bytes[0], bytes[1], bytes[2]);
            }
            if kind == 0xA0 {
                let newest = self.stack.get(&ch).and_then(|s| s.last()).map(|&(k, _)| k);
                return if newest == Some(bytes[1]) { vec![out(bytes.clone())] } else { vec![] };
            }
        }
        vec![out(bytes.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Mono, bytes: &[u8]) -> Vec<Vec<u8>> {
        m.process(&bytes.to_vec(), "x", "m", "*", "*").into_iter().map(|(_, b)| b).collect()
    }

    fn bytes(v: Vec<(String, Vec<u8>)>) -> Vec<Vec<u8>> {
        v.into_iter().map(|(_, b)| b).collect()
    }

    #[test]
    fn new_key_cuts_the_old_one() {
        let mut m = Mono::new("m");
        assert_eq!(run(&mut m, &[0x90, 60, 100]), vec![vec![0x90, 60, 100]]);
        assert_eq!(run(&mut m, &[0x90, 63, 90]), vec![vec![0x80, 60, 0], vec![0x90, 63, 90]]);
    }

    #[test]
    fn releasing_the_newest_key_brings_back_the_older_held_note() {
        let mut m = Mono::new("m");
        run(&mut m, &[0x90, 60, 100]);
        run(&mut m, &[0x90, 64, 90]);
        run(&mut m, &[0x90, 67, 80]);
        assert_eq!(run(&mut m, &[0x80, 67, 0]), vec![vec![0x80, 67, 0], vec![0x90, 64, 90]]);
        assert_eq!(run(&mut m, &[0x90, 64, 0]), vec![vec![0x90, 64, 0], vec![0x90, 60, 100]]);
        assert_eq!(run(&mut m, &[0x80, 60, 0]), vec![vec![0x80, 60, 0]]);
    }

    #[test]
    fn releasing_an_older_key_is_silent() {
        let mut m = Mono::new("m");
        run(&mut m, &[0x90, 60, 100]);
        run(&mut m, &[0x90, 67, 80]);
        assert!(run(&mut m, &[0x80, 60, 0]).is_empty());
        assert_eq!(run(&mut m, &[0x80, 67, 0]), vec![vec![0x80, 67, 0]]);
    }

    #[test]
    fn channels_are_separate() {
        let mut m = Mono::new("m");
        run(&mut m, &[0x90, 60, 100]);
        assert_eq!(run(&mut m, &[0x91, 67, 100]), vec![vec![0x91, 67, 100]]);
    }

    #[test]
    fn aftertouch_only_from_the_newest_key() {
        let mut m = Mono::new("m");
        run(&mut m, &[0x90, 60, 100]);
        run(&mut m, &[0x90, 67, 100]);
        assert!(run(&mut m, &[0xA0, 60, 50]).is_empty());
        assert_eq!(run(&mut m, &[0xA0, 67, 50]), vec![vec![0xA0, 67, 50]]);
        assert_eq!(run(&mut m, &[0xB0, 1, 64]), vec![vec![0xB0, 1, 64]]);
    }

    #[test]
    fn bypass_releases_and_passes_through() {
        let mut m = Mono::new("m");
        run(&mut m, &[0x90, 60, 100]);
        assert_eq!(bytes(m.set_bypass(true)), vec![vec![0x80, 60, 0]]);
        assert!(run(&mut m, &[0x80, 60, 0]).is_empty(), "already released");
        // poly while bypassed
        assert_eq!(run(&mut m, &[0x90, 62, 100]), vec![vec![0x90, 62, 100]]);
        assert_eq!(run(&mut m, &[0x90, 65, 100]), vec![vec![0x90, 65, 100]]);
        assert_eq!(run(&mut m, &[0x80, 62, 0]), vec![vec![0x80, 62, 0]]);
        // un-bypass with 65 still held: it is released, its later note-off is dropped
        assert_eq!(bytes(m.set_bypass(false)), vec![vec![0x80, 65, 0]]);
        assert!(run(&mut m, &[0x80, 65, 0]).is_empty());
        assert!(m.set_bypass(false).is_empty());
    }
}
