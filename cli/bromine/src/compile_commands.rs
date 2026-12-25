/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::ser::PrettyFormatter;

use crate::scratch::Scratch;

pub const WRAPPER_COMMAND: &str = "__compile";
pub const LINK_COMMAND: &str = "__link";
pub const FILE_NAME: &str = "compile_commands.json";
const CAPTURE_VARIABLE: &str = "BROMINE_COMPILE_CAPTURE";
const CAPTURE_PREFIX: &str = "bromine-compile-";
const STEPS_VARIABLE: &str = "BROMINE_BUILD_STEPS";
const STEPS_PREFIX: &str = "bromine-steps-";
const LINKER_VARIABLE: &str = "LD";
const LINKER: &str = "$(ARCHTUPLE)g++";
const INVOCATION_EXTENSION: &str = "json";
const COMPILING_EXTENSION: &str = "compiling";
const COMPILED_EXTENSION: &str = "compiled";
const LINKING_EXTENSION: &str = "linking";
const LINKED_EXTENSION: &str = "linked";
const MAX_ATTEMPTS: u32 = 64;
const INDENT: &[u8] = b"    ";
const FILE_KEY: &str = "file";
const DIRECTORY_KEY: &str = "directory";
const ARGUMENTS_KEY: &str = "arguments";
const INPUT_FILES: [&str; 2] = ["Makefile", bromine_project::project::FILE_NAME];
const MAKEFILE_EXTENSION: &str = "mk";
const COMPILE_FLAG: &str = "-c";
const ISYSTEM_FLAG: &str = "-isystem";
const TARGET_START: usize = 2;
const TARGET_FLAGS: [&str; 2] = ["-target", "armv7ar-none-none-eabi"];
const WINDOWS_FLAGS: [&str; 3] = [
    "-fno-ms-extensions",
    "-fno-ms-compatibility",
    "-fno-delayed-template-parsing",
];
const SEARCH_START: &str = "#include <...> search starts here:";
const SEARCH_END: &str = "End of search list.";
const FRAMEWORK_LABEL: &str = " (framework directory)";
const NOT_COMPILING: [&str; 6] = ["-E", "-S", "-cc1", "-M", "-MM", "-###"];
const IGNORED_FLAGS: [(&str, usize); 19] = [
    ("-c", 0),
    ("-MD", 0),
    ("-MMD", 0),
    ("-MG", 0),
    ("-MP", 0),
    ("-MF", 1),
    ("-MT", 1),
    ("-MQ", 1),
    ("-static", 0),
    ("-shared", 0),
    ("-s", 0),
    ("-rdynamic", 0),
    ("-l", 1),
    ("-L", 1),
    ("-u", 1),
    ("-z", 1),
    ("-T", 1),
    ("-Xlinker", 1),
    ("-o", 1),
];
const LINKER_PREFIXES: [&str; 3] = ["-l", "-L", "-Wl,"];
const PAIRED_FLAGS: [&str; 2] = ["-D", "-I"];
const SOURCE_EXTENSIONS: [&str; 16] = [
    "c", "i", "ii", "m", "mi", "mm", "mii", "C", "cc", "CC", "cp", "cpp", "cxx", "c++", "C++",
    "txx",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "c")]
    C,
    #[serde(rename = "c++")]
    Cxx,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::C, Self::Cxx];

    fn variable(self) -> &'static str {
        match self {
            Self::C => "CC",
            Self::Cxx => "CXX",
        }
    }

    fn compiler(self) -> &'static str {
        match self {
            Self::C => "$(ARCHTUPLE)gcc",
            Self::Cxx => "$(ARCHTUPLE)g++",
        }
    }

    fn clang(self) -> &'static str {
        match self {
            Self::C => "clang",
            Self::Cxx => "clang++",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Cxx => "c++",
        }
    }

    pub fn sysroot_target(self) -> &'static str {
        match self {
            Self::C => "cc-sysroot",
            Self::Cxx => "cxx-sysroot",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.name() == name)
    }
}

#[derive(Serialize, Deserialize)]
struct Invocation {
    language: Language,
    directory: PathBuf,
    arguments: Vec<String>,
}

pub struct Compilation {
    pub language: Language,
    directory: PathBuf,
    flags: Vec<String>,
    file: String,
}

#[derive(Serialize)]
struct Entry<'a> {
    arguments: Vec<&'a str>,
    directory: String,
    file: &'a str,
}

pub fn wrap(args: Vec<OsString>) -> ExitCode {
    let mut args = args.into_iter();
    let language = args
        .next()
        .and_then(|name| Language::parse(&name.to_string_lossy()));
    let (Some(language), Some(compiler)) = (language, args.next()) else {
        eprintln!("Error: {WRAPPER_COMMAND} needs a language and a compiler");
        return ExitCode::FAILURE;
    };
    let args: Vec<OsString> = args.collect();
    if let Some(capture) = env::var_os(CAPTURE_VARIABLE)
        && let Err(error) = record(Path::new(&capture), language, &args)
    {
        eprintln!("Warning: could not record a compile command: {error:#}");
    }
    let mut command = Command::new(&compiler);
    command.args(&args);
    tracked(Step::Compile, command, &compiler)
}

pub fn wrap_link(args: Vec<OsString>) -> ExitCode {
    let mut args = args.into_iter();
    let Some(linker) = args.next() else {
        eprintln!("Error: {LINK_COMMAND} needs a linker");
        return ExitCode::FAILURE;
    };
    let mut command = Command::new(&linker);
    command.args(args);
    tracked(Step::Link, command, &linker)
}

#[derive(Clone, Copy)]
enum Step {
    Compile,
    Link,
}

impl Step {
    fn running(self) -> &'static str {
        match self {
            Self::Compile => COMPILING_EXTENSION,
            Self::Link => LINKING_EXTENSION,
        }
    }

    fn finished(self) -> &'static str {
        match self {
            Self::Compile => COMPILED_EXTENSION,
            Self::Link => LINKED_EXTENSION,
        }
    }
}

fn tracked(step: Step, command: Command, program: &OsString) -> ExitCode {
    let marker = env::var_os(STEPS_VARIABLE).and_then(|steps| {
        unique_file(Path::new(&steps), step.running())
            .map(|(path, _)| path)
            .inspect_err(|error| eprintln!("Warning: could not record a build step: {error:#}"))
            .ok()
    });
    let code = run(command, program);
    if let Some(marker) = marker {
        fs::rename(&marker, marker.with_extension(step.finished())).ok();
    }
    code
}

fn run(mut command: Command, program: &OsString) -> ExitCode {
    match command.status() {
        Ok(status) => status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .map_or(ExitCode::FAILURE, ExitCode::from),
        Err(error) => {
            eprintln!(
                "Error: could not run {}: {error}",
                program.to_string_lossy()
            );
            ExitCode::FAILURE
        }
    }
}

fn record(capture: &Path, language: Language, args: &[OsString]) -> Result<()> {
    let invocation = Invocation {
        language,
        directory: env::current_dir()?,
        arguments: args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect(),
    };
    let contents = serde_json::to_vec(&invocation)?;
    let (_, mut file) = unique_file(capture, INVOCATION_EXTENSION)?;
    Ok(file.write_all(&contents)?)
}

fn unique_file(directory: &Path, extension: &str) -> Result<(PathBuf, fs::File)> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let pid = process::id();
    for attempt in 0..MAX_ATTEMPTS {
        let path = directory.join(format!("{pid}-{stamp}-{attempt}.{extension}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    bail!("no free file name in {}", directory.display())
}

#[derive(Default)]
pub struct Steps {
    pub compiling: u64,
    pub compiled: u64,
    pub linking: u64,
    pub linked: u64,
}

pub struct Capture {
    scratch: Scratch,
    steps: Scratch,
}

impl Capture {
    pub fn new() -> Result<Self> {
        Ok(Self {
            scratch: Scratch::new(CAPTURE_PREFIX)?,
            steps: Scratch::new(STEPS_PREFIX)?,
        })
    }

    pub fn configure(&self, command: &mut Command) -> Result<()> {
        let exe = env::current_exe().context("could not locate the bromine executable")?;
        let exe = make_path(&exe).replace('$', "$$");
        for language in Language::ALL {
            command.arg(format!(
                "{}=\"{exe}\" {WRAPPER_COMMAND} {} {}",
                language.variable(),
                language.name(),
                language.compiler()
            ));
        }
        command.arg(format!(
            "{LINKER_VARIABLE}=\"{exe}\" {LINK_COMMAND} {LINKER}"
        ));
        command.env(CAPTURE_VARIABLE, self.scratch.path());
        command.env(STEPS_VARIABLE, self.steps.path());
        Ok(())
    }

    pub fn steps(&self) -> Steps {
        let mut steps = Steps::default();
        for entry in fs::read_dir(self.steps.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let count = match entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
            {
                Some(COMPILING_EXTENSION) => &mut steps.compiling,
                Some(COMPILED_EXTENSION) => &mut steps.compiled,
                Some(LINKING_EXTENSION) => &mut steps.linking,
                Some(LINKED_EXTENSION) => &mut steps.linked,
                _ => continue,
            };
            *count += 1;
        }
        steps
    }

    pub fn compilations(&self) -> Result<Vec<Compilation>> {
        let mut paths: Vec<PathBuf> = fs::read_dir(self.scratch.path())?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<_>>()?;
        paths.sort();
        let mut compilations = BTreeMap::new();
        for path in paths {
            let invocation: Invocation = serde_json::from_slice(&fs::read(&path)?)
                .with_context(|| format!("could not read {}", path.display()))?;
            for compilation in split(invocation) {
                compilations.insert(compilation.file.clone(), compilation);
            }
        }
        Ok(compilations.into_values().collect())
    }
}

pub fn make_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn split(invocation: Invocation) -> Vec<Compilation> {
    let mut flags = Vec::new();
    let mut sources = Vec::new();
    let mut args = invocation.arguments.into_iter();
    while let Some(arg) = args.next() {
        if NOT_COMPILING.contains(&arg.as_str()) {
            return Vec::new();
        }
        if let Some((_, count)) = IGNORED_FLAGS.iter().find(|(flag, _)| *flag == arg) {
            args.by_ref().take(*count).for_each(drop);
            continue;
        }
        if LINKER_PREFIXES
            .iter()
            .any(|prefix| arg.len() > prefix.len() && arg.starts_with(prefix))
        {
            continue;
        }
        if PAIRED_FLAGS.contains(&arg.as_str()) {
            flags.push(arg);
            flags.extend(args.next());
            continue;
        }
        if !arg.starts_with('-') && is_source(&arg) {
            sources.push(arg);
            continue;
        }
        flags.push(arg);
    }
    sources
        .into_iter()
        .map(|source| Compilation {
            language: invocation.language,
            file: invocation
                .directory
                .join(&source)
                .to_string_lossy()
                .into_owned(),
            directory: invocation.directory.clone(),
            flags: flags.clone(),
        })
        .collect()
}

fn is_source(arg: &str) -> bool {
    Path::new(arg)
        .extension()
        .is_some_and(|extension| SOURCE_EXTENSIONS.iter().any(|known| extension == *known))
}

pub fn search_list(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != SEARCH_START)
        .skip(1)
        .take_while(|line| *line != SEARCH_END)
        .filter(|line| !line.ends_with(FRAMEWORK_LABEL))
        .map(|line| format!("{ISYSTEM_FLAG}{line}"))
        .collect()
}

pub enum Destination {
    Project(PathBuf),
    File(PathBuf),
    Stdout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    Keep,
    Replace,
}

pub fn current(database: &Path, directory: &Path) -> bool {
    let Ok(written) = modified(database) else {
        return false;
    };
    let changed = build_inputs(directory)
        .iter()
        .any(|input| modified(input).is_ok_and(|time| time > written));
    !changed
        && existing(database)
            .is_ok_and(|entries| !entries.is_empty() && entries.iter().all(written_by_bromine))
}

pub fn mark_out_of_date(database: &Path) -> Result<()> {
    OpenOptions::new()
        .write(true)
        .open(database)
        .and_then(|file| file.set_modified(UNIX_EPOCH))
        .with_context(|| format!("could not mark {} out of date", database.display()))
}

fn modified(path: &Path) -> io::Result<SystemTime> {
    fs::metadata(path)?.modified()
}

fn build_inputs(directory: &Path) -> Vec<PathBuf> {
    let makefiles = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == MAKEFILE_EXTENSION)
        });
    INPUT_FILES
        .iter()
        .map(|name| directory.join(name))
        .chain(makefiles)
        .collect()
}

fn written_by_bromine(entry: &Value) -> bool {
    let Some(arguments) = entry.get(ARGUMENTS_KEY).and_then(Value::as_array) else {
        return false;
    };
    let arguments: Vec<&str> = arguments.iter().filter_map(Value::as_str).collect();
    let compiler = arguments.first().is_some_and(|compiler| {
        Language::ALL
            .iter()
            .any(|language| language.clang() == *compiler)
    });
    let target = arguments.get(1) == Some(&COMPILE_FLAG)
        && arguments.get(TARGET_START..TARGET_START + TARGET_FLAGS.len())
            == Some(&TARGET_FLAGS[..]);
    let sysroot = arguments
        .iter()
        .filter_map(|argument| argument.strip_prefix(ISYSTEM_FLAG))
        .all(|include| Path::new(include).exists());
    compiler && target && sysroot
}

fn source_exists(entry: &Value) -> bool {
    let directory = entry
        .get(DIRECTORY_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default();
    entry
        .get(FILE_KEY)
        .and_then(Value::as_str)
        .is_some_and(|file| Path::new(directory).join(file).exists())
}

pub fn write(
    destination: &Destination,
    compilations: &[Compilation],
    sysroots: &BTreeMap<Language, Vec<String>>,
    merge: Merge,
) -> Result<()> {
    let platform: &[&str] = if cfg!(windows) { &WINDOWS_FLAGS } else { &[] };
    let new: BTreeSet<&str> = compilations.iter().map(|c| c.file.as_str()).collect();
    let mut entries: Vec<Value> = match (destination, merge) {
        (Destination::Project(path), Merge::Keep) => existing(path)?
            .into_iter()
            .filter(|entry| written_by_bromine(entry) && source_exists(entry))
            .filter(|entry| {
                entry
                    .get(FILE_KEY)
                    .and_then(Value::as_str)
                    .is_none_or(|file| !new.contains(file))
            })
            .collect(),
        _ => Vec::new(),
    };
    for compilation in compilations {
        let includes = sysroots
            .get(&compilation.language)
            .map_or(&[][..], Vec::as_slice);
        let arguments = [compilation.language.clang(), COMPILE_FLAG]
            .into_iter()
            .chain(TARGET_FLAGS)
            .chain(platform.iter().copied())
            .chain(includes.iter().map(String::as_str))
            .chain(compilation.flags.iter().map(String::as_str))
            .chain([compilation.file.as_str()])
            .collect();
        entries.push(serde_json::to_value(Entry {
            arguments,
            directory: compilation.directory.to_string_lossy().into_owned(),
            file: &compilation.file,
        })?);
    }
    let mut contents = Vec::new();
    let mut serializer =
        serde_json::Serializer::with_formatter(&mut contents, PrettyFormatter::with_indent(INDENT));
    entries.serialize(&mut serializer)?;
    match destination {
        Destination::Project(path) | Destination::File(path) => fs::write(path, &contents)
            .with_context(|| format!("could not write {}", path.display())),
        Destination::Stdout => Ok(io::stdout().lock().write_all(&contents)?),
    }
}

fn existing(path: &Path) -> Result<Vec<Value>> {
    match fs::read(path) {
        Ok(contents) => Ok(serde_json::from_slice(&contents).unwrap_or_default()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

impl Compilation {
    pub fn languages(compilations: &[Self]) -> BTreeSet<Language> {
        compilations.iter().map(|c| c.language).collect()
    }
}
