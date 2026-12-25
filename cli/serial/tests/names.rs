/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use bromine_serial::upload::{WriteOrder, cold_hash, parse_ini};

fn hash(templates: &[&str]) -> String {
    let templates: Vec<String> = templates.iter().map(|t| (*t).to_owned()).collect();
    cold_hash(&templates)
}

#[test]
fn ini_files_parse_like_configparser() {
    let text =
        "ignored = 1\n[program]\n# note\n; note\nName = My = robot\nicon: x.bmp\n\n[empty]\n";
    let sections = parse_ini(text);
    assert_eq!(
        sections["program"],
        [
            ("name".to_owned(), "My = robot".to_owned()),
            ("icon".to_owned(), "x.bmp".to_owned())
        ]
    );
    assert!(sections["empty"].is_empty());
    assert_eq!(sections.len(), 2);
}

#[test]
fn quirks_choose_the_write_order() {
    assert_eq!(WriteOrder::from_quirk(0), Some(WriteOrder::StopThenIni));
    assert_eq!(WriteOrder::from_quirk(1), Some(WriteOrder::BinThenIni));
    assert_eq!(WriteOrder::from_quirk(2), None);
}

#[test]
fn library_names_match_the_pros_cli() {
    for (templates, expected) in [
        (&["kernel"][..], "mS+zS86iu5QNChwwBwsCmw"),
        (&["LemLib", "kernel", "liblvgl"], "Gdmimqtib9iPRLyl6ibDyg"),
        (&["kernel", "LemLib", "liblvgl"], "Gdmimqtib9iPRLyl6ibDyg"),
        (&["it's", "a\\b"], "SwNNczZuCdA4yvE8gA30Gw"),
    ] {
        assert_eq!(hash(templates), expected, "{templates:?}");
    }
}
