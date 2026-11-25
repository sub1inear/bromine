/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

pub const PROJECT_DEFAULT: &str = ".";
pub const DEFAULT_TEMPLATE_LIMIT: usize = 15;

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
    #[command(subcommand, visible_aliases = ["cond", "c", "conduct"], about = "Manage projects and templates")]
    Conductor(Box<ConductorCommand>),
    #[command(subcommand, about = "Manage the pinned build toolchain")]
    Toolchain(ToolchainCommand),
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
