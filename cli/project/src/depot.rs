/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::template::Template;

pub fn parse(json: &str, origin: &str) -> Result<Vec<Template>> {
    let value: Value = serde_json::from_str(json).context("the depot is not valid JSON")?;
    let Value::Array(entries) = value else {
        bail!("the depot is not a list of templates");
    };
    Ok(entries
        .into_iter()
        .filter_map(|entry| Template::from_value(entry).ok())
        .map(|mut template| {
            template.set_origin(origin);
            template
        })
        .collect())
}
