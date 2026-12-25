/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod support;

use serde_json::json;
use support::Sandbox;

const SOURCE: &str = "void left() {
    chassis.setPose(0, 0, 0);
    chassis.moveToPoint(offset, 5, 1000);
}
void same() { chassis.setPose(1, 1, 1); }
";

fn project() -> Sandbox {
    let sandbox = Sandbox::new();
    let state = json!({
        "project_name": "robot", "target": "v5", "upload_options": {},
        "templates": {"LemLib": {"name": "LemLib", "version": "0.5.6", "target": "v5"}},
    });
    sandbox.write(
        "robot/project.pros",
        json!({"py/object": "pros.conductor.project.Project", "py/state": state}).to_string(),
    );
    sandbox.write("robot/src/main.cpp", SOURCE);
    sandbox.write(
        "robot/src/other.cpp",
        "void same() { chassis.setPose(2, 2, 2); }\n",
    );
    sandbox
}

#[test]
fn routes_use_the_library_the_project_has() {
    let sandbox = project();
    let run = sandbox.ok(&["path", "list", "--project", "robot"]);
    let list = run.result("path-list");
    assert_eq!(list["routes"].as_array().unwrap().len(), 3);
    assert_eq!(list["routes"][0]["name"], "left");
    assert_eq!(list["routes"][0]["segments"], 2);
    assert_eq!(list["routes"][0]["readOnly"], 1);
    assert_eq!(list["exports"].as_array().unwrap().len(), 3);
    let run = sandbox.ok(&["path", "show", "left", "--project", "robot"]);
    assert_eq!(
        run.result("path-show")["items"].as_array().unwrap().len(),
        2
    );
    let error = sandbox.fails(&["path", "show", "same", "--project", "robot"]);
    assert!(error.contains("more than one place"), "{error}");
    sandbox.fails(&["path", "show", "gone", "--project", "robot"]);
}

#[test]
fn routes_are_exported() {
    let sandbox = project();
    let export = ["path", "export", "left", "--project", "robot", "--to"];
    let run = sandbox.ok(&[&export[..], &["bromine"]].concat());
    let expected = "chassis.setPose({0_in, 0_in, 0_deg});
chassis.moveToPoint(offset, 5, 1000);";
    assert_eq!(run.result("path-export")["code"], expected);
    assert_eq!(run.result("path-export")["unconverted"], json!([1]));
    assert!(run.text("warning").contains("segment 1 is"));
    sandbox.fails(&[&export[..], &["okapi"]].concat());
}

#[test]
fn path_files_are_imported() {
    let sandbox = project();
    let point = |x: f64| json!({"x": x, "y": 0, "heading": 0, "__type": "end-point"});
    let data = json!({
        "appVersion": "0.8.2", "gc": {"uol": 2.54},
        "paths": [{"name": "a", "segments": [{"controls": [point(1.0), point(2.0)]}]}],
    });
    sandbox.write("a.txt", format!("#PATH.JERRYIO-DATA {data}"));
    let import = [
        "path",
        "import",
        "a.txt",
        "--project",
        "robot",
        "--into",
        "left",
    ];
    let run = sandbox.ok(&import);
    assert_eq!(run.result("path-import")["added"], 2);
    let expected = "    chassis.moveToPoint(offset, 5, 1000);
    chassis.moveToPoint(1, 0, 2000, {}, false);
    chassis.moveToPoint(2, 0, 2000, {}, false);
}
";
    let source = sandbox.read("robot/src/main.cpp").unwrap();
    assert!(source.contains(expected), "{source}");
    sandbox.fails(&[&import[..], &["--path", "b"]].concat());
    assert_eq!(sandbox.read("robot/src/main.cpp").unwrap(), source);
}

#[test]
fn the_route_session_answers_each_line() {
    let sandbox = project();
    let mut session = sandbox.session(&["path", "serve", "--stdio"]);
    let file = sandbox.path("robot/src/main.cpp");
    let request = json!({"id": 1, "method": "routes", "params": {"file": file, "text": SOURCE}});
    session.send(&request.to_string());
    session.send("");
    session.send("nonsense");
    let answer = session.until(|_| true);
    assert_eq!(answer["id"], 1);
    assert_eq!(answer["result"].as_array().unwrap().len(), 2);
    assert!(session.until(|_| true)["error"]["message"].is_string());
    assert!(session.finish());
}
