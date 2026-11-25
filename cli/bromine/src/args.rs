/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::{BTreeMap, BTreeSet};

use clap::Command;

const LONG_PREFIX: &str = "--";
const SHORT_RENAMES: [(&str, &str); 3] = [
    ("-ea", "--early-access"),
    ("-nea", "--no-early-access"),
    ("-af", "--after"),
];
const BUILTIN_FLAGS: [&str; 2] = ["help", "version"];

pub type TemplateOptions = BTreeMap<String, String>;

pub fn split(
    root: &Command,
    args: Vec<String>,
    accepting: &[&str],
) -> (Vec<String>, TemplateOptions) {
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| {
            SHORT_RENAMES
                .iter()
                .find(|(short, _)| *short == arg)
                .map_or(arg, |(_, long)| (*long).to_owned())
        })
        .collect();

    let mut known: BTreeSet<String> = BUILTIN_FLAGS.iter().map(|f| (*f).to_owned()).collect();
    known.extend(long_flags(root));
    let mut command = root;
    let mut leaf_start = None;
    let mut skip = 0;
    for (index, arg) in args.iter().enumerate().skip(1) {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if arg.starts_with('-') {
            skip = values_after(command, arg).max(values_after(root, arg));
            continue;
        }
        match command.find_subcommand(arg) {
            Some(sub) => {
                command = sub;
                known.extend(long_flags(sub));
                if sub.get_subcommands().next().is_none() {
                    leaf_start = accepting.contains(&sub.get_name()).then_some(index + 1);
                    break;
                }
            }
            None => break,
        }
    }

    let Some(start) = leaf_start else {
        return (args, TemplateOptions::new());
    };
    let mut kept = args[..start].to_vec();
    let mut options = TemplateOptions::new();
    let mut rest = args[start..].iter();
    while let Some(arg) = rest.next() {
        let Some(flag) = arg.strip_prefix(LONG_PREFIX).filter(|f| !f.is_empty()) else {
            kept.push(arg.clone());
            continue;
        };
        let (name, inline) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (flag, None),
        };
        if known.contains(name) {
            kept.push(arg.clone());
        } else if let Some(value) = inline.or_else(|| rest.next().cloned()) {
            options.insert(name.to_owned(), value);
        }
    }
    (kept, options)
}

fn values_after(command: &Command, arg: &str) -> usize {
    if arg.contains('=') {
        return 0;
    }
    let matches = |candidate: &clap::Arg| match arg.strip_prefix(LONG_PREFIX) {
        Some(long) => candidate.get_long() == Some(long),
        None => arg
            .strip_prefix('-')
            .and_then(|s| s.chars().next())
            .is_some_and(|c| candidate.get_short() == Some(c)),
    };
    command
        .get_arguments()
        .find(|candidate| matches(candidate))
        .filter(|candidate| candidate.get_action().takes_values())
        .map_or(0, |candidate| {
            candidate
                .get_num_args()
                .map_or(1, |range| range.min_values())
        })
}

fn long_flags(command: &Command) -> Vec<String> {
    command
        .get_arguments()
        .flat_map(|arg| {
            arg.get_long()
                .into_iter()
                .chain(arg.get_all_aliases().unwrap_or_default())
        })
        .map(str::to_owned)
        .collect()
}
