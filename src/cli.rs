use std::path::PathBuf;

use clap::builder::Styles;
use clap::builder::styling::{Ansi256Color, AnsiColor, Color, Style};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use serialport::{DataBits, FlowControl, Parity, StopBits};

use crate::replay::parse_replay_speed;

const HEADER_COLOR: Color = Color::Ansi256(Ansi256Color(230));
const LITERAL_COLOR: Color = Color::Ansi256(Ansi256Color(159));
const PLACEHOLDER_COLOR: Color = Color::Ansi256(Ansi256Color(25));
const CONTEXT_COLOR: Color = Color::Ansi256(Ansi256Color(242));
const CONTEXT_VALUE_COLOR: Color = Color::Ansi256(Ansi256Color(24));
const ERROR_COLOR: Color = Color::Ansi(AnsiColor::Red);
const VALID_COLOR: Color = Color::Ansi(AnsiColor::Green);
const INVALID_COLOR: Color = Color::Ansi(AnsiColor::Yellow);

const HELP_STYLE: Styles = Styles::styled()
    .header(Style::new().fg_color(Some(HEADER_COLOR)).bold().underline())
    .usage(Style::new().fg_color(Some(HEADER_COLOR)).bold())
    .literal(Style::new().fg_color(Some(LITERAL_COLOR)))
    .placeholder(Style::new().fg_color(Some(PLACEHOLDER_COLOR)))
    .error(Style::new().fg_color(Some(ERROR_COLOR)).bold())
    .valid(Style::new().fg_color(Some(VALID_COLOR)).bold())
    .invalid(Style::new().fg_color(Some(INVALID_COLOR)).bold())
    .context(Style::new().fg_color(Some(CONTEXT_COLOR)))
    .context_value(Style::new().fg_color(Some(CONTEXT_VALUE_COLOR)));

#[derive(Parser, Debug)]
#[command(version, about, long_about = None, disable_help_flag = true, flatten_help = false, arg_required_else_help = true, styles = HELP_STYLE)]
pub struct Cli {
    /// Execute the client in interactive setup mode
    ///
    /// Interactive mode allows configuring the source of the NMEA data to setup a reader directly
    /// from the TUI.
    #[arg(short, long)]
    pub interactive: bool,

    /// Specify an output file to which the received NMEA data will be written.
    #[arg(short, long, global = true, display_order = 10)]
    pub output: Option<PathBuf>,

    /// Select the source and configuration of the NMEA data.
    #[command(subcommand)]
    pub source: Option<DataSource>,

    /// Show this help message
    #[arg(short = 'H', long, action = ArgAction::Help, display_order = 20)]
    help: Option<bool>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum DataSource {
    /// Establish a TCP connection to a host to use it as NMEA data source.
    #[command(short_flag = 't')]
    Tcp(TcpConfig),
    /// Open a serial port to read NMEA data from it.
    #[command(short_flag = 's')]
    Serial(SerialConfig),
    /// Open a file to read NMEA data from it.
    #[command(short_flag = 'f')]
    File(FileConfig),
}

impl Default for DataSource {
    fn default() -> Self {
        Self::Tcp(TcpConfig {
            host: "127.0.0.1".to_string(),
            port: 23000,
            timeout: None,
        })
    }
}

#[derive(Args, Debug, Clone, Default)]
pub struct TcpConfig {
    /// Host name for the TCP data source
    #[arg(short, long, default_value_t = "127.0.0.1".to_string(), value_name = "HOST")]
    pub host: String,
    /// Port number for the TCP data source
    #[arg(short, long, default_value_t = 23000)]
    pub port: u16,
    /// Read timeout in milliseconds
    #[arg(long)]
    pub timeout: Option<u64>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct SerialConfig {
    /// Serial port path
    #[arg(display_order = 0, value_name = "PATH")]
    pub serial_path: String,
    /// Baudrate of the serial data stream
    #[arg(short, long, default_value_t = 9600, display_order = 1)]
    pub baudrate: u32,
    /// Number of data bits
    #[arg(long, value_enum, default_value_t = CliDataBits::Eight, display_order = 2)]
    pub data_bits: CliDataBits,
    /// Parity mode
    #[arg(long, value_enum, default_value_t = CliParity::None, display_order = 2)]
    pub parity: CliParity,
    /// Number of stop bits
    #[arg(long, value_enum, default_value_t = CliStopBits::One, display_order = 2)]
    pub stop_bits: CliStopBits,
    /// Flow control setting
    #[arg(long, value_enum, default_value_t = CliFlowControl::None, display_order = 2)]
    pub flow_control: CliFlowControl,
    /// Read timeout in milliseconds
    #[arg(long)]
    pub timeout: Option<u64>,
    /// Flag to indicate exclusive access to the port
    #[arg(short = 'x')]
    pub exclusive: Option<bool>,
}

#[derive(Args, Debug, Clone)]
pub struct FileConfig {
    /// File path
    #[arg(display_order = 0)]
    pub path: PathBuf,

    /// Replay the file at the rate of its NMEA timestamps
    #[arg(long, display_order = 1)]
    pub replay: bool,

    /// Playback speed multiplier (minimum 0.01)
    #[arg(long, default_value_t = 1.0, requires = "replay", value_parser = parse_replay_speed, value_name = "SPEED", display_order = 2)]
    pub replay_speed: f64,
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            replay: false,
            replay_speed: 1.0,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum CliDataBits {
    Five,
    Six,
    Seven,
    #[default]
    Eight,
}

impl From<u32> for CliDataBits {
    fn from(bits: u32) -> Self {
        match bits {
            5 => CliDataBits::Five,
            6 => CliDataBits::Six,
            7 => CliDataBits::Seven,
            8 => CliDataBits::Eight,
            _ => CliDataBits::Eight,
        }
    }
}

impl From<CliDataBits> for DataBits {
    fn from(bits: CliDataBits) -> Self {
        match bits {
            CliDataBits::Five => DataBits::Five,
            CliDataBits::Six => DataBits::Six,
            CliDataBits::Seven => DataBits::Seven,
            CliDataBits::Eight => DataBits::Eight,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum CliParity {
    None,
    Odd,
    #[default]
    Even,
}

impl From<&str> for CliParity {
    fn from(p: &str) -> Self {
        match p {
            "None" => CliParity::None,
            "Odd" => CliParity::Odd,
            "Even" => CliParity::Even,
            _ => CliParity::Even,
        }
    }
}

impl From<CliParity> for Parity {
    fn from(p: CliParity) -> Self {
        match p {
            CliParity::None => Parity::None,
            CliParity::Odd => Parity::Odd,
            CliParity::Even => Parity::Even,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum CliStopBits {
    #[default]
    One,
    Two,
}

impl From<u32> for CliStopBits {
    fn from(s: u32) -> Self {
        match s {
            1 => CliStopBits::One,
            2 => CliStopBits::Two,
            _ => CliStopBits::One,
        }
    }
}

impl From<CliStopBits> for StopBits {
    fn from(s: CliStopBits) -> Self {
        match s {
            CliStopBits::One => StopBits::One,
            CliStopBits::Two => StopBits::Two,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, Default)]
pub enum CliFlowControl {
    #[default]
    None,
    Software,
    Hardware,
}

impl From<&str> for CliFlowControl {
    fn from(f: &str) -> Self {
        match f {
            "None" => CliFlowControl::None,
            "SW" => CliFlowControl::Software,
            "HW" => CliFlowControl::Hardware,
            _ => CliFlowControl::None,
        }
    }
}

impl From<CliFlowControl> for FlowControl {
    fn from(f: CliFlowControl) -> Self {
        match f {
            CliFlowControl::None => FlowControl::None,
            CliFlowControl::Software => FlowControl::Software,
            CliFlowControl::Hardware => FlowControl::Hardware,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use clap::Parser;

    use super::*;
    use crate::replay::MIN_REPLAY_SPEED;

    #[test]
    fn help_is_printed_without_arguments() {
        let result = Cli::try_parse_from(["nmeagc"]);

        assert!(result.is_err());
        let error = result.unwrap_err();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        assert!(error.to_string().contains("Usage:"));
    }

    #[test]
    fn parse_serial_source_with_defaults() {
        let source = Cli::try_parse_from(["nmeagc", "-s", "/dev/ttyUSB0"])
            .unwrap()
            .source;

        assert!(matches!(
            source,
            Some(DataSource::Serial(SerialConfig {
                serial_path: path,
                baudrate: 9600,
                data_bits: CliDataBits::Eight,
                parity: CliParity::None,
                stop_bits: CliStopBits::One,
                flow_control: CliFlowControl::None,
                timeout: None,
                exclusive: None,
            })) if path == "/dev/ttyUSB0"
        ));
    }

    #[test]
    fn parse_tcp_source_with_defaults() {
        let source = Cli::try_parse_from(["nmeagc", "-t"]).unwrap().source;

        assert!(matches!(
            source,
            Some(DataSource::Tcp(TcpConfig {
                host,
                port: 23000,
                timeout: None,
            })) if host == "127.0.0.1"
        ));
    }

    #[test]
    fn parse_tcp_source_with_timeout() {
        let source = Cli::try_parse_from(["nmeagc", "-t", "--timeout", "500"])
            .unwrap()
            .source;

        assert!(matches!(
            source,
            Some(DataSource::Tcp(TcpConfig {
                timeout: Some(500),
                ..
            }))
        ));
    }

    #[test]
    fn parse_file_source() {
        let source = Cli::try_parse_from(["nmeagc", "-f", "track.nmea"])
            .unwrap()
            .source;

        assert!(matches!(
            source,
            Some(DataSource::File(FileConfig {
                path,
                replay: false,
                replay_speed,
                ..
            })) if path == Path::new("track.nmea") && replay_speed == 1.0
        ));
    }

    #[test]
    fn parse_file_source_with_replay() {
        let source = Cli::try_parse_from([
            "nmeagc",
            "file",
            "track.nmea",
            "--replay",
            "--replay-speed",
            "2.5",
        ])
        .unwrap()
        .source;

        assert!(matches!(
            source,
            Some(DataSource::File(FileConfig {
                path,
                replay: true,
                replay_speed,
                ..
            })) if path == Path::new("track.nmea") && replay_speed == 2.5
        ));
    }

    #[test]
    fn replay_speed_requires_replay() {
        let result = Cli::try_parse_from(["nmeagc", "file", "track.nmea", "--replay-speed", "2.0"]);

        assert!(result.is_err());
    }

    #[test]
    fn replay_speed_must_be_positive_and_finite() {
        for speed in ["0", "-1", "inf", "NaN"] {
            let speed = format!("--replay-speed={speed}");
            let result =
                Cli::try_parse_from(["nmeagc", "file", "track.nmea", "--replay", speed.as_str()]);

            assert!(result.is_err(), "accepted invalid replay speed {speed}");
        }
    }

    #[test]
    fn replay_speed_must_be_at_least_the_minimum() {
        let below = (MIN_REPLAY_SPEED / 2.0).to_string();
        let result = Cli::try_parse_from([
            "nmeagc",
            "file",
            "track.nmea",
            "--replay",
            "--replay-speed",
            below.as_str(),
        ]);

        assert!(result.is_err(), "accepted replay speed below the minimum");

        let minimum = MIN_REPLAY_SPEED.to_string();
        let result = Cli::try_parse_from([
            "nmeagc",
            "file",
            "track.nmea",
            "--replay",
            "--replay-speed",
            minimum.as_str(),
        ]);

        assert!(result.is_ok(), "rejected the minimum replay speed");
    }

    #[test]
    fn error_sources_are_mutually_exclusive() {
        assert!(Cli::try_parse_from(["nmeagc", "-h", "localhost", "-f", "track.nmea"]).is_err());
        assert!(Cli::try_parse_from(["nmeagc", "-s", "/dev/ttyUSB0", "-f", "track.nmea"]).is_err());
        assert!(Cli::try_parse_from(["nmeagc", "-h", "localhost", "-s", "/dev/ttyUSB0"]).is_err());
    }
}
