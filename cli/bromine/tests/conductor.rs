/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod support;

use std::fs;

use serde_json::{Value, json};
use support::{Sandbox, Server};

const DEPOT: &str = "/depot.json";

struct Shop {
    sandbox: Sandbox,
    server: Server,
    listing: Vec<Value>,
}

impl Shop {
    fn new() -> Self {
        let shop = Self {
            sandbox: Sandbox::new(),
            server: Server::new(),
            listing: Vec::new(),
        };
        shop.server.set(DEPOT, "[]");
        let url = shop.server.url(DEPOT);
        shop.sandbox
            .ok(&["conductor", "add-depot", "test-depot", &url]);
        shop
    }

    fn publish(&mut self, name: &str, version: &str, kernels: Option<&str>) {
        let source = format!("source/{name}-{version}");
        let file = |path: &str| format!("{source}/{path}");
        let identifier = format!("{name}@{version}");
        self.sandbox
            .write(&file(&format!("include/{name}/api.h")), &identifier);
        self.sandbox
            .write(&file(&format!("src/{name}.cpp")), &identifier);
        let header = format!("include/{name}/*.h");
        let user = format!("src/{name}.cpp");
        let mut args = vec!["conductor", "create-template", &source, name, version];
        args.extend(["--system", &header, "--user", &user, "--target", "v5"]);
        args.extend(["--destination", "source"]);
        args.extend(kernels.iter().flat_map(|kernels| ["--kernels", kernels]));
        self.sandbox.ok(&args);
        let zip = fs::read(self.sandbox.path(&format!("source/{identifier}.zip"))).unwrap();
        let path = format!("/{name}-{version}.zip");
        self.server.set(&path, zip);
        self.list(json!({
            "name": name, "version": version, "target": "v5", "supported_kernels": kernels,
            "metadata": {"location": self.server.url(&path)},
        }));
    }

    fn list(&mut self, entry: Value) {
        self.listing.push(entry);
        self.server
            .set(DEPOT, Value::from(self.listing.clone()).to_string());
        fs::remove_dir_all(self.sandbox.path("home/cache/depots")).ok();
    }

    fn new_project(&self, version: &str) {
        let args = ["conductor", "new-project", "robot", "v5", version];
        self.sandbox
            .ok(&[&args[..], &["--no-default-libs"]].concat());
    }

    fn installed(&self) -> Vec<(String, String)> {
        let run = self
            .sandbox
            .ok(&["conductor", "info-project", "--project", "robot"]);
        let report = &run.result("project-report")["project"]["templates"];
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        report
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (text(&t["name"]), text(&t["version"])))
            .collect()
    }
}

fn pairs(templates: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(name, version): &(&str, &str)| ((*name).to_owned(), (*version).to_owned());
    templates.iter().map(owned).collect()
}

#[test]
fn a_project_goes_from_new_to_upgraded_to_uninstalled() {
    let mut shop = Shop::new();
    shop.publish("kernel", "4.2.2", None);
    shop.publish("LemLib", "0.5.5", Some("^4.0.0"));
    shop.new_project("latest");
    assert_eq!(shop.installed(), pairs(&[("kernel", "4.2.2")]));

    let project = ["--project", "robot"];
    let run = |args: &[&str]| shop.sandbox.ok(&[&["conductor"], args, &project].concat());
    run(&["install", "LemLib"]);
    shop.sandbox.write("robot/src/LemLib.cpp", "mine");

    shop.publish("kernel", "4.2.3+bromine.2", None);
    shop.publish("kernel", "4.2.3", None);
    shop.publish("LemLib", "0.5.6", Some("^4.2.3"));
    shop.publish("LemLib", "0.6.0", Some("^5.0.0"));
    let run = |args: &[&str]| shop.sandbox.ok(&[&["conductor"], args, &project].concat());
    let report = run(&["info-project", "--ls-upgrades"]);
    let templates = &report.result("project-report")["project"]["templates"];
    assert_eq!(
        templates[1]["upgrades"],
        json!(["4.2.3+bromine.2", "4.2.3"])
    );

    run(&["upgrade"]);
    assert_eq!(
        shop.installed(),
        pairs(&[("LemLib", "0.5.6"), ("kernel", "4.2.3+bromine.2")])
    );
    let read = |file: &str| shop.sandbox.read(file);
    assert_eq!(
        read("robot/include/LemLib/api.h").as_deref(),
        Some("LemLib@0.5.6")
    );
    assert_eq!(read("robot/src/LemLib.cpp").as_deref(), Some("mine"));

    run(&["uninstall", "LemLib", "--no-make-clean"]);
    assert_eq!(shop.installed(), pairs(&[("kernel", "4.2.3+bromine.2")]));
    assert!(!shop.sandbox.path("robot/include/LemLib").exists());
    assert_eq!(read("robot/src/LemLib.cpp").as_deref(), Some("mine"));
}

#[test]
fn a_failed_new_project_leaves_no_project_behind() {
    let mut shop = Shop::new();
    shop.publish("kernel", "4.2.3", None);
    for version in ["9.9.9", "nonsense"] {
        shop.sandbox
            .fails(&["conductor", "new-project", "robot", "v5", version]);
        assert!(!shop.sandbox.path("robot/project.pros").exists());
    }
    shop.new_project("4.2.3");
    let error = shop.sandbox.fails(&["conductor", "new-project", "robot"]);
    assert!(error.contains("already exists"), "{error}");
}

#[test]
fn an_unreachable_depot_falls_back_to_its_last_copy() {
    let mut shop = Shop::new();
    shop.publish("kernel", "4.2.3", None);
    let query = ["conductor", "query-templates", "--force-refresh"];
    shop.sandbox.ok(&query);
    shop.server.clear();
    let run = shop.sandbox.ok(&query);
    assert!(run.text("warning").contains("using the last copy"));
    let rows = run.result("template-query").as_array().unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn a_broken_download_is_an_error_and_keeps_the_project() {
    let mut shop = Shop::new();
    shop.publish("kernel", "4.2.2", None);
    shop.new_project("latest");
    shop.publish("kernel", "4.2.3", None);
    let zip = fs::read(shop.sandbox.path("source/kernel@4.2.3.zip")).unwrap();
    for body in [&b"not a zip"[..], &zip[..zip.len() / 2], b""] {
        shop.server.set("/kernel-4.2.3.zip", body);
        shop.sandbox
            .fails(&["conductor", "upgrade", "--project", "robot"]);
        assert_eq!(shop.installed(), pairs(&[("kernel", "4.2.2")]));
        assert_eq!(
            shop.sandbox.read("robot/include/kernel/api.h").as_deref(),
            Some("kernel@4.2.2")
        );
    }
}

#[test]
fn template_names_cannot_leave_the_cache() {
    let mut shop = Shop::new();
    shop.publish("kernel", "4.2.3", None);
    shop.sandbox.write("victim@1.0.0/precious", "keep");
    for name in ["../../victim", "..\\..\\victim", "a/../../../victim"] {
        shop.sandbox.write("evil/file", "evil");
        shop.sandbox.write(
            "evil/template.pros",
            json!({"name": name, "version": "1.0.0", "target": "v5"}).to_string(),
        );
        shop.sandbox.fails(&["conductor", "fetch", "evil"]);
        shop.list(json!({
            "name": name, "version": "1.0.0", "target": "v5",
            "metadata": {"location": shop.server.url("/kernel-4.2.3.zip")},
        }));
        shop.sandbox.run(&["conductor", "fetch", name]);
        let victim = fs::read_dir(shop.sandbox.path("victim@1.0.0")).unwrap();
        assert_eq!(victim.count(), 1, "{name}");
        assert!(!shop.sandbox.path("victim@1.0.0.zip").exists());
        assert_eq!(
            shop.sandbox.read("victim@1.0.0/precious").as_deref(),
            Some("keep")
        );
    }
}
