use clap::Parser;
use nmeagc::app::App;
use nmeagc::cli::Cli;
use nmeagc::{logging, terminal};

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    logging::init()?;
    let args = Cli::parse();
    let terminal = terminal::init();
    let result = App::new(args).run(terminal);
    terminal::restore();
    result
}
