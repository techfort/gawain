mod cli;
mod cmd_bundle;
mod cmd_init;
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
        Command::Install               => sdk::install(),
        Command::Init { name, rust }  => cmd_init::run(&name, rust),
        Command::Bundle { target }    => cmd_bundle::run(target.as_deref()),
    }
}
