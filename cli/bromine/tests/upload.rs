/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![cfg(target_os = "linux")]

#[path = "../../serial/tests/brain/mod.rs"]
mod brain;
mod support;

use std::fs::File;
use std::time::{Duration, SystemTime};

use brain::Brain;
use serde_json::{Value, json};
use support::Sandbox;

const USER: u8 = 1;
const PROS: u8 = 24;
const HOT_ADDRESS: u32 = 0x0780_0000;
const COLD_ADDRESS: u32 = 0x0380_0000;

fn project(options: Value) -> Sandbox {
    let sandbox = Sandbox::new();
    let state = json!({
        "project_name": "robot", "target": "v5", "upload_options": options,
        "templates": {"kernel": {
            "name": "kernel", "version": "4.2.3", "target": "v5",
            "metadata": {
                "output": "bin/monolith.bin",
                "hot_output": "bin/hot.package.bin", "cold_output": "bin/cold.package.bin",
                "hot_addr": HOT_ADDRESS.to_string(), "cold_addr": COLD_ADDRESS.to_string(),
            },
        }},
    });
    sandbox.write(
        "project.pros",
        json!({"py/object": "pros.conductor.project.Project", "py/state": state}).to_string(),
    );
    sandbox
}

fn age(sandbox: &Sandbox, file: &str, seconds: u64) {
    File::options()
        .write(true)
        .open(sandbox.path(file))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

fn upload(sandbox: &Sandbox, brain: &Brain, args: &[&str]) -> support::Run {
    let base = ["upload", ".", brain.port(), "--no-compress-bin"];
    sandbox.ok(&[&base[..], args].concat())
}

#[test]
fn the_newer_build_is_uploaded() {
    for (monolith_age, hot_cold) in [(10, true), (30, false)] {
        let sandbox = project(json!({"slot": 4, "description": "Match"}));
        for (file, text, seconds) in [
            ("bin/monolith.bin", "monolith", monolith_age),
            ("bin/hot.package.bin", "hot", 20),
            ("bin/cold.package.bin", "cold", 20),
        ] {
            sandbox.write(file, text);
            age(&sandbox, file, seconds);
        }
        let hot_cold = !hot_cold;
        let brain = Brain::new();
        let run = upload(&sandbox, &brain, &["--after", "run"]);
        assert_eq!(run.result("upload")["hot_cold"], hot_cold);
        assert_eq!(run.result("upload")["slot"], 4);
        let state = brain.state();
        let program = &state.files[&(USER, "slot_4.bin".to_owned())];
        let (data, address) = if hot_cold {
            (&b"hot"[..], HOT_ADDRESS)
        } else {
            (&b"monolith"[..], COLD_ADDRESS)
        };
        assert_eq!((program.data.as_slice(), program.address), (data, address));
        assert_eq!(state.exits.last(), Some(&1));
        let library = program.link.as_ref().map(|key| &state.files[key]);
        let expected = hot_cold.then_some(&b"cold"[..]);
        assert_eq!(library.map(|l| l.data.as_slice()), expected);
        assert_eq!(state.files.keys().any(|key| key.0 == PROS), hot_cold);
        let ini = String::from_utf8(state.files[&(USER, "slot_4.ini".to_owned())].data.clone());
        assert!(ini.unwrap().contains("description = Match"));
    }
}

#[test]
fn bad_project_options_are_errors() {
    for options in [
        json!({"slot": 0}),
        json!({"slot": 9}),
        json!({"slot": 300}),
        json!({"slot": "first"}),
        json!({"icon": "nothing"}),
        json!({"after": "explode"}),
    ] {
        let sandbox = project(options.clone());
        sandbox.write("bin/monolith.bin", "monolith");
        let brain = Brain::new();
        let error = sandbox.fails(&["upload", ".", brain.port()]);
        assert!(!error.is_empty(), "{options}");
        assert!(brain.state().files.is_empty(), "{options}");
    }
}

#[test]
fn an_unbuilt_project_is_an_error() {
    let brain = Brain::new();
    let error = project(json!({})).fails(&["upload", ".", brain.port()]);
    assert!(error.contains("Have you built"), "{error}");
}
