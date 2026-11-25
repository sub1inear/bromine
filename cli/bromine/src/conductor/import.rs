/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::Result;
use bromine_project::{Template, pickle};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::state::State;

const PROS_DEPOTS: [&str; 2] = ["pros-mainline", "kernel-early-access-mainline"];
const PY_SET: &str = "py/set";

#[derive(Deserialize)]
struct ProsConductor {
    #[serde(default)]
    depots: Map<String, Value>,
    #[serde(default)]
    local_templates: Value,
    #[serde(default)]
    early_access_local_templates: Value,
}

#[derive(Deserialize)]
struct ProsDepot {
    location: String,
}

#[derive(Debug, Default)]
pub struct Imported {
    pub depots: usize,
    pub templates: usize,
}

pub fn import(file: &Path, state: &mut State) -> Result<Imported> {
    let conductor: ProsConductor = pickle::read(file)?;
    let mut imported = Imported::default();

    for (name, depot) in conductor.depots {
        if PROS_DEPOTS.contains(&name.as_str()) || state.depots.contains_key(&name) {
            continue;
        }
        if let Ok(depot) = serde_json::from_value::<ProsDepot>(depot) {
            state.depots.insert(name, depot.location);
            imported.depots += 1;
        }
    }

    for entry in [
        conductor.local_templates,
        conductor.early_access_local_templates,
    ]
    .into_iter()
    .flat_map(set_items)
    {
        let Ok(template) = Template::from_value(entry) else {
            continue;
        };
        let from_pros = template
            .origin()
            .is_some_and(|origin| PROS_DEPOTS.contains(&origin));
        let present = template
            .location
            .as_deref()
            .is_some_and(|location| Path::new(location).is_dir());
        let known = state
            .templates
            .iter()
            .any(|t| t.identifier() == template.identifier());
        if !from_pros && present && !known {
            state.register(template);
            imported.templates += 1;
        }
    }
    Ok(imported)
}

fn set_items(value: Value) -> Vec<Value> {
    match value {
        Value::Object(mut map) => match map.remove(PY_SET) {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        },
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}
