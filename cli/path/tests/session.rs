/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use bromine_path::BROMINE;
use bromine_path::session::respond;
use serde_json::{Value, json};

const TOLERANCE: f64 = 1e-3;
const DIALECTS: [&str; 3] = ["bromine", "lemlib", "ez"];

const BROMINE_ROUTE: &str = "void left() {
    chassis.setPose({-2_tiles, 1_ft, 0.25_rev});
    chassis.moveTo({10_in, -5.5_in}, {.speed = 80});
    intake.move(127);
    chassis.moveToAsync(Pose{25.4_cm, 1_m, 90_deg});
    pros::delay(250);
    chassis.swingToAngle(45_deg, DriveSide::Right);
    chassis.turnBy(-90_deg);
}
";

const LEMLIB_ROUTE: &str = "void left() {
    chassis.setPose(-48, 12, 90);
    chassis.moveToPoint(10, -5.5, 2000, {.maxSpeed = 80}, false);
    chassis.moveToPose(10, 0x10, 90, 4000);
    chassis.waitUntilDone();
    chassis.swingToHeading(45, lemlib::DriveSide::RIGHT, 1000);
    chassis.turnToPoint(1, 2, 1000);
}
";

const EZ_ROUTE: &str = "void left() {
    chassis.odom_xyt_set(0_in, 0_in, 0_deg);
    chassis.pid_drive_set(24_in, 110, true);
    chassis.pid_wait();
    chassis.pid_odom_set({{12_in, 1_tile}, fwd, 110});
    chassis.pid_turn_set({5_in, 6_in}, fwd, 90);
    chassis.pid_swing_set(ez::LEFT_SWING, 45_deg, 110, 45);
}
";

fn ask(method: &str, params: Value) -> Result<Value, String> {
    let request = json!({"id": 7, "method": method, "params": params});
    let response: Value =
        serde_json::from_str(&respond(&request.to_string(), &|_| &BROMINE)).unwrap();
    assert_eq!(response["id"], 7);
    match response.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(response["error"]["message"].as_str().unwrap().to_owned()),
    }
}

fn route(text: &str, dialect: &str) -> Value {
    ask(
        "route",
        json!({"file": "a.cpp", "text": text, "name": "left", "dialect": dialect}),
    )
    .unwrap()
}

fn segments(route: &Value) -> Vec<Value> {
    let items = route["items"].as_array().unwrap();
    items
        .iter()
        .filter(|item| item["type"] == "segment")
        .cloned()
        .collect()
}

fn apply(text: &str, result: &Value) -> String {
    let mut edits = result["edits"].as_array().unwrap().clone();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit["start"].as_u64()));
    let mut text = text.to_owned();
    for edit in edits {
        let at = |key: &str| edit[key].as_u64().unwrap() as usize;
        text.replace_range(at("start")..at("end"), edit["newText"].as_str().unwrap());
    }
    text
}

fn edit(text: &str, dialect: &str, edit: Value) -> Result<(String, Value), String> {
    let result = ask(
        "edit",
        json!({"file": "a.cpp", "text": text, "name": "left", "dialect": dialect, "edit": edit}),
    )?;
    let updated = apply(text, &result);
    if !result["route"].is_null() {
        assert_eq!(result["route"], route(&updated, dialect));
    }
    Ok((updated, result))
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < TOLERANCE, "{value} {expected}");
}

fn position(segment: &Value, x: f64, y: f64) {
    near(&segment["target"]["x"]["inches"], x);
    near(&segment["target"]["y"]["inches"], y);
}

#[test]
fn bromine_calls_are_read() {
    let route = route(BROMINE_ROUTE, "bromine");
    let found = segments(&route);
    let kinds: Vec<&str> = found.iter().map(|s| s["kind"].as_str().unwrap()).collect();
    let expected = [
        "setPose",
        "moveToPoint",
        "moveToPose",
        "swingToAngle",
        "turnBy",
    ];
    assert_eq!(kinds, expected);
    assert!(found.iter().all(|segment| segment["editable"] == true));
    position(&found[0], -48.0, 12.0);
    near(&found[0]["target"]["heading"]["degrees"], 90.0);
    position(&found[1], 10.0, -5.5);
    assert_eq!(found[1]["settings"], "{.speed = 80}");
    position(&found[2], 10.0, 39.37);
    assert_eq!(found[2]["asynchronous"], true);
    assert_eq!(found[3]["side"], "right");
    near(&found[4]["target"]["angle"]["degrees"], -90.0);
    let markers: Vec<&Value> = route["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["type"] == "marker")
        .collect();
    assert_eq!(markers.len(), 2);
    assert_eq!(markers[0]["text"], "intake.move(127);");
    assert!(markers[0]["delay"].is_null());
    near(&markers[1]["delay"], 0.25);
}

#[test]
fn lemlib_calls_are_read() {
    let found = segments(&route(LEMLIB_ROUTE, "lemlib"));
    let waits: Vec<bool> = found.iter().map(|s| s["wait"].is_object()).collect();
    assert_eq!(waits, [false, false, true, false, false]);
    let asynchronous: Vec<&Value> = found.iter().map(|s| &s["asynchronous"]).collect();
    assert_eq!(asynchronous, [false, false, false, true, true]);
    position(&found[2], 10.0, 16.0);
    assert_eq!(found[3]["side"], "right");
    assert_eq!(found[4]["kind"], "turnToPoint");
}

#[test]
fn ez_calls_are_read() {
    let found = segments(&route(EZ_ROUTE, "ez"));
    near(&found[1]["target"]["distance"]["inches"], 24.0);
    assert_eq!(found[1]["asynchronous"], false);
    assert_eq!(found[2]["kind"], "moveToPoint");
    position(&found[2], 12.0, 24.0);
    assert_eq!(found[3]["kind"], "turnToPoint");
    position(&found[3], 5.0, 6.0);
    assert_eq!(found[4]["side"], "right");
}

#[test]
fn number_literals_are_read_as_the_compiler_reads_them() {
    for (literal, expected) in [
        ("12", 12.0),
        ("-12.5f", -12.5),
        ("1'000", 1000.0),
        ("0x1F", 31.0),
        ("0b101", 5.0),
        ("010", 8.0),
        ("0", 0.0),
        ("0u", 0.0),
        ("0L", 0.0),
        ("24UL", 24.0),
        ("1e2", 100.0),
        ("(-3)", -3.0),
        (".5", 0.5),
        ("5.", 5.0),
        ("2.5L", 2.5),
    ] {
        let text = format!("void left() {{ chassis.setPose({literal}, 1, 2); }}");
        let found = segments(&route(&text, "lemlib"));
        assert_eq!(found[0]["editable"], true, "{literal}");
        near(&found[0]["target"]["x"]["inches"], expected);
    }
}

#[test]
fn computed_and_nested_calls_are_read_only() {
    let text = "void left() {
    chassis.moveTo({offset, 5_in});
    if (red) { chassis.turnBy(90_deg); }
}
";
    for segment in segments(&route(text, "bromine")) {
        assert_eq!(segment["editable"], false);
    }
    for index in 0..2 {
        let change = json!({"type": "delete", "segment": index});
        let error = edit(text, "bromine", change).unwrap_err();
        assert!(error.contains("read-only"), "{error}");
    }
}

#[test]
fn rewritten_literals_keep_their_unit() {
    let change = json!({"type": "moveWaypoint", "segment": 0, "x": 36.0, "y": -0.0001});
    let (text, _) = edit(BROMINE_ROUTE, "bromine", change).unwrap();
    assert!(text.contains("setPose({1.5_tiles, 0_ft, 0.25_rev});"));
    let change = json!({"type": "setHeading", "segment": 0, "heading": 180.0});
    let (text, _) = edit(&text, "bromine", change).unwrap();
    assert!(text.contains("setPose({1.5_tiles, 0_ft, 0.5_rev});"));
    let change = json!({"type": "setDistance", "segment": 1, "distance": -6.25});
    let (text, _) = edit(EZ_ROUTE, "ez", change).unwrap();
    assert!(text.contains("pid_drive_set(-6.25_in, 110, true);"));
}

#[test]
fn edits_that_do_not_fit_the_segment_are_refused() {
    for change in [
        json!({"type": "moveWaypoint", "segment": 4, "x": 0, "y": 0}),
        json!({"type": "setHeading", "segment": 1, "heading": 0}),
        json!({"type": "setDistance", "segment": 1, "distance": 0}),
        json!({"type": "delete", "segment": 5}),
        json!({"type": "insert", "after": 9, "kind": "turnBy", "heading": 1}),
        json!({"type": "insert", "after": 0, "kind": "moveToPoint", "x": 1}),
        json!({"type": "insert", "after": 0, "kind": "driveBy", "distance": 1}),
    ] {
        edit(BROMINE_ROUTE, "bromine", change).unwrap_err();
    }
}

#[test]
fn every_inserted_motion_reads_back_the_same() {
    let start = "void left() {\n    drive->SET\n}\n";
    for dialect in DIALECTS {
        let set_pose = match dialect {
            "bromine" => "setPose({0_in, 0_in, 0_deg});",
            "lemlib" => "setPose(0, 0, 0);",
            _ => "odom_xyt_set(0_in, 0_in, 0_deg);",
        };
        let text = start.replace("SET", set_pose);
        let mut inserted = 0;
        for kind in [
            "setPose",
            "moveToPoint",
            "moveToPose",
            "turnToAngle",
            "turnToPoint",
            "turnBy",
            "swingToAngle",
            "swingToPoint",
            "swingBy",
            "driveBy",
        ] {
            for asynchronous in [false, true] {
                let change = json!({
                    "type": "insert", "after": 0, "kind": kind, "asynchronous": asynchronous,
                    "x": 12.125, "y": -3.5, "heading": -45.5, "distance": -7.0, "side": "right",
                });
                let Ok((updated, result)) = edit(&text, dialect, change) else {
                    continue;
                };
                inserted += 1;
                let found = segments(&result["route"]);
                assert_eq!(found.len(), 2, "{updated}");
                let new = &found[1];
                assert_eq!(new["kind"], kind, "{updated}");
                assert_eq!(new["editable"], true, "{updated}");
                assert_eq!(new["receiver"], "drive");
                assert_eq!(new["access"], "->");
                if kind != "setPose" {
                    assert_eq!(new["asynchronous"], asynchronous, "{updated}");
                }
                if kind.starts_with("swing") {
                    assert_eq!(new["side"], "right", "{updated}");
                }
                let target = &new["target"];
                match target["type"].as_str().unwrap() {
                    "distance" => near(&target["distance"]["inches"], -7.0),
                    "angle" => near(&target["angle"]["degrees"], -45.5),
                    _ => position(new, 12.125, -3.5),
                }
                let change = json!({"type": "delete", "segment": 1});
                assert_eq!(edit(&updated, dialect, change).unwrap().0, text);
            }
        }
        assert!(inserted >= 14, "{dialect} {inserted}");
    }
}

#[test]
fn a_trailing_comment_stays_with_its_call() {
    for line_break in ["\n", "\r\n"] {
        let text = [
            "void left() {",
            "    chassis.setPose({0_in, 0_in, 0_deg}); // start",
            "}",
            "",
        ]
        .join(line_break);
        let change = json!({"type": "insert", "after": 0, "kind": "turnBy", "heading": 90});
        let expected = [
            "void left() {",
            "    chassis.setPose({0_in, 0_in, 0_deg}); // start",
            "    chassis.turnBy(90_deg);",
            "}",
            "",
        ]
        .join(line_break);
        assert_eq!(edit(&text, "bromine", change).unwrap().0, expected);
    }
}

#[test]
fn insertion_goes_after_the_wait() {
    let change = json!({"type": "insert", "after": 1, "kind": "turnToAngle", "heading": 5});
    let (text, _) = edit(EZ_ROUTE, "ez", change).unwrap();
    let expected = "pid_wait();
    chassis.pid_turn_set(5_deg, 90);
    chassis.pid_wait();
    chassis.pid_odom_set";
    assert!(text.contains(expected), "{text}");
    let change = json!({"type": "delete", "segment": 1});
    let (text, _) = edit(EZ_ROUTE, "ez", change).unwrap();
    assert!(!text.contains("pid_drive_set") && !text.contains("pid_wait"));
}

#[test]
fn ranges_count_utf16_characters() {
    let text = "void left() { /* \u{1f916}\u{e9} */ chassis.setPose({1_in, 2_in, 3_deg}); }";
    let change = json!({"type": "setHeading", "segment": 0, "heading": 4});
    let (updated, result) = edit(text, "bromine", change).unwrap();
    assert!(updated.contains("4_deg"));
    let start = &result["edits"][0]["range"]["start"];
    let before = text.split("3_deg").next().unwrap();
    assert_eq!(start["line"], 0);
    assert_eq!(start["character"], before.encode_utf16().count());
}

#[test]
fn new_routes_follow_the_file() {
    let text = "void left()\r\n{\r\n\tdrive->setPose(1, 2, 3);\r\n}\r\n";
    let params = |name: &str| {
        json!({"file": "a.cpp", "text": text, "name": name, "dialect": "lemlib",
               "x": 1.5, "y": 0, "heading": 90})
    };
    let result = ask("create", params("right")).unwrap();
    let expected = "\r\nvoid right()\r\n{\r\n\tdrive->setPose(1.5, 0, 90);\r\n}\r\n";
    assert_eq!(apply(text, &result), format!("{text}{expected}"));
    assert_eq!(result["route"]["name"], "right");
    for name in ["left", "", "2nd", "return", "a b", "a()"] {
        ask("create", params(name)).unwrap_err();
    }
    let empty = json!({"file": "a.cpp", "text": "", "name": "first"});
    let created = apply("", &ask("create", empty).unwrap());
    let expected = "void first() {\n    chassis.setPose({0_in, 0_in, 0_deg});\n}\n";
    assert_eq!(created, expected);
}

#[test]
fn bad_requests_get_an_error_with_their_id() {
    for (method, params) in [
        ("nothing", json!({})),
        ("route", json!({"file": "a.cpp"})),
        (
            "route",
            json!({"file": "a.cpp", "text": BROMINE_ROUTE, "name": "gone"}),
        ),
        (
            "routes",
            json!({"file": "a.cpp", "text": "", "dialect": "odd"}),
        ),
        ("routes", json!({"file": "a.cpp", "text": "", "dialect": 1})),
    ] {
        ask(method, params).unwrap_err();
    }
    for line in ["", "[]", "{", "null", "3"] {
        let response: Value = serde_json::from_str(&respond(line, &|_| &BROMINE)).unwrap();
        assert!(response["id"].is_null());
        assert!(response["error"]["message"].is_string());
    }
}

#[test]
fn unfinished_source_never_panics() {
    for (text, dialect) in [
        (BROMINE_ROUTE, "bromine"),
        (LEMLIB_ROUTE, "lemlib"),
        (EZ_ROUTE, "ez"),
    ] {
        for end in 0..text.len() {
            let cut = &text[..end];
            let params = json!({"file": "a.cpp", "text": cut, "dialect": dialect});
            let routes = ask("routes", params).unwrap();
            for found in routes.as_array().unwrap() {
                for index in 0..segments(found).len() {
                    for change in [
                        json!({"type": "moveWaypoint", "segment": index, "x": 1, "y": 2}),
                        json!({"type": "delete", "segment": index}),
                    ] {
                        edit(cut, dialect, change).ok();
                    }
                }
            }
        }
    }
}

fn export(text: &str, from: &str, to: &str) -> Value {
    ask(
        "export",
        json!({"file": "a.cpp", "text": text, "name": "left", "dialect": from, "to": to}),
    )
    .unwrap()
}

#[test]
fn routes_convert_between_libraries() {
    let exported = export(BROMINE_ROUTE, "bromine", "lemlib");
    let expected = "chassis.setPose(-48, 12, 90);
chassis.moveToPoint(10, -5.5, 2000, {}, false);
intake.move(127);
chassis.moveToPose(10, 39.37, 90, 2000);
pros::delay(250);
chassis.swingToHeading(45, lemlib::DriveSide::RIGHT, 2000, {}, false);
chassis.turnToHeading(315, 2000, {}, false);";
    assert_eq!(exported["code"], expected);
    assert_eq!(exported["unconverted"], json!([]));

    let exported = export(EZ_ROUTE, "ez", "bromine");
    let expected = "chassis.setPose({0_in, 0_in, 0_deg});
chassis.moveTo({0_in, 24_in});
chassis.moveToAsync({12_in, 24_in});
chassis.turnToPointAsync({5_in, 6_in});
chassis.swingToAngleAsync(45_deg, DriveSide::Right);";
    assert_eq!(exported["code"], expected);
}

#[test]
fn motions_that_cannot_convert_are_copied() {
    let text = "void left() {
    chassis.odom_xyt_set(0, 0, 0);
    chassis.pid_drive_set(-24_in, 110);
    chassis.pid_wait();
    chassis.pid_turn_relative_set(90, 90);
}
";
    let exported = export(text, "ez", "bromine");
    let expected = "chassis.setPose({0_in, 0_in, 0_deg});
chassis.pid_drive_set(-24_in, 110);
chassis.pid_wait();
chassis.turnByAsync(90_deg);";
    assert_eq!(exported["code"], expected);
    assert_eq!(exported["unconverted"], json!([1]));
}

fn jerryio(version: &str, uol: f64, paths: Value) -> String {
    let data = json!({"appVersion": version, "gc": {"uol": uol}, "paths": paths});
    format!("0, 0, 0\n#PATH.JERRYIO-DATA {data}\n")
}

fn point(x: f64, y: f64, heading: f64) -> Value {
    json!({"x": x, "y": y, "heading": heading, "__type": "end-point"})
}

#[test]
fn path_files_are_imported() {
    let control = json!({"x": 0, "y": 0, "__type": "control"});
    let paths = json!([
        {"name": "one", "segments": [
            {"controls": [point(1.0, 2.0, 90.0), point(3.0, 4.0, 0.0)]},
            {"controls": [point(3.0, 4.0, 0.0), control, control, point(5.0, 6.0, -90.0)]},
        ]},
        {"name": "two", "segments": [{"controls": [point(7.0, 8.0, 0.0), point(9.0, 9.0, 0.0)]}]},
    ]);
    let text = "void left() {\n    chassis.setPose({0_in, 0_in, 0_deg});\n}\n";
    let import = |data: String, path: Value| {
        edit(
            text,
            "bromine",
            json!({"type": "import", "data": data, "path": path}),
        )
    };
    for data in [
        jerryio("0.8.2", 2.54, paths.clone()),
        jerryio("0.1.0", 4.0, paths.clone()),
    ] {
        let (updated, _) = import(data, Value::Null).unwrap();
        let expected = "void left() {
    chassis.setPose({1_in, 2_in, 90_deg});
    chassis.moveTo({3_in, 4_in});
    chassis.moveTo({5_in, 6_in, 270_deg});
    chassis.moveTo({7_in, 8_in});
    chassis.moveTo({9_in, 9_in});
}
";
        assert_eq!(updated, expected);
    }
    let data = jerryio("0.8.2", 1.0, paths.clone());
    let (updated, _) = import(data.clone(), json!("two")).unwrap();
    assert!(updated.contains("setPose({2.756_in, 3.15_in, 0_deg});"));
    let error = import(data, json!("three")).unwrap_err();
    assert!(error.contains("\"one\", \"two\""), "{error}");
    for data in [
        String::new(),
        "#PATH.JERRYIO-DATA {".to_owned(),
        jerryio("0.8.2", 0.0, paths.clone()),
        jerryio("0.1.0", 9.0, paths),
        jerryio("0.8.2", 1.0, json!([])),
        jerryio("0.8.2", 1.0, json!([{"segments": [{"controls": []}]}])),
        jerryio(
            "0.8.2",
            1.0,
            json!([{"segments": [{"controls": [control, control]}]}]),
        ),
    ] {
        import(data, Value::Null).unwrap_err();
    }
}
