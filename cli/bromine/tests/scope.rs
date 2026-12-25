/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod support;

use serde_json::{Value, json};
use support::{Sandbox, Session};

const SOURCE: &str = "void left() { chassis.setPose({0_in, 0_in, 0_deg}); }\n";

fn project() -> Sandbox {
    let sandbox = Sandbox::new();
    let state = json!({"project_name": "robot", "target": "v5", "templates": {}});
    sandbox.write(
        "project.pros",
        json!({"py/object": "pros.conductor.project.Project", "py/state": state}).to_string(),
    );
    sandbox.write("src/main.cpp", SOURCE);
    sandbox
}

fn kind(session: &Session, kind: &str) -> Value {
    session.until(|message| message["type"] == kind)
}

#[test]
fn a_session_without_a_robot_follows_routes() {
    let sandbox = project();
    let mut session = sandbox.session(&["scope", "serve", "--stdio"]);
    let start = kind(&session, "session");
    assert_eq!(start["live"], false);
    assert!(start["source"].is_null());
    assert_eq!(kind(&session, "routes")["routes"][0]["name"], "left");
    let watch = |file: &str| {
        json!({"type": "watchRoutes", "routes": [{"file": file, "name": "left"}]}).to_string()
    };
    session.send(&watch("src/main.cpp"));
    assert!(kind(&session, "overlay")["route"].is_object());
    sandbox.write("src/main.cpp", "");
    let overlay = kind(&session, "overlay");
    assert!(overlay["route"].is_null() && overlay["error"].is_string());
    session.send(&watch("../outside.cpp"));
    assert!(kind(&session, "overlay")["error"].is_string());
    session.send("nonsense");
    kind(&session, "error");
    session.send(&json!({"type": "stop", "reason": "test"}).to_string());
    assert!(session.finish());
}

#[cfg(unix)]
mod programs {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn records(script: &str, count: usize) -> Vec<Value> {
        let sandbox = project();
        sandbox.write("robot.sh", format!("#!/bin/sh\n{script}"));
        let program = sandbox.path("robot.sh");
        fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
        let mut session = sandbox.session(&["scope", "serve", "--stdio", "--exec", "./robot.sh"]);
        let start = kind(&session, "session");
        assert_eq!(start["live"], true);
        assert_eq!(start["source"], json!({"kind": "sim", "name": "robot.sh"}));
        let mut found = Vec::new();
        while found.len() < count {
            let message = kind(&session, "records");
            found.extend(message["records"].as_array().unwrap().iter().cloned());
        }
        assert!(session.finish());
        found
    }

    #[test]
    fn output_becomes_records() {
        let found = records(
            "printf 'one\\r\\ntwo\\n'; sleep 0.1; printf 'bad\\n' >&2; sleep 0.1",
            4,
        );
        let read = |key: &str| -> Vec<&str> {
            found
                .iter()
                .map(|record| record[key].as_str().unwrap())
                .collect()
        };
        assert_eq!(read("tag"), ["stdout", "stdout", "stderr", "bromine"]);
        assert_eq!(read("level"), ["info", "info", "error", "warn"]);
        assert_eq!(read("text")[..3], ["one", "two", "bad"]);
        assert!(read("text")[3].ends_with("exited"));
    }

    #[test]
    fn a_character_split_between_reads_stays_whole() {
        let found = records("printf 'caf\\303'; sleep 0.1; printf '\\251\\n'", 2);
        assert_eq!(found[0]["text"], "caf\u{e9}");
    }
}
