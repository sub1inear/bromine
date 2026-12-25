/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![cfg(unix)]

mod support;

use std::fs::File;
use std::time::{Duration, SystemTime};

use serde_json::Value;
use support::{Run, Sandbox};

const MAKEFILE: &str = "ARCHTUPLE=
BINDIR=bin
CC:=$(ARCHTUPLE)gcc
CXX:=$(ARCHTUPLE)g++
LD:=$(ARCHTUPLE)g++
INCLUDE=-Iinclude
CFLAGS=-D NAME=1
quick: $(BINDIR)/robot
$(BINDIR)/robot: $(BINDIR)/a.o $(BINDIR)/b.o
\t$(LD) $^ -o $@
$(BINDIR)/%.o: src/%.c
\t@mkdir -p $(BINDIR)
\t$(CC) -c $(INCLUDE) $(CFLAGS) -MMD -MF $@.d -o $@ $<
$(BINDIR)/%.o: src/%.cpp
\t@mkdir -p $(BINDIR)
\t$(CXX) -c $(INCLUDE) $(CFLAGS) -o $@ $<
clean:
\trm -f bin/a.o bin/b.o bin/robot
cc-sysroot:
\t@echo | $(CC) -c -x c $(CFLAGS) --verbose -o /dev/null -
cxx-sysroot:
\t@echo | $(CXX) -c -x c++ $(CFLAGS) --verbose -o /dev/null -
";
const DATABASE: &str = "compile_commands.json";

fn project() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.write("Makefile", MAKEFILE);
    sandbox.write("project.pros", "{}");
    sandbox.write("include/a.h", "");
    sandbox.write(
        "src/a.c",
        "#include \"a.h\"\nint a(void) { return NAME; }\n",
    );
    sandbox.write("src/b.cpp", "int main() { return 0; }\n");
    let inputs = ["Makefile", "project.pros", "src/a.c", "src/b.cpp"];
    age(&sandbox, &inputs, Duration::from_secs(60));
    sandbox
}

fn age(sandbox: &Sandbox, files: &[&str], by: Duration) {
    for file in files {
        let file = File::options()
            .write(true)
            .open(sandbox.path(file))
            .unwrap();
        file.set_modified(SystemTime::now() - by).unwrap();
    }
}

fn run(sandbox: &Sandbox, args: &[&str]) -> Run {
    let mut command = sandbox.command(&[&["--json"], args].concat());
    Run::new(
        command
            .env("BROMINE_SYSTEM_TOOLCHAIN", "1")
            .output()
            .unwrap(),
    )
}

fn entries(sandbox: &Sandbox) -> Vec<Value> {
    serde_json::from_str(&sandbox.read(DATABASE).unwrap()).unwrap()
}

fn files(sandbox: &Sandbox) -> Vec<String> {
    let mut files: Vec<String> = entries(sandbox)
        .iter()
        .map(|entry| {
            entry["file"]
                .as_str()
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    files.sort();
    files
}

#[test]
fn a_build_describes_every_file() {
    let sandbox = project();
    let run = run(&sandbox, &["make"]);
    assert!(run.success, "{run:?}");
    assert_eq!(run.result("make")["entries"], 2);
    assert!(sandbox.path("bin/robot").exists());
    assert_eq!(files(&sandbox), ["a.c", "b.cpp"]);
    let entries = entries(&sandbox);
    let entry = entries
        .iter()
        .find(|e| e["file"].as_str().unwrap().ends_with("a.c"));
    let arguments: Vec<&str> = entry.unwrap()["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|argument| argument.as_str().unwrap())
        .collect();
    assert_eq!(
        arguments[..4],
        ["clang", "-c", "-target", "armv7ar-none-none-eabi"]
    );
    assert!(arguments[4].starts_with("-isystem/"), "{arguments:?}");
    let end = &arguments[arguments.len() - 4..];
    assert_eq!(end[..3], ["-Iinclude", "-D", "NAME=1"]);
    assert!(end[3].ends_with("/src/a.c"));
}

#[test]
fn later_builds_update_the_database() {
    let sandbox = project();
    assert!(run(&sandbox, &["make"]).success);
    let outputs = ["bin/a.o", "bin/b.o", "bin/robot"];
    age(&sandbox, &outputs, Duration::from_secs(30));
    sandbox.write("src/a.c", "int a(void) { return 2; }\n");
    let again = run(&sandbox, &["make"]);
    assert_eq!(again.result("make")["entries"], 1);
    assert_eq!(files(&sandbox), ["a.c", "b.cpp"]);
    let nothing = run(&sandbox, &["make"]);
    assert_eq!(nothing.result("make")["entries"], 0);
    assert_eq!(files(&sandbox), ["a.c", "b.cpp"]);
    sandbox.write("Makefile", MAKEFILE.replace("NAME=1", "NAME=5"));
    assert_eq!(run(&sandbox, &["make"]).result("make")["entries"], 2);
    assert!(sandbox.read(DATABASE).unwrap().contains("NAME=5"));
}

#[test]
fn framework_folders_do_not_make_the_database_out_of_date() {
    let sandbox = project();
    let verbose = "--verbose -o /dev/null -";
    let labelled = format!(
        "{verbose} 2>&1 | awk '/^End of search/ {{ print \" /none (framework directory)\" }} {{ print }}'"
    );
    sandbox.write("Makefile", MAKEFILE.replace(verbose, &labelled));
    age(&sandbox, &["Makefile"], Duration::from_secs(60));
    assert_eq!(run(&sandbox, &["make"]).result("make")["entries"], 2);
    assert!(!sandbox.read(DATABASE).unwrap().contains("framework"));
    assert_eq!(run(&sandbox, &["make"]).result("make")["entries"], 0);
}

#[test]
fn a_failed_build_is_an_error_and_is_retried_in_full() {
    let sandbox = project();
    sandbox.write("src/b.cpp", "int main() { return missing; }\n");
    let failed = run(&sandbox, &["make"]);
    assert!(!failed.success);
    assert!(failed.text("error").contains("failed to build"));
    let shown = |record: &Value| {
        record["text"]
            .as_str()
            .is_some_and(|t| t.contains("missing"))
    };
    assert!(failed.records.iter().any(shown), "{failed:?}");
    sandbox.write("src/b.cpp", "int main() { return 0; }\n");
    assert_eq!(run(&sandbox, &["make"]).result("make")["entries"], 2);
}

#[test]
fn a_sandboxed_build_leaves_the_project_alone() {
    let sandbox = project();
    let run = run(
        &sandbox,
        &[
            "build-compile-commands",
            "--sandbox",
            "--compile-commands",
            "out.json",
        ],
    );
    assert!(run.success, "{run:?}");
    assert!(!sandbox.path("bin").exists());
    assert!(!sandbox.path(DATABASE).exists());
    let written: Vec<Value> = serde_json::from_str(&sandbox.read("out.json").unwrap()).unwrap();
    assert_eq!(written.len(), 2);
}

#[test]
fn targets_reach_make() {
    let sandbox = project();
    assert!(run(&sandbox, &["make"]).success);
    assert!(run(&sandbox, &["make", "clean"]).success);
    assert!(!sandbox.path("bin/robot").exists());
    assert_eq!(files(&sandbox), ["a.c", "b.cpp"]);
    assert!(!run(&sandbox, &["make", "nonsense"]).success);
}
