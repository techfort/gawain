mod cli;
mod cmd_bundle;
mod cmd_dev;
mod cmd_init;
mod cmd_run;
mod error;
mod manifest;
mod sdk;

use clap::Parser;
use cli::{Cli, Command};
use error::CliError;

fn main() {
    if let Err(e) = run() {
        eprintln!("gawain: error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), CliError> {
    let cli = Cli::parse();
    match cli.command {
        Command::Install                    => sdk::install(),
        Command::Init { name, rust, gui }   => cmd_init::run(&name, rust, gui),
        Command::Bundle { target }          => cmd_bundle::run(target.as_deref()),
        Command::Run { input, output, param, list_params, info } =>
            cmd_run::run(input.as_deref(), output.as_deref(), &param, list_params, info),
        Command::Dev { input, http_port, ws_port } =>
            cmd_dev::run(input.as_deref(), http_port, ws_port),
    }
}
