use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "gawain", about = "Gawain plugin development CLI", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Install the Gawain SDK to ~/.gawain/sdk/
    Install,

    /// Scaffold a new plugin project
    Init {
        /// Project name (also used as the plugin name)
        name: String,

        /// Scaffold a native Rust plugin instead of a GawainScript plugin
        #[arg(long)]
        rust: bool,
    },

    /// Compile a plugin project into a native cdylib
    Bundle {
        /// Rust target triple (e.g. x86_64-unknown-linux-gnu, wasm32-unknown-unknown)
        #[arg(long)]
        target: Option<String>,
    },
}
