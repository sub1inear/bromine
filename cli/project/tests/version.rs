/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cmp::Ordering;

use bromine_project::version::{Spec, coerce, newest, precedence};
use semver::Version;
use serde::Deserialize;

const REFERENCE: &str = include_str!("data/versions.json");
const MATCH: char = '1';
const WIDER_THAN_THE_PROS_CLI: [(&str, &[&str]); 5] = [
    (
        "^0",
        &["0.0.3", "0.0.4", "0.1.0", "0.2.3", "0.2.4", "0.3.0"],
    ),
    ("^0.0", &["0.0.3", "0.0.4"]),
    ("^2.0.0-rc.1", &["2.0.0-rc.1", "2.0.0"]),
    ("~2.0.0-rc.1", &["2.0.0-rc.1", "2.0.0"]),
    ("~=2.0.0-rc.1", &["2.0.0-rc.1", "2.0.0"]),
];

#[derive(Deserialize)]
struct Reference {
    versions: Vec<String>,
    ordered: Vec<String>,
    coerced: Vec<(String, Option<String>)>,
    ranges: Vec<(String, Option<String>, Option<String>)>,
}

fn reference() -> Reference {
    serde_json::from_str(REFERENCE).unwrap()
}

fn assert_none(differences: Vec<String>) {
    assert!(differences.is_empty(), "\n{}", differences.join("\n"));
}

#[test]
fn ranges_match_the_pros_cli() {
    let reference = reference();
    let versions: Vec<Version> = reference
        .versions
        .iter()
        .map(|v| v.parse().unwrap())
        .collect();
    let mut differences = Vec::new();
    for (text, strict, loose) in &reference.ranges {
        let expected = strict.as_ref().or(loose.as_ref());
        let wider = WIDER_THAN_THE_PROS_CLI
            .iter()
            .find(|(range, _)| range == text)
            .map_or(&[][..], |(_, versions)| versions);
        let actual = text.parse::<Spec>().ok();
        match (actual, expected) {
            (Some(spec), Some(expected)) => {
                for (version, wanted) in versions.iter().zip(expected.chars()) {
                    let matches = spec.matches(version);
                    let widened = wider.contains(&version.to_string().as_str());
                    if matches != (widened || wanted == MATCH) {
                        differences.push(format!("`{text}` {version}: {matches}"));
                    }
                }
            }
            (Some(_), None) => differences.push(format!("`{text}` parsed")),
            (None, Some(_)) => differences.push(format!("`{text}` failed to parse")),
            (None, None) => {}
        }
    }
    assert_none(differences);
}

#[test]
fn coercion_matches_the_pros_cli() {
    let differences = reference()
        .coerced
        .into_iter()
        .filter_map(|(text, expected)| {
            let actual = coerce(&text).ok().map(|version| version.to_string());
            (actual != expected).then(|| format!("`{text}`: {actual:?}, not {expected:?}"))
        })
        .collect();
    assert_none(differences);
}

#[test]
fn versions_sort_like_the_pros_cli() {
    let ordered: Vec<Version> = reference()
        .ordered
        .iter()
        .map(|v| v.parse().unwrap())
        .collect();
    for pair in ordered.windows(2) {
        assert_eq!(precedence(&pair[0], &pair[1]), Ordering::Less, "{pair:?}");
    }
}

#[test]
fn newer_builds_of_one_release_are_upgrades() {
    let first: Version = "4.2.3+bromine.2".parse().unwrap();
    let second: Version = "4.2.3+bromine.10".parse().unwrap();
    let plain: Version = "4.2.3".parse().unwrap();
    assert_eq!(precedence(&first, &second), Ordering::Equal);
    assert_eq!(newest(&first, &second), Ordering::Less);
    assert_eq!(newest(&plain, &first), Ordering::Less);
}
