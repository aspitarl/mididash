//! Checks the Elation Station mididash presets without the real MIDI ports.
//!
//! Each preset is loaded with the app's own loader (missing ports are skipped,
//! as when the app opens a preset on another machine). Output ports are then
//! swapped for recorders, so test messages can be followed through the graph.
//!
//! Presets folder: ELATION_PRESETS, or ../../elation-station/mididash_settings
//! next to this repo. If the folder is missing the tests print a note and pass.

use crate::app::{load_project, Project};
use crate::devices::device::Device;
use crate::hub::Hub;
use serde_json::{Value, Error};
use serial_test::serial;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

struct Recorder {
    id: String,
    class: String,
    log: Log,
}

impl Device for Recorder {
    fn get_id(&self) -> &str { &self.id }
    fn get_class(&self) -> &str { &self.class }
    fn destroy(&mut self) {}
    fn serialize(&self) -> Result<Value, Error> { Ok(Value::Null) }
    fn init(&mut self) -> Result<(), Box<dyn std::error::Error>> { Ok(()) }
    fn get_data(&mut self, _key: String) -> Result<Option<Value>, String> { Ok(None) }
    fn set_data(&mut self, _key: String, _data: Value) -> Result<(), String> { Ok(()) }
    fn delete_data(&mut self, _key: String) -> Result<(), String> { Ok(()) }
    fn process(&mut self, bytes: &Vec<u8>, _f: &str, _t: &str, _fp: &str, _tp: &str) -> Vec<(String, Vec<u8>)> {
        self.log.lock().unwrap().push((self.id.clone(), bytes.clone()));
        vec![]
    }
}

fn presets_dir() -> Option<PathBuf> {
    let dir = std::env::var("ELATION_PRESETS").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../elation-station/mididash_settings")
    });
    if dir.is_dir() { Some(dir) } else {
        eprintln!("presets folder not found ({}); skipping", dir.display());
        None
    }
}

fn read_project(path: &PathBuf) -> Project {
    let text = std::fs::read_to_string(path).expect("read preset");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: not a mididash project: {}", path.display(), e))
}

/// Loads a project, then replaces every output with a recorder. Returns the shared log.
fn load_with_recorders(project: &Project) -> Log {
    load_project(project.clone()).expect("load_project failed");
    let log: Log = Arc::new(Mutex::new(vec![]));
    let hub_instance = Hub::get_instance();
    let mut hub = hub_instance.lock().unwrap_or_else(|e| e.into_inner());
    for d in &project.devices {
        if d.get("class").and_then(Value::as_str) == Some("output") {
            let id = d["id"].as_str().unwrap().to_string();
            hub.remove_device(&id);
            hub.add_device(Box::new(Recorder { id, class: "output".into(), log: log.clone() }));
        }
    }
    log
}

fn send(from: &str, bytes: Vec<u8>) {
    let hub_instance = Hub::get_instance();
    let mut hub = hub_instance.lock().unwrap_or_else(|e| e.into_inner());
    hub.process(0, &bytes, from, "*", "*", "*");
}

fn take(log: &Log) -> Vec<(String, Vec<u8>)> {
    let mut l = log.lock().unwrap();
    let mut out = l.drain(..).collect::<Vec<_>>();
    out.sort();
    out
}

#[test]
#[serial]
fn every_preset_loads_with_all_devices_and_connections() {
    let Some(dir) = presets_dir() else { return };
    let known = ["input", "output", "monitor", "split", "map", "delay", "scale", "mono", "trigger", "script"];
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") { continue }
        let project = read_project(&path);
        load_project(project.clone()).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let hub_instance = Hub::get_instance();
        let hub = hub_instance.lock().unwrap_or_else(|e| e.into_inner());
        for d in &project.devices {
            let id = d["id"].as_str().unwrap_or_default();
            let class = d["class"].as_str().unwrap_or_default();
            assert!(known.contains(&class), "{}: unknown device class {} ({})", path.display(), class, id);
            assert!(hub.has_device(id), "{}: device {} did not load", path.display(), id);
        }
        let ids: Vec<&str> = project.devices.iter().filter_map(|d| d["id"].as_str()).collect();
        for c in &project.connectors {
            let (f, t) = (c["from"].as_str().unwrap_or_default(), c["to"].as_str().unwrap_or_default());
            assert!(ids.contains(&f) && ids.contains(&t), "{}: connection {} -> {} names a missing device", path.display(), f, t);
        }
        assert_eq!(hub.serialize_connectors().unwrap().len(), project.connectors.len(), "{}: connections lost", path.display());
        count += 1;
    }
    assert!(count > 0, "no presets found in {}", dir.display());
}

#[test]
#[serial]
fn pulled_apart_chords_and_vr_ccs_land_on_their_own_channels() {
    let Some(dir) = presets_dir() else { return };
    let project = read_project(&dir.join("Pulled Apart.json"));
    let log = load_with_recorders(&project);
    let chords = "Mdash Out - A-Chords".to_string();

    // harmkit chord note (channel 1) reaches A-Chords on channels 1, 2 and 3
    send("Mdash In - harmkit-out", vec![0x90, 60, 100]);
    assert_eq!(take(&log), vec![
        (chords.clone(), vec![0x90, 60, 100]),
        (chords.clone(), vec![0x91, 60, 100]),
        (chords.clone(), vec![0x92, 60, 100]),
    ]);
    send("Mdash In - harmkit-out", vec![0x80, 60, 0]);
    assert_eq!(take(&log).len(), 3, "note-off must follow on every channel");

    // harmkit bass (channel 2) still goes to A-Bass only
    send("Mdash In - harmkit-out", vec![0x91, 40, 100]);
    assert_eq!(take(&log), vec![("Mdash Out - A-Bass".to_string(), vec![0x91, 40, 100])]);

    // Vive Tracker L CC -> A-Chords channel 2 only, whatever channel it arrives on
    send("Mdash In - Vive Tracker L", vec![0xB0, 20, 64]);
    assert_eq!(take(&log), vec![(chords.clone(), vec![0xB1, 20, 64])]);
    send("Mdash In - Vive Tracker L", vec![0xB5, 21, 10]);
    assert_eq!(take(&log), vec![(chords.clone(), vec![0xB1, 21, 10])]);

    // Left Controller CC -> A-Chords channel 3 only
    send("Mdash In - Left Controller", vec![0xB0, 20, 99]);
    assert_eq!(take(&log), vec![(chords.clone(), vec![0xB2, 20, 99])]);

    // Controller Distance CC -> A-Chords channel 1 only
    send("Mdash In - Controller Distance", vec![0xB3, 25, 70]);
    assert_eq!(take(&log), vec![(chords.clone(), vec![0xB0, 25, 70])]);

    // DMK knob CCs no longer reach A-Chords
    send("Mdash In - DMK25", vec![0xB0, 22, 50]);
    assert!(take(&log).iter().all(|(port, _)| port != &chords), "DMK CCs must not reach A-Chords");

    // VR notes are not passed (CC only)
    send("Mdash In - Vive Tracker L", vec![0x90, 60, 100]);
    assert_eq!(take(&log), vec![]);
}
