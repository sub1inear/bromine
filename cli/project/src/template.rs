/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use anyhow::{Result, bail};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::pickle;
use crate::version::{self, Spec};

pub const DESCRIPTOR: &str = "template.pros";
pub const KERNEL: &str = "kernel";
pub const EXTERNAL_TEMPLATE_CLASS: &str =
    "pros.conductor.templates.external_template.ExternalTemplate";
pub const LOCAL_TEMPLATE_CLASS: &str = "pros.conductor.templates.local_template.LocalTemplate";

const KERNEL_ALIASES: [&str; 2] = ["pros", "kernal"];
const PATH_CHARACTERS: [char; 3] = ['/', '\\', ':'];
const LATEST: &str = "latest";
const ANY_VERSION: &str = ">=0";
const ORIGIN: &str = "origin";
const LOCATION: &str = "location";
const METADATA_ALIASES: [(&str, &str); 3] = [("depot", ORIGIN), ("d", "depot"), ("l", LOCATION)];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub supported_kernels: Option<String>,
    #[serde(default)]
    pub metadata: Map<String, Value>,
    #[serde(default)]
    pub system_files: Vec<String>,
    #[serde(default)]
    pub user_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Template {
    pub fn from_value(value: Value) -> Result<Self> {
        let mut template: Self = serde_json::from_value(pickle::unwrap_state(value)?)?;
        template.normalize()?;
        Ok(template)
    }

    pub fn read_descriptor(path: &Path) -> Result<Self> {
        let mut template: Self = pickle::read(path)?;
        template.normalize()?;
        Ok(template)
    }

    pub fn descriptor(&self) -> Result<String> {
        let mut state = self.clone();
        state.location = None;
        state.extra.remove(pickle::PY_OBJECT);
        pickle::encode(EXTERNAL_TEMPLATE_CLASS, &state)
    }

    pub(crate) fn normalize(&mut self) -> Result<()> {
        if KERNEL_ALIASES.contains(&self.name.as_str()) {
            self.name = KERNEL.to_owned();
        }
        self.version = version::coerce(&self.version)?.to_string();
        rename_metadata(&mut self.metadata);
        Ok(())
    }

    pub fn identifier(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }

    pub fn directory_name(&self) -> Result<String> {
        if self.name.is_empty() || self.name.contains(PATH_CHARACTERS) {
            bail!("`{}` is not a valid template name", self.name);
        }
        Ok(self.identifier())
    }

    pub fn parsed_version(&self) -> Version {
        version::coerce(&self.version).unwrap_or_else(|_| Version::new(0, 0, 0))
    }

    pub fn origin(&self) -> Option<&str> {
        self.metadata.get(ORIGIN).and_then(Value::as_str)
    }

    pub fn set_origin(&mut self, origin: &str) {
        self.metadata
            .insert(ORIGIN.to_owned(), Value::String(origin.to_owned()));
    }

    pub fn download_url(&self) -> Option<&str> {
        self.metadata.get(LOCATION).and_then(Value::as_str)
    }

    pub fn metadata_str(&self, key: &str) -> Option<&str> {
        self.metadata.get(key).and_then(Value::as_str)
    }

    pub fn supports_kernel(&self, kernel: &Version) -> bool {
        match self.supported_kernels.as_deref().map(str::parse::<Spec>) {
            Some(Ok(spec)) => spec.matches(kernel),
            Some(Err(_)) => false,
            None => true,
        }
    }

    pub fn satisfies(&self, query: &Query, kernel: Option<&Version>) -> bool {
        query.name.as_ref().is_none_or(|name| *name == self.name)
            && query
                .target
                .as_ref()
                .is_none_or(|target| self.target.as_ref() == Some(target))
            && query.version.matches(&self.parsed_version())
            && kernel.is_none_or(|kernel| self.supports_kernel(kernel))
            && query
                .metadata
                .iter()
                .all(|(key, wanted)| self.metadata.get(key).is_none_or(|value| value == wanted))
    }
}

impl fmt::Display for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.identifier())
    }
}

fn rename_metadata(metadata: &mut Map<String, Value>) {
    for (alias, key) in METADATA_ALIASES {
        if !metadata.contains_key(key)
            && let Some(value) = metadata.remove(alias)
        {
            metadata.insert(key.to_owned(), value);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Query {
    pub name: Option<String>,
    pub version: Spec,
    pub target: Option<String>,
    pub metadata: Map<String, Value>,
}

impl Query {
    pub fn parse(spec: Option<&str>, options: BTreeMap<String, String>) -> Result<Self> {
        let (name, version) = match spec {
            Some(spec) if spec.matches('@').count() > 1 => bail!("malformed identifier `{spec}`"),
            Some(spec) => match spec.split_once('@') {
                Some((name, version)) => (Some(name), Some(version.to_owned())),
                None => (Some(spec), None),
            },
            None => (None, None),
        };
        let mut options = options;
        let version = version.or_else(|| options.remove("version"));
        let target = options.remove("target");
        let name = name.map(str::to_owned).or_else(|| options.remove("name"));
        let mut metadata: Map<String, Value> = options
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        rename_metadata(&mut metadata);

        let version = match version.as_deref() {
            None | Some(LATEST) => ANY_VERSION,
            Some(version) => version,
        };
        Ok(Self {
            name: name.filter(|n| !n.is_empty()).map(|n| canonical_name(&n)),
            version: version.parse()?,
            target,
            metadata,
        })
    }

    pub fn named(name: &str) -> Self {
        Self {
            name: Some(canonical_name(name)),
            version: Spec::any(),
            target: None,
            metadata: Map::new(),
        }
    }

    pub fn with_version(mut self, version: Spec) -> Self {
        self.version = version;
        self
    }

    pub fn with_target(mut self, target: &str) -> Self {
        self.target = Some(target.to_owned());
        self
    }

    pub fn identifier(&self) -> String {
        let name = self.name.as_deref().unwrap_or("*");
        match self.version.as_str() {
            "" => name.to_owned(),
            version => format!("{name}@{version}"),
        }
    }
}

impl fmt::Display for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.identifier())
    }
}

fn canonical_name(name: &str) -> String {
    if KERNEL_ALIASES.contains(&name) {
        KERNEL.to_owned()
    } else {
        name.to_owned()
    }
}
