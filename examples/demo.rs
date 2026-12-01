//! Runs the TUI against the bundled multi-GNSS demo data.
//!
//! Usage:
//!
//! ```sh
//! cargo run --example demo
//! cargo run --example demo -- path/to/other.nmea
//! cargo run --example demo -- --replay
//! cargo run --example demo -- --replay --replay-speed 2.0
//! ```

use std::ffi::OsString;
use std::path::PathBuf;

use clap::Parser;
use nmeagc::app::App;
use nmeagc::cli::Cli;
use nmeagc::{logging, terminal};

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    logging::init()?;

    let mut user_args = std::env::args_os().skip(1).peekable();
    let path = user_args
        .next_if(|arg| !arg.to_string_lossy().starts_with('-'))
        .unwrap_or_else(|| default_data_file().into_os_string());

    let args = Cli::parse_from(
        [OsString::from("nmeagc-demo"), OsString::from("file"), path]
            .into_iter()
            .chain(user_args),
    );

    let terminal = terminal::init();
    let result = App::new(args).run(terminal);
    terminal::restore();
    result
}

fn default_data_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/demo.nmea")
}
