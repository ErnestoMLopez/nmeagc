//! Runs the TUI against the bundled multi-GNSS demo data.
//!
//! Usage:
//!
//! ```sh
//! cargo run --example demo
//! cargo run --example demo -- path/to/other.nmea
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

    let path = std::env::args_os()
        .nth(1)
        .map_or_else(default_data_file, PathBuf::from);

    let args = Cli::parse_from([
        OsString::from("nmeagc-demo"),
        OsString::from("file"),
        path.into_os_string(),
    ]);

    let terminal = terminal::init();
    let result = App::new(args).run(terminal);
    terminal::restore();
    result
}

fn default_data_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/demo.nmea")
}
