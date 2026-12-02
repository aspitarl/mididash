use serde_json::{Value, Error};
use std::error::Error as StdErr;

pub trait Device: Send + Sync {
    fn get_id(&self) -> &str;
    fn get_class(&self) -> &str;
    fn destroy(&mut self);
    fn serialize(&self) -> Result<Value, Error>;
    fn init(&mut self) -> Result<(), Box<dyn StdErr>>;
    fn get_data(&mut self, key: String) -> Result<Option<Value>, String>;
    fn set_data(&mut self, key: String, data:Value) -> Result<(), String>;
    fn delete_data(&mut self, key: String) -> Result<(), String>;
    fn process(
        &mut self,
        bytes: &Vec<u8>,
        from: &str,
        to: &str,
        from_port: &str,
        to_port: &str
    ) -> Vec<(String, Vec<u8>)>;

    /// true if the device handles bypass itself (see set_bypass); otherwise the hub
    /// passes messages arriving on its "*" input straight to its "*" output while bypassed
    fn handles_bypass(&self) -> bool { false }

    /// Called when bypass changes, only for devices that handle bypass.
    /// Returns messages to send from the device's ports, e.g. note-offs for held notes.
    fn set_bypass(&mut self, _bypassed: bool) -> Vec<(String, Vec<u8>)> { vec![] }
}