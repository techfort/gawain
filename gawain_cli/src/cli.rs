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

        /// Include a GUI scaffold (adds a gui block / gui.gawain and wires up gawain_gui)
        #[arg(long)]
        gui: bool,
    },

    /// Compile a plugin project into a native cdylib
    Bundle {
        /// Rust target triple (e.g. x86_64-unknown-linux-gnu, wasm32-unknown-unknown)
        #[arg(long)]
        target: Option<String>,
    },

    /// Run the plugin GUI in dev mode — streams audio to a browser in real time
    Dev {
        /// Input WAV to loop (default: dry.wav)
        #[arg(long, short)]
        input: Option<String>,

        /// Port for the HTTP dev UI (default: 7373)
        #[arg(long, default_value = "7373")]
        http_port: u16,

        /// Port for the WebSocket audio/param bridge (default: 7374)
        #[arg(long, default_value = "7374")]
        ws_port: u16,
    },

    /// Run the plugin in the current directory without bundling
    Run {
        /// Input WAV file
        #[arg(long, short)]
        input: Option<String>,

        /// Output WAV file (default: out.wav)
        #[arg(long, short)]
        output: Option<String>,

        /// Override a parameter value, e.g. --param delay_time=400 (repeatable)
        #[arg(long, short, value_name = "name=value")]
        param: Vec<String>,

        /// List plugin parameters and exit
        #[arg(long)]
        list_params: bool,

        /// Show plugin metadata and exit
        #[arg(long)]
        info: bool,
    },
}
