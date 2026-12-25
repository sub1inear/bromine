/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::{Path, PathBuf};

use bromine_project::project::{Action, ApplyOptions, FILE_NAME, Interaction, Project};
use bromine_project::template::Template;
use bromine_project::{archive, depot};
use serde_json::{Value, json};

const PROS_PROJECT: &str = include_str!("data/project.pros");

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bromine-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.0.join(file)).ok()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[derive(Default)]
struct Answers {
    confirm: bool,
    questions: usize,
    warnings: usize,
}

impl Interaction for Answers {
    fn confirm(&mut self, _question: &str, _default: bool) -> bool {
        self.questions += 1;
        self.confirm
    }

    fn warn(&mut self, _message: &str) {
        self.warnings += 1;
    }
}

fn template(value: Value) -> Template {
    Template::from_value(value).unwrap()
}

fn kernel(version: &str, source: &Path, system: &[&str], user: &[&str]) -> Template {
    let mut kernel = template(json!({
        "name": "kernel", "version": version, "target": "v5",
        "metadata": {"output": "bin/monolith.bin"},
        "system_files": system, "user_files": user,
    }));
    kernel.location = Some(source.to_string_lossy().into_owned());
    kernel
}

fn library(supported: Option<&str>) -> Template {
    template(json!({
        "name": "LemLib", "version": "0.5.6", "target": "v5", "supported_kernels": supported,
    }))
}

#[test]
fn a_pros_project_survives_a_round_trip() {
    let scratch = Scratch::new("round-trip");
    scratch.write(FILE_NAME, PROS_PROJECT);
    let project = Project::load(&scratch.0.join(FILE_NAME)).unwrap();
    assert_eq!(project.name(), "caf\u{e9} \u{1f916}");
    assert_eq!(project.output(), "bin/monolith.bin");
    project.save().unwrap();
    let saved = scratch.read(FILE_NAME).unwrap();
    let before: Value = serde_json::from_str(PROS_PROJECT).unwrap();
    let after: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(before, after);
    assert!(saved.is_ascii());
    Project::load(&scratch.0.join(FILE_NAME))
        .unwrap()
        .save()
        .unwrap();
    assert_eq!(scratch.read(FILE_NAME).unwrap(), saved);
}

#[test]
fn damaged_projects_are_errors() {
    let scratch = Scratch::new("damaged");
    for text in [
        "",
        "{",
        "[]",
        "null",
        "{\"py/state\": 3}",
        "{\"target\": 5}",
    ] {
        scratch.write(FILE_NAME, text);
        assert!(
            Project::load(&scratch.0.join(FILE_NAME)).is_err(),
            "{text:?}"
        );
        assert_eq!(scratch.read(FILE_NAME).unwrap(), text);
    }
}

#[test]
fn projects_are_found_from_their_subdirectories() {
    let scratch = Scratch::new("find");
    scratch.write(FILE_NAME, PROS_PROJECT);
    scratch.write("src/deep/main.cpp", "");
    let file = scratch.0.join(FILE_NAME);
    for start in ["", "src", "src/deep", "src/deep/main.cpp", FILE_NAME] {
        assert_eq!(
            Project::find(&scratch.0.join(start)).as_ref(),
            Some(&file),
            "{start}"
        );
    }
    assert_eq!(Project::find(&scratch.0.join("missing")), None);
}

#[test]
fn upgrades_replace_system_files_and_keep_user_files() {
    let old = Scratch::new("old-kernel");
    let new = Scratch::new("new-kernel");
    let root = Scratch::new("upgrade");
    old.write("include/api.h", "old");
    old.write("include/gone/old.h", "old");
    old.write("src/main.cpp", "old");
    new.write("include/api.h", "new");
    new.write("src/main.cpp", "new");
    new.write("src/main.c", "new");
    let first = kernel(
        "4.2.2",
        &old.0,
        &["include/api.h", "include\\gone\\old.h"],
        &["src/main.cpp"],
    );
    let second = kernel(
        "4.2.3",
        &new.0,
        &["include/api.h"],
        &["src/main.cpp", "src/main.c"],
    );
    let options = ApplyOptions {
        remove_empty_directories: true,
        ..ApplyOptions::default()
    };
    let mut answers = Answers::default();
    let mut project = Project::create(&root.0, "robot", "V5").unwrap();
    assert_eq!(project.action_for(&first), Action::Installable);
    project.apply(&first, options, &mut answers).unwrap();
    root.write("src/main.cpp", "mine");
    assert_eq!(project.action_for(&first), Action::AlreadyInstalled);
    assert_eq!(project.action_for(&second), Action::Upgradable);

    project.apply(&second, options, &mut answers).unwrap();
    assert_eq!(answers.questions, 0);
    assert_eq!(root.read("include/api.h").as_deref(), Some("new"));
    assert_eq!(root.read("src/main.cpp").as_deref(), Some("mine"));
    assert_eq!(root.read("src/main.c"), None);
    assert!(!root.0.join("include/gone").exists());
    let saved = Project::load(&root.0.join(FILE_NAME)).unwrap();
    assert_eq!(saved.kernel().unwrap().version, "4.2.3");
    assert_eq!(saved.action_for(&first), Action::Downgradable);

    project.remove("kernel", false, true).unwrap();
    assert_eq!(root.read("include/api.h"), None);
    assert_eq!(root.read("src/main.cpp").as_deref(), Some("mine"));
    assert!(project.kernel().is_none());
}

#[test]
fn existing_files_are_only_overwritten_with_permission() {
    let source = Scratch::new("overwrite-source");
    let root = Scratch::new("overwrite");
    source.write("Makefile", "template");
    root.write("Makefile", "mine");
    let kernel = kernel("4.2.3", &source.0, &["Makefile"], &[]);
    let mut project = Project::create(&root.0, "robot", "v5").unwrap();

    let mut refuse = Answers::default();
    assert!(
        project
            .apply(&kernel, ApplyOptions::default(), &mut refuse)
            .is_err()
    );
    assert_eq!(refuse.questions, 1);
    assert_eq!(root.read("Makefile").as_deref(), Some("mine"));
    assert!(project.kernel().is_none());

    let mut accept = Answers {
        confirm: true,
        ..Answers::default()
    };
    project
        .apply(&kernel, ApplyOptions::default(), &mut accept)
        .unwrap();
    assert_eq!(root.read("Makefile").as_deref(), Some("template"));
}

#[test]
fn deprecated_user_files_stay_until_confirmed() {
    let source = Scratch::new("deprecated-source");
    source.write("src/old.cpp", "template");
    for confirm in [false, true] {
        let root = Scratch::new(&format!("deprecated-{confirm}"));
        let mut project = Project::create(&root.0, "robot", "v5").unwrap();
        let mut answers = Answers {
            confirm,
            ..Answers::default()
        };
        let options = ApplyOptions::default();
        let first = kernel("4.2.2", &source.0, &[], &["src/old.cpp"]);
        let second = kernel("4.2.3", &source.0, &[], &[]);
        project.apply(&first, options, &mut answers).unwrap();
        project.apply(&second, options, &mut answers).unwrap();
        assert_eq!(answers.questions, 1);
        assert_eq!(answers.warnings, usize::from(!confirm));
        assert_eq!(root.read("src/old.cpp").is_some(), !confirm);
        let kept = &project.kernel().unwrap().user_files;
        assert_eq!(kept.contains(&"src/old.cpp".to_owned()), !confirm);
    }
}

#[test]
fn templates_cannot_reach_outside_the_project() {
    let source = Scratch::new("escape-source");
    let root = Scratch::new("escape");
    let mut project = Project::create(&root.0, "robot", "v5").unwrap();
    for file in ["../evil", "/evil", "C:\\evil", "a/../../evil", "..\\evil"] {
        for (system, user) in [(vec![file], vec![]), (vec![], vec![file])] {
            let kernel = kernel("4.2.3", &source.0, &system, &user);
            assert!(
                project
                    .apply(&kernel, ApplyOptions::default(), &mut Answers::default())
                    .is_err(),
                "{file}"
            );
        }
    }
}

#[test]
fn libraries_need_a_kernel_they_support() {
    let source = Scratch::new("library-source");
    let root = Scratch::new("library");
    let mut project = Project::create(&root.0, "robot", "v5").unwrap();
    assert_eq!(
        project.action_for(&library(Some("^4.0.0"))),
        Action::NotApplicable
    );
    project
        .apply(
            &kernel("4.2.3+bromine.2", &source.0, &[], &[]),
            ApplyOptions::default(),
            &mut Answers::default(),
        )
        .unwrap();
    for (supported, action) in [
        (None, Action::Installable),
        (Some("^4.0.0"), Action::Installable),
        (Some("^4.0.0,!=4.1.*"), Action::Installable),
        (Some("!=4.2"), Action::NotApplicable),
        (Some("^3.8.0"), Action::NotApplicable),
        (Some("nonsense"), Action::NotApplicable),
    ] {
        assert_eq!(
            project.action_for(&library(supported)),
            action,
            "{supported:?}"
        );
    }
}

#[test]
fn archives_round_trip() {
    let source = Scratch::new("archive-source");
    let output = Scratch::new("archive-output");
    source.write("bin/libpros.a", "library");
    source.write("include/api.h", "header");
    let zip = output.0.join("kernel@4.2.3.zip");
    let descriptor = kernel(
        "4.2.3",
        &source.0,
        &["firmware/libpros.a", "include/api.h"],
        &[],
    );
    let files = [
        ("bin/libpros.a".to_owned(), "firmware/libpros.a".to_owned()),
        ("include/api.h".to_owned(), "include/api.h".to_owned()),
    ];
    archive::write(&zip, &descriptor, &source.0, &files).unwrap();
    assert!(archive::is_zip(&zip));
    let read = archive::read_descriptor(&zip).unwrap();
    assert_eq!(read.identifier(), "kernel@4.2.3");
    assert_eq!(read.system_files, descriptor.system_files);
    assert_eq!(read.location, None);
    archive::extract(&zip, &output.0).unwrap();
    assert_eq!(
        output.read("firmware/libpros.a").as_deref(),
        Some("library")
    );
    assert_eq!(output.read("include/api.h").as_deref(), Some("header"));
}

#[test]
fn archives_cannot_write_outside_their_directory() {
    let source = Scratch::new("slip-source");
    let output = Scratch::new("slip-output");
    source.write("file", "evil");
    let descriptor = kernel("4.2.3", &source.0, &[], &[]);
    for name in ["../evil", "/evil", "C:/evil", "a/../../evil"] {
        let zip = source.0.join("slip.zip");
        let files = [("file".to_owned(), name.to_owned())];
        archive::write(&zip, &descriptor, &source.0, &files).unwrap();
        assert!(
            archive::extract(&zip, &output.0.join("inner")).is_err(),
            "{name}"
        );
        assert_eq!(output.read("evil"), None);
    }
}

#[test]
fn depots_skip_only_the_broken_entries() {
    let listing = json!([
        {"name": "pros", "version": "4.2.3", "target": "v5",
         "metadata": {"location": "https://example.com/kernel.zip"}},
        {"name": "no-version"},
        {"name": "bad", "version": "beta"},
        7,
        {"py/object": "pros.conductor.templates.base_template.BaseTemplate",
         "name": "LemLib", "version": "0.5", "target": "v5", "supported_kernels": "^4.0.0",
         "metadata": {"l": "https://example.com/lemlib.zip"}},
    ]);
    let templates = depot::parse(&listing.to_string(), "test").unwrap();
    let found: Vec<_> = templates
        .iter()
        .map(|t| (t.identifier(), t.origin(), t.download_url()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "kernel@4.2.3".to_owned(),
                Some("test"),
                Some("https://example.com/kernel.zip")
            ),
            (
                "LemLib@0.5.0".to_owned(),
                Some("test"),
                Some("https://example.com/lemlib.zip")
            ),
        ]
    );
    for text in ["", "{}", "null", "[{]"] {
        assert!(depot::parse(text, "test").is_err(), "{text:?}");
    }
}
