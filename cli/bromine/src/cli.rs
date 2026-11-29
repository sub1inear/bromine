/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;

use bromine_path::DIALECTS;
use clap::builder::PossibleValuesParser;
use clap::{Args, Parser, Subcommand, ValueEnum};

pub const PROJECT_DEFAULT: &str = ".";
pub const DEFAULT_TEMPLATE_LIMIT: usize = 15;
pub const PROS_CLI_VERSION: &str = "3.5.6";

#[derive(Debug, Parser)]
#[command(
    name = "bromine",
    version,
    about = "Build, upload and manage Bromine OS and PROS projects"
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Args)]
pub struct GlobalArgs {
    #[arg(long, global = true, help = "Print one JSON object per line")]
    pub json: bool,
    #[arg(long, global = true, hide = true)]
    pub machine_output: bool,
    #[arg(long, global = true, help = "Print more detail")]
    pub verbose: bool,
    #[arg(long, global = true, help = "Print debugging detail")]
    pub debug: bool,
    #[arg(
        short = 'l',
        long = "log",
        global = true,
        value_enum,
        ignore_case = true,
        help = "Logging level"
    )]
    pub log: Option<LogLevel>,
    #[arg(long, global = true, hide = true, num_args = 2, value_names = ["FILE", "LEVEL"])]
    pub logfile: Option<Vec<String>>,
    #[arg(long, global = true, hide = true)]
    pub no_sentry: bool,
    #[arg(long, global = true, hide = true)]
    pub no_analytics: bool,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
#[value(rename_all = "UPPER")]
pub enum LogLevel {
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(visible_aliases = ["build", "m"], about = "Build a project")]
    Make(MakeArgs),
    #[command(hide = true, about = "Build a project and write compile_commands.json")]
    BuildCompileCommands(BuildCompileCommandsArgs),
    #[command(
        visible_alias = "mu",
        hide = true,
        about = "Build a project and upload it"
    )]
    MakeUpload(MakeUploadArgs),
    #[command(
        visible_alias = "mut",
        hide = true,
        about = "Build a project, upload it and open a terminal"
    )]
    MakeUploadTerminal(MakeUploadArgs),
    #[command(visible_alias = "u", about = "Upload a program to a V5")]
    Upload(UploadArgs),
    #[command(
        visible_alias = "ut",
        hide = true,
        about = "Upload a program and open a terminal"
    )]
    UploadTerminal(UploadArgs),
    #[command(
        name = "lsusb",
        visible_aliases = ["ls-usb", "ls-devices", "lsdev", "list-usb", "list-devices"],
        about = "List connected VEX devices"
    )]
    Lsusb(LsusbArgs),
    #[command(about = "Open a terminal to a V5")]
    Terminal(TerminalArgs),
    #[command(subcommand, about = "Interact with a V5 brain")]
    V5(V5Command),
    #[command(subcommand, visible_aliases = ["cond", "c", "conduct"], about = "Manage projects and templates")]
    Conductor(Box<ConductorCommand>),
    #[command(subcommand, about = "Manage the pinned build toolchain")]
    Toolchain(ToolchainCommand),
    #[command(subcommand, about = "Manage the pros command that forwards to bromine")]
    Shim(ShimCommand),
    #[command(subcommand, about = "Read and edit autonomous routes")]
    Path(PathCommand),
    #[command(
        subcommand,
        about = "Read program output and telemetry for Bromine Scope"
    )]
    Scope(ScopeCommand),
    #[command(about = "Open Bromine Path or Scope in a browser")]
    Ui(UiArgs),
    #[command(about = "Check the toolchain, project, devices and depots")]
    Doctor(DoctorArgs),
}

#[derive(Debug, Subcommand)]
pub enum ShimCommand {
    #[command(about = "Place a pros executable that runs bromine")]
    Install(ShimArgs),
    #[command(about = "Remove the pros executable placed by shim install")]
    Uninstall(ShimArgs),
}

#[derive(Debug, Args)]
pub struct ShimArgs {
    #[arg(
        long,
        value_name = "DIRECTORY",
        help = "Directory for the shim (default: the directory of bromine)"
    )]
    pub dir: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum UiApp {
    Path,
    Scope,
}

#[derive(Debug, Args)]
pub struct UiArgs {
    #[arg(value_enum, default_value = "path", help = "Tool to open")]
    pub app: UiApp,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(
        long,
        value_name = "DIRECTORY",
        help = "Serve a local UI build instead of the downloaded one"
    )]
    pub ui_dir: Option<PathBuf>,
    #[arg(long, help = "Print the address without opening a browser")]
    pub no_open: bool,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    #[command(flatten)]
    pub project: ProjectArg,
}

#[derive(Debug, Args)]
pub struct MakeArgs {
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        help = "Targets and variables passed to make"
    )]
    pub build_args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct BuildCompileCommandsArgs {
    #[arg(
        long,
        overrides_with = "show_output",
        help = "Do not print the build output"
    )]
    pub suppress_output: bool,
    #[arg(long, help = "Print the build output (default)")]
    pub show_output: bool,
    #[arg(
        long,
        value_name = "FILE",
        help = "File to write instead of the project's compile_commands.json (- for stdout)"
    )]
    pub compile_commands: Option<PathBuf>,
    #[arg(long, help = "Build into a temporary directory instead of bin")]
    pub sandbox: bool,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        help = "Targets and variables passed to make"
    )]
    pub build_args: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum PathCommand {
    #[command(about = "List the routes in a project")]
    List(PathListArgs),
    #[command(about = "Print a route's segments and markers")]
    Show(PathShowArgs),
    #[command(about = "Answer route requests from a host, one JSON object per line")]
    Serve(PathServeArgs),
    #[command(about = "Print a route as code for another library or a route template")]
    Export(PathExportArgs),
    #[command(about = "Add the motions of a path.jerryio file to the end of a route")]
    Import(PathImportArgs),
}

#[derive(Debug, Args)]
pub struct PathImportArgs {
    #[arg(help = "path.jerryio file")]
    pub file: PathBuf,
    #[arg(long, value_name = "ROUTE", help = "Route function name")]
    pub into: String,
    #[arg(
        long,
        value_name = "NAME",
        help = "Import only the path with this name"
    )]
    pub path: Option<String>,
    #[command(flatten)]
    pub project: ProjectArg,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Args)]
pub struct PathExportArgs {
    #[arg(help = "Route function name")]
    pub route: String,
    #[arg(
        long,
        value_name = "LIBRARY|FILE",
        help = "bromine, lemlib, ez, or a .path-template.json file"
    )]
    pub to: String,
    #[command(flatten)]
    pub project: ProjectArg,
    #[command(flatten)]
    pub dialect: DialectArg,
}

fn dialect_names() -> PossibleValuesParser {
    PossibleValuesParser::new(DIALECTS.iter().map(|dialect| dialect.name))
}

#[derive(Debug, Args)]
pub struct DialectArg {
    #[arg(
        long,
        value_parser = dialect_names(),
        help = "Library whose motion calls routes use (default: from the project's templates)"
    )]
    pub dialect: Option<String>,
}

#[derive(Debug, Args)]
pub struct PathShowArgs {
    #[arg(help = "Route function name")]
    pub route: String,
    #[command(flatten)]
    pub project: ProjectArg,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Args)]
pub struct PathServeArgs {
    #[arg(long, help = "Read requests from stdin and write responses to stdout")]
    pub stdio: bool,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Subcommand)]
pub enum ScopeCommand {
    #[command(about = "Run a Scope session for a host, one JSON message per line")]
    Serve(ScopeServeArgs),
}

#[derive(Debug, Args)]
pub struct ScopeServeArgs {
    #[arg(long, help = "Read messages from stdin and write messages to stdout")]
    pub stdio: bool,
    #[arg(
        long,
        value_name = "PORT",
        conflicts_with = "exec",
        help = "Read the program's output from a brain: a serial port, v5, or default"
    )]
    pub port: Option<String>,
    #[arg(
        long,
        value_name = "PROGRAM",
        help = "Run a program, such as a simulator build, and read its output"
    )]
    pub exec: Option<PathBuf>,
    #[command(flatten)]
    pub project: ProjectArg,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Args)]
pub struct PathListArgs {
    #[command(flatten)]
    pub project: ProjectArg,
    #[command(flatten)]
    pub dialect: DialectArg,
}

#[derive(Debug, Subcommand)]
pub enum ToolchainCommand {
    #[command(about = "Download, verify and unpack the pinned toolchain")]
    Install(ToolchainInstallArgs),
    #[command(about = "Print the toolchain's executable directories")]
    Path,
    #[command(about = "List pinned and installed toolchain components")]
    List,
}

#[derive(Debug, Args)]
pub struct ToolchainInstallArgs {
    #[arg(long, help = "Reinstall components that are already installed")]
    pub force: bool,
    #[arg(long, help = "Remove installed components that are no longer pinned")]
    pub prune: bool,
}

#[derive(Debug, Subcommand)]
pub enum ConductorCommand {
    #[command(
        visible_alias = "download",
        about = "Download a template to the local cache"
    )]
    Fetch(FetchArgs),
    #[command(about = "Install or upgrade a template in a project")]
    Apply(ApplyArgs),
    #[command(visible_aliases = ["i", "in"], about = "Install a library into a project")]
    Install(InstallArgs),
    #[command(
        visible_alias = "u",
        about = "Upgrade a project or one of its libraries"
    )]
    Upgrade(UpgradeArgs),
    #[command(about = "Remove a template from a project")]
    Uninstall(UninstallArgs),
    #[command(visible_aliases = ["new", "create-project"], about = "Create a project")]
    NewProject(NewProjectArgs),
    #[command(
        visible_aliases = ["search-templates", "ls-templates", "lstemplates", "querytemplates", "searchtemplates", "q"],
        about = "List local and remote templates"
    )]
    QueryTemplates(QueryTemplatesArgs),
    #[command(about = "Show a project's templates")]
    InfoProject(InfoProjectArgs),
    #[command(about = "Add a depot")]
    AddDepot(AddDepotArgs),
    #[command(about = "Remove a depot")]
    RemoveDepot(RemoveDepotArgs),
    #[command(about = "List depots")]
    QueryDepots(QueryDepotsArgs),
    #[command(about = "Forget all depots and cached templates")]
    Reset(ResetArgs),
    #[command(about = "Package files as a template")]
    CreateTemplate(CreateTemplateArgs),
    #[command(about = "Remove templates from the local cache")]
    PurgeTemplate(PurgeTemplateArgs),
}

impl ConductorCommand {
    pub const ACCEPTS_TEMPLATE_OPTIONS: [&str; 7] = [
        "fetch",
        "apply",
        "install",
        "upgrade",
        "query-templates",
        "create-template",
        "purge-template",
    ];
}

#[derive(Debug, Args)]
pub struct ProjectArg {
    #[arg(long, default_value = PROJECT_DEFAULT, help = "Project directory or file")]
    pub project: PathBuf,
}

#[derive(Debug, Args)]
pub struct EarlyAccessArgs {
    #[arg(long, visible_aliases = ["early", "beta"], hide = true)]
    pub early_access: bool,
    #[arg(long, visible_aliases = ["no-early", "no-beta"], hide = true)]
    pub no_early_access: bool,
}

#[derive(Debug, Args)]
pub struct RemoveEmptyDirsArgs {
    #[arg(
        long,
        overrides_with = "no_remove_empty_dirs",
        help = "Remove directories left empty (default)"
    )]
    pub remove_empty_dirs: bool,
    #[arg(long)]
    pub no_remove_empty_dirs: bool,
}

impl RemoveEmptyDirsArgs {
    pub fn value(&self) -> bool {
        !self.no_remove_empty_dirs
    }
}

#[derive(Debug, Args)]
pub struct FetchArgs {
    #[arg(help = "Template spec (name@version) or a path to a template")]
    pub query: String,
}

#[derive(Debug, Args)]
pub struct ApplyArgs {
    #[arg(long, overrides_with = "no_upgrade", help = "Allow upgrades (default)")]
    pub upgrade: bool,
    #[arg(long)]
    pub no_upgrade: bool,
    #[arg(long, overrides_with = "no_install", help = "Allow installs (default)")]
    pub install: bool,
    #[arg(long)]
    pub no_install: bool,
    #[arg(
        long,
        overrides_with = "no_download",
        help = "Allow downloads (default)"
    )]
    pub download: bool,
    #[arg(long)]
    pub no_download: bool,
    #[arg(
        long,
        overrides_with = "no_upgrade_user_files",
        help = "Replace all user files"
    )]
    pub upgrade_user_files: bool,
    #[arg(long)]
    pub no_upgrade_user_files: bool,
    #[arg(long, help = "Overwrite existing files the template needs")]
    pub force: bool,
    #[arg(long, help = "Apply even if already installed")]
    pub force_apply: bool,
    #[command(flatten)]
    pub remove_empty_dirs: RemoveEmptyDirsArgs,
    #[command(flatten)]
    pub early_access: EarlyAccessArgs,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(help = "Template spec (name@version)")]
    pub query: String,
}

#[derive(Debug, Args)]
pub struct InstallArgs {
    #[arg(long, overrides_with = "no_upgrade", help = "Allow upgrades")]
    pub upgrade: bool,
    #[arg(long)]
    pub no_upgrade: bool,
    #[arg(
        long,
        overrides_with = "no_download",
        help = "Allow downloads (default)"
    )]
    pub download: bool,
    #[arg(long)]
    pub no_download: bool,
    #[command(flatten)]
    pub force: ForceArgs,
    #[command(flatten)]
    pub remove_empty_dirs: RemoveEmptyDirsArgs,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(help = "Template spec (name@version)")]
    pub query: String,
}

#[derive(Debug, Args)]
pub struct UpgradeArgs {
    #[arg(long, overrides_with = "no_install", help = "Allow installs")]
    pub install: bool,
    #[arg(long)]
    pub no_install: bool,
    #[arg(
        long,
        overrides_with = "no_download",
        help = "Allow downloads (default)"
    )]
    pub download: bool,
    #[arg(long)]
    pub no_download: bool,
    #[command(flatten)]
    pub force: ForceArgs,
    #[command(flatten)]
    pub remove_empty_dirs: RemoveEmptyDirsArgs,
    #[command(flatten)]
    pub early_access: EarlyAccessArgs,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(help = "Template spec (name@version); every template when omitted")]
    pub query: Option<String>,
}

#[derive(Debug, Args)]
pub struct ForceArgs {
    #[arg(long, help = "Replace all user files")]
    pub force_user: bool,
    #[arg(
        short = 'f',
        long,
        help = "Overwrite existing files the template needs"
    )]
    pub force_system: bool,
    #[arg(long, help = "Apply even if already installed")]
    pub force_apply: bool,
}

#[derive(Debug, Args)]
pub struct UninstallArgs {
    #[arg(long, help = "Also remove user files")]
    pub remove_user: bool,
    #[command(flatten)]
    pub remove_empty_dirs: RemoveEmptyDirsArgs,
    #[arg(long, help = "Do not run `make clean` afterwards")]
    pub no_make_clean: bool,
    #[command(flatten)]
    pub project: ProjectArg,
    #[arg(help = "Template spec (name@version)")]
    pub query: Option<String>,
}

#[derive(Debug, Args)]
pub struct NewProjectArgs {
    #[arg(help = "Directory to create the project in")]
    pub path: PathBuf,
    #[arg(default_value = "v5", value_parser = ["v5", "cortex"], help = "Target platform")]
    pub target: String,
    #[arg(default_value = "latest", help = "Kernel version")]
    pub version: String,
    #[arg(long, help = "Replace all user files")]
    pub force_user: bool,
    #[arg(
        short = 'f',
        long,
        help = "Overwrite existing files and allow an existing project"
    )]
    pub force_system: bool,
    #[arg(long, help = "Update depots now instead of using recent copies")]
    pub force_refresh: bool,
    #[arg(long, help = "Do not install the default libraries")]
    pub no_default_libs: bool,
    #[arg(
        long,
        overrides_with = "no_compile_after",
        help = "Build the project afterwards (default)"
    )]
    pub compile_after: bool,
    #[arg(long)]
    pub no_compile_after: bool,
    #[arg(
        long,
        help = "Build the project and write compile_commands.json afterwards"
    )]
    pub build_cache: bool,
    #[command(flatten)]
    pub early_access: EarlyAccessArgs,
}

#[derive(Debug, Args)]
pub struct QueryTemplatesArgs {
    #[arg(
        long,
        overrides_with = "no_offline",
        help = "Include cached templates (default)"
    )]
    pub allow_offline: bool,
    #[arg(long)]
    pub no_offline: bool,
    #[arg(
        long,
        overrides_with = "no_online",
        help = "Include depot templates (default)"
    )]
    pub allow_online: bool,
    #[arg(long)]
    pub no_online: bool,
    #[arg(long, help = "Update depots now instead of using recent copies")]
    pub force_refresh: bool,
    #[arg(long, default_value_t = DEFAULT_TEMPLATE_LIMIT as i64, allow_negative_numbers = true, help = "Most versions to list per template")]
    pub limit: i64,
    #[command(flatten)]
    pub early_access: EarlyAccessArgs,
    #[arg(long, help = "Project directory or file")]
    pub project: Option<PathBuf>,
    #[arg(help = "Template spec (name@version)")]
    pub query: Option<String>,
}

#[derive(Debug, Args)]
pub struct InfoProjectArgs {
    #[arg(
        long,
        overrides_with = "no_ls_upgrades",
        help = "List available upgrades"
    )]
    pub ls_upgrades: bool,
    #[arg(long)]
    pub no_ls_upgrades: bool,
    #[command(flatten)]
    pub project: ProjectArg,
}

#[derive(Debug, Args)]
pub struct AddDepotArgs {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Args)]
pub struct RemoveDepotArgs {
    pub name: String,
}

#[derive(Debug, Args)]
pub struct QueryDepotsArgs {
    #[arg(long, help = "Show depot URLs")]
    pub url: bool,
}

#[derive(Debug, Args)]
pub struct ResetArgs {
    #[arg(long, help = "Do not ask for confirmation")]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct CreateTemplateArgs {
    #[arg(help = "Directory holding the template's files")]
    pub path: PathBuf,
    pub name: String,
    pub version: String,
    #[arg(
        long = "system",
        value_name = "PATTERN",
        help = "Files the template owns (repeatable, globs allowed)"
    )]
    pub system_files: Vec<String>,
    #[arg(
        long = "user",
        value_name = "PATTERN",
        help = "Files users edit (repeatable, globs allowed)"
    )]
    pub user_files: Vec<String>,
    #[arg(long = "kernels", help = "Supported kernel versions")]
    pub supported_kernels: Option<String>,
    #[arg(long, value_parser = ["v5", "cortex"], help = "Target platform")]
    pub target: Option<String>,
    #[arg(long, help = "Zip file or directory to write to")]
    pub destination: Option<PathBuf>,
    #[arg(
        long = "zip",
        overrides_with = "no_zip",
        help = "Write a zip file (default)"
    )]
    pub zip: bool,
    #[arg(long)]
    pub no_zip: bool,
}

#[derive(Debug, Args)]
pub struct PurgeTemplateArgs {
    #[arg(
        short = 'f',
        long,
        help = "Do not ask before removing several templates"
    )]
    pub force: bool,
    #[arg(help = "Template spec (name@version); every cached template when omitted")]
    pub query: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum After {
    Run,
    Screen,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Target {
    V5,
    Cortex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Icon {
    #[value(name = "pros")]
    Pros,
    #[value(name = "pizza")]
    Pizza,
    #[value(name = "planet")]
    Planet,
    #[value(name = "alien")]
    Alien,
    #[value(name = "ufo")]
    Ufo,
    #[value(name = "robot")]
    Robot,
    #[value(name = "clawbot")]
    Clawbot,
    #[value(name = "question")]
    Question,
    #[value(name = "X")]
    X,
    #[value(name = "power")]
    Power,
}

#[derive(Debug, Args)]
pub struct UploadArgs {
    #[arg(
        long,
        value_enum,
        help = "Target microcontroller (taken from the project when there is one)"
    )]
    pub target: Option<Target>,
    #[arg(help = "Project directory or program file to upload")]
    pub path: Option<PathBuf>,
    #[arg(help = "Serial port (detected when omitted)")]
    pub port: Option<String>,
    #[arg(long, help = "Project directory or file")]
    pub project: Option<PathBuf>,
    #[arg(long, overrides_with = "no_run_after", hide = true)]
    pub run_after: bool,
    #[arg(long, hide = true)]
    pub no_run_after: bool,
    #[arg(long, overrides_with = "execute", hide = true)]
    pub run_screen: bool,
    #[arg(long, hide = true)]
    pub execute: bool,
    #[arg(
        long,
        value_enum,
        help = "Action on the brain after the upload [default: screen]"
    )]
    pub after: Option<After>,
    #[arg(long, default_value_t = 0, hide = true)]
    pub quirk: i64,
    #[arg(
        long,
        value_parser = clap::value_parser!(u8).range(1..=8),
        help = "Program slot [default: 1]"
    )]
    pub slot: Option<u8>,
    #[arg(long, value_enum, help = "Program icon on the brain [default: pros]")]
    pub icon: Option<Icon>,
    #[arg(long, hide = true)]
    pub program_version: Option<String>,
    #[arg(long, hide = true)]
    pub ini_config: Option<PathBuf>,
    #[arg(
        long,
        overrides_with = "no_compress_bin",
        help = "Compress the program before uploading (default)"
    )]
    pub compress_bin: bool,
    #[arg(long)]
    pub no_compress_bin: bool,
    #[arg(
        long,
        help = "Program description on the brain [default: Made with PROS]"
    )]
    pub description: Option<String>,
    #[arg(
        long = "name",
        help = "Program name on the brain [default: project name]"
    )]
    pub name: Option<String>,
}

#[derive(Debug, Args)]
pub struct MakeUploadArgs {
    #[arg(
        short = 'm',
        long = "make",
        help = "Argument passed to make (repeatable)"
    )]
    pub build_args: Vec<String>,
    #[command(flatten)]
    pub upload: UploadArgs,
}

#[derive(Debug, Args)]
pub struct LsusbArgs {
    #[arg(long, value_enum)]
    pub target: Option<Target>,
}

#[derive(Debug, Args)]
pub struct TerminalArgs {
    #[arg(default_value = "default", help = "Serial port, v5, or default")]
    pub port: String,
    #[arg(long, default_value = "solo", value_parser = ["share", "solo"], help = "Terminal backend")]
    pub backend: String,
    #[arg(long, help = "Print the data without decoding it")]
    pub raw: bool,
    #[arg(long, help = "Print the data as hexadecimal values")]
    pub hex: bool,
    #[arg(long, num_args = 2, value_names = ["PORT", "PORT"], hide = true)]
    pub ports: Option<Vec<u16>>,
    #[arg(
        long,
        overrides_with = "no_banner",
        help = "Ask the program for its banner (default)"
    )]
    pub banner: bool,
    #[arg(long)]
    pub no_banner: bool,
    #[arg(long, value_name = "FILE", help = "Also append the output to a file")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum V5Command {
    #[command(about = "Print system information for the V5")]
    Status(PortArg),
    #[command(about = "List files on the flash filesystem")]
    LsFiles(VendorPortArgs),
    #[command(hide = true, about = "Write a file on the flash filesystem to stdout")]
    ReadFile(ReadFileArgs),
    #[command(hide = true, about = "Write a file to the V5")]
    WriteFile(WriteFileArgs),
    #[command(about = "List the programs in each slot")]
    LsPrograms(PortArg),
    #[command(about = "Remove a file from the flash filesystem")]
    RmFile(RmFileArgs),
    #[command(about = "Print metadata for a file")]
    CatMetadata(FileArgs),
    #[command(about = "Remove a program from the flash filesystem")]
    RmProgram(RmProgramArgs),
    #[command(about = "Remove all user programs from the V5")]
    RmAll(VendorPortArgs),
    #[command(about = "Run a V5 program")]
    Run(RunArgs),
    #[command(about = "Stop a V5 program")]
    Stop(PortArg),
    #[command(about = "Take a screen capture of the display")]
    Capture(CaptureArgs),
    #[command(
        visible_aliases = ["sv", "set", "set_variable"],
        about = "Set a kernel variable on a connected V5"
    )]
    SetVariable(SetVariableArgs),
    #[command(
        visible_aliases = ["rv", "get", "read_variable"],
        about = "Read a kernel variable from a connected V5"
    )]
    ReadVariable(ReadVariableArgs),
}

#[derive(Debug, Args)]
pub struct PortArg {
    pub port: Option<String>,
}

#[derive(Debug, Args)]
pub struct VendorPortArgs {
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
    #[arg(long, default_value_t = 0, hide = true)]
    pub options: u8,
    pub port: Option<String>,
}

#[derive(Debug, Args)]
pub struct ReadFileArgs {
    pub file_name: String,
    pub port: Option<String>,
    #[arg(help = "File to write instead of stdout")]
    pub outfile: Option<PathBuf>,
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
    #[arg(long, default_value = "flash", value_parser = ["ddr", "flash"], hide = true)]
    pub source: String,
}

#[derive(Debug, Args)]
pub struct WriteFileArgs {
    pub file: PathBuf,
    pub port: Option<String>,
    #[arg(long, default_value_t = 0x0380_0000)]
    pub addr: u32,
    #[arg(long)]
    pub remote_file: Option<String>,
    #[arg(long, overrides_with = "no_run_after")]
    pub run_after: bool,
    #[arg(long)]
    pub no_run_after: bool,
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
    #[arg(long, default_value = "flash", value_parser = ["ddr", "flash"])]
    pub target: String,
}

#[derive(Debug, Args)]
pub struct RmFileArgs {
    pub file_name: String,
    pub port: Option<String>,
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
    #[arg(
        long,
        overrides_with = "erase_only",
        help = "Erase all files matching the base name"
    )]
    pub erase_all: bool,
    #[arg(long, help = "Erase only the named file (default)")]
    pub erase_only: bool,
}

#[derive(Debug, Args)]
pub struct FileArgs {
    pub file_name: String,
    pub port: Option<String>,
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
}

#[derive(Debug, Args)]
pub struct RmProgramArgs {
    pub slot: u8,
    pub port: Option<String>,
    #[arg(long, default_value_t = 1, hide = true)]
    pub vid: u8,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=8))]
    pub slot: u8,
    pub port: Option<String>,
}

#[derive(Debug, Args)]
pub struct CaptureArgs {
    #[arg(help = "PNG file to write (- for stdout)")]
    pub file_name: Option<String>,
    pub port: Option<String>,
    #[arg(long, help = "Overwrite an existing file")]
    pub force: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Variable {
    #[value(name = "teamnumber")]
    TeamNumber,
    #[value(name = "robotname")]
    RobotName,
}

#[derive(Debug, Args)]
pub struct SetVariableArgs {
    #[arg(value_enum)]
    pub variable: Variable,
    pub value: String,
    pub port: Option<String>,
}

#[derive(Debug, Args)]
pub struct ReadVariableArgs {
    #[arg(value_enum)]
    pub variable: Variable,
    pub port: Option<String>,
}
