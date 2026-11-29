/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::create::{self, NewRoute};
use crate::dialect::{self, Dialect};
use crate::edit::{self, Edit, TextEdit};
use crate::export::{self, Output};
use crate::model::Route;
use crate::parse;

const ID: &str = "id";
const PARAMS: &str = "params";
const DIALECT: &str = "dialect";

#[derive(Debug, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "camelCase")]
enum Request {
    Routes {
        file: PathBuf,
        text: String,
    },
    Route {
        file: PathBuf,
        text: String,
        name: String,
    },
    Edit {
        file: PathBuf,
        text: String,
        name: String,
        edit: Edit,
    },
    Create {
        file: PathBuf,
        text: String,
        #[serde(flatten)]
        route: NewRoute,
    },
    Export {
        file: PathBuf,
        text: String,
        name: String,
        to: String,
    },
}

impl Request {
    fn file(&self) -> &Path {
        match self {
            Request::Routes { file, .. }
            | Request::Route { file, .. }
            | Request::Edit { file, .. }
            | Request::Create { file, .. }
            | Request::Export { file, .. } => file,
        }
    }
}

#[derive(Debug, Serialize)]
struct EditResult {
    edits: Vec<TextEdit>,
    route: Option<Route>,
}

pub fn find_route(text: &str, file: &Path, name: &str, dialect: &Dialect) -> Result<Route> {
    parse::routes(text, file, dialect)?
        .into_iter()
        .find(|route| route.name == name)
        .with_context(|| format!("no route named {name} in {}", file.display()))
}

fn requested_dialect(value: &mut Value) -> Result<Option<&'static Dialect>> {
    let Some(name) = value
        .get_mut(PARAMS)
        .and_then(Value::as_object_mut)
        .and_then(|params| params.remove(DIALECT))
    else {
        return Ok(None);
    };
    let name = name.as_str().context("the dialect is not a string")?;
    dialect::named(name)
        .map(Some)
        .with_context(|| format!("unknown dialect {name}"))
}

fn handle(request: Request, dialect: &'static Dialect) -> Result<Value> {
    match request {
        Request::Routes { file, text } => {
            Ok(serde_json::to_value(parse::routes(&text, &file, dialect)?)?)
        }
        Request::Route { file, text, name } => Ok(serde_json::to_value(find_route(
            &text, &file, &name, dialect,
        )?)?),
        Request::Edit {
            file,
            text,
            name,
            edit,
        } => {
            let route = find_route(&text, &file, &name, dialect)?;
            let edits = edit::edit(&text, dialect, &route, &edit)?;
            let updated = edit::apply_edits(&text, &edits);
            let route = find_route(&updated, &file, &name, dialect).ok();
            Ok(serde_json::to_value(EditResult { edits, route })?)
        }
        Request::Create { file, text, route } => {
            let edits = create::create(&text, &file, dialect, &route)?;
            let updated = edit::apply_edits(&text, &edits);
            let route = find_route(&updated, &file, route.name.trim(), dialect).ok();
            Ok(serde_json::to_value(EditResult { edits, route })?)
        }
        Request::Export {
            file,
            text,
            name,
            to,
        } => {
            let route = find_route(&text, &file, &name, dialect)?;
            let base = file.parent().unwrap_or(Path::new(""));
            let output = Output::resolve(&to, base)?;
            Ok(serde_json::to_value(export::export(
                &text, &route, &output,
            ))?)
        }
    }
}

pub fn respond(line: &str, dialect_for: &dyn Fn(&Path) -> &'static Dialect) -> String {
    let mut id = Value::Null;
    let outcome = serde_json::from_str::<Value>(line)
        .context("the request is not JSON")
        .and_then(|mut value| {
            if let Some(object) = value.as_object_mut() {
                id = object.remove(ID).unwrap_or(Value::Null);
            }
            let requested = requested_dialect(&mut value)?;
            let request = serde_json::from_value::<Request>(value).context("unknown request")?;
            let dialect = requested.unwrap_or_else(|| dialect_for(request.file()));
            handle(request, dialect)
        });
    let response = match outcome {
        Ok(result) => json!({ ID: id, "result": result }),
        Err(error) => json!({ ID: id, "error": { "message": format!("{error:#}") } }),
    };
    response.to_string()
}
