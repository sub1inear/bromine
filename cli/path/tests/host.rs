/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use bromine_path::BROMINE;
use bromine_path::host::PathHost;
use serde_json::{Value, json};

const SOURCE: &str = "void left() {\n    chassis.setPose({0_in, 0_in, 0_deg});\n}\n";
const TEMPLATE: &str = r#"{"motions": {"setPose": "start ${x} ${y} ${heading}"}}"#;
static COUNT: AtomicUsize = AtomicUsize::new(0);

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let id = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bromine-path-{}-{id}", std::process::id());
        let project = Self(std::env::temp_dir().join(name));
        for directory in ["robot/src", "robot/bin"] {
            fs::create_dir_all(project.0.join(directory)).unwrap();
        }
        project.write("robot/src/main.cpp", SOURCE);
        project.write("robot/bin/built.cpp", SOURCE);
        project.write("robot/notes.txt", SOURCE);
        project.write("robot/mine.path-template.json", TEMPLATE);
        project.write("outside.cpp", SOURCE);
        project
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join(file), text).unwrap();
    }

    fn main(&self) -> String {
        fs::read_to_string(self.0.join("robot/src/main.cpp")).unwrap()
    }

    fn host(&self) -> PathHost {
        PathHost::new(&self.0.join("robot"), &BROMINE).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn parse(messages: Vec<String>) -> Vec<Value> {
    messages
        .iter()
        .map(|message| serde_json::from_str(message).unwrap())
        .collect()
}

fn send(host: &mut PathHost, message: Value) -> Vec<Value> {
    parse(host.receive(&message.to_string()))
}

fn one<'a>(messages: &'a [Value], kind: &str) -> &'a Value {
    let found = messages.iter().find(|message| message["type"] == kind);
    found.unwrap_or_else(|| panic!("{kind} {messages:?}"))
}

fn heading(degrees: u32) -> Value {
    json!({"type": "edit", "edit": {"type": "setHeading", "segment": 0, "heading": degrees}})
}

fn open(host: &mut PathHost, file: &str) -> Vec<Value> {
    send(host, json!({"type": "open", "file": file, "name": "left"}))
}

#[test]
fn the_project_is_listed() {
    let project = Project::new();
    let messages = parse(project.host().start());
    let routes = one(&messages, "routes");
    assert_eq!(routes["routes"].as_array().unwrap().len(), 1);
    assert_eq!(routes["routes"][0]["name"], "left");
    assert_eq!(routes["files"].as_array().unwrap().len(), 1);
    assert_eq!(routes["exports"].as_array().unwrap().len(), 4);
    assert_eq!(one(&messages, "history")["canUndo"], false);
}

#[test]
fn edits_undo_and_redo() {
    let project = Project::new();
    let mut host = project.host();
    open(&mut host, "src/main.cpp");
    send(&mut host, heading(10));
    let messages = send(&mut host, heading(20));
    assert_eq!(one(&messages, "history")["canUndo"], true);
    assert_eq!(project.main(), SOURCE.replace("0_deg", "20_deg"));
    send(&mut host, json!({"type": "undo"}));
    assert_eq!(project.main(), SOURCE.replace("0_deg", "10_deg"));
    let messages = send(&mut host, json!({"type": "undo"}));
    assert_eq!(project.main(), SOURCE);
    let history = one(&messages, "history");
    assert_eq!(
        (&history["canUndo"], &history["canRedo"]),
        (&json!(false), &json!(true))
    );
    send(&mut host, json!({"type": "undo"}));
    send(&mut host, json!({"type": "redo"}));
    assert_eq!(project.main(), SOURCE.replace("0_deg", "10_deg"));
    let messages = send(&mut host, heading(30));
    assert_eq!(one(&messages, "history")["canRedo"], false);
    let left: Vec<_> = fs::read_dir(project.0.join("robot/src")).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn changes_made_elsewhere_are_never_overwritten() {
    let project = Project::new();
    let mut host = project.host();
    open(&mut host, "src/main.cpp");
    send(&mut host, heading(10));
    let other = SOURCE.replace("0_deg", "77_deg");
    project.write("robot/src/main.cpp", &other);
    let messages = send(&mut host, heading(20));
    assert!(one(&messages, "route")["error"].is_string());
    assert_eq!(project.main(), other);
    let messages = send(&mut host, json!({"type": "undo"}));
    one(&messages, "error");
    assert_eq!(one(&messages, "history")["canUndo"], false);
    assert_eq!(project.main(), other);
    project.write("robot/src/main.cpp", "");
    let messages = parse(host.poll());
    assert!(one(&messages, "route")["route"].is_null());
}

#[test]
fn files_outside_the_project_are_refused() {
    let project = Project::new();
    let mut host = project.host();
    let outside = project.0.join("outside.cpp");
    for file in [
        "../outside.cpp",
        outside.to_str().unwrap(),
        "notes.txt",
        "gone.cpp",
    ] {
        one(&open(&mut host, file), "error");
        let create = json!({"type": "create", "file": file, "name": "right"});
        one(&send(&mut host, create), "error");
    }
    assert_eq!(fs::read_to_string(outside).unwrap(), SOURCE);
    one(&parse(host.receive("nonsense")), "error");
}

#[test]
fn routes_are_created_and_exported() {
    let project = Project::new();
    let mut host = project.host();
    let export = json!({"type": "export", "to": "mine.path-template.json"});
    one(&send(&mut host, export.clone()), "error");
    let create = json!({"type": "create", "file": "src/main.cpp", "name": "right"});
    let messages = send(&mut host, create.clone());
    assert_eq!(one(&messages, "route")["name"], "right");
    assert_eq!(
        one(&messages, "routes")["routes"].as_array().unwrap().len(),
        2
    );
    one(&send(&mut host, create), "error");
    let messages = send(&mut host, export);
    assert_eq!(one(&messages, "exported")["code"], "start 0 0 0");
    for to in ["../outside.path-template.json", "notes.txt", "odd"] {
        one(
            &send(&mut host, json!({"type": "export", "to": to})),
            "error",
        );
    }
    for bad in [
        r#"{"motions": {"setPose": "${distance}"}}"#,
        r#"{"motions": {"fly": ""}}"#,
        r#"{"extra": 1}"#,
    ] {
        project.write("robot/mine.path-template.json", bad);
        let export = json!({"type": "export", "to": "mine.path-template.json"});
        one(&send(&mut host, export), "error");
    }
}
