use std::path::{Path, PathBuf};
use std::time::Duration;

use color_eyre::eyre::Error;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::cli::{
    CliDataBits, CliFlowControl, CliParity, CliStopBits, DataSource, FileConfig, SerialConfig,
    TcpConfig,
};
use crate::replay::parse_replay_speed;
use crate::theme::THEME;
use crate::widgets::form::field::{CheckboxInput, ChoiceInput, FieldValue, TextInput, Validator};
use crate::widgets::form::{Form, FormResults, FormState};

/// Fallback read timeout for streamed sources when no custom timeout is configured
const DEFAULT_STREAM_READ_TIMEOUT: Duration = Duration::from_millis(1000);

pub struct AppSetup {
    pub step: SetupStep,
    pub config_io: Form,
    pub config_tcp: Form,
    pub config_serial: Form,
    pub config_file: Form,
    pub output_file: Option<PathBuf>,
}

impl Default for AppSetup {
    fn default() -> Self {
        Self::new()
    }
}

impl AppSetup {
    const BAUD_RATES: [u32; 10] = [
        1200, 2400, 9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600,
    ];

    /// Creates a new [`AppSetup`] instance to implement the client interactive setup
    pub fn new() -> Self {
        Self {
            step: SetupStep::IoConfig,
            config_io: Self::create_config_io_form(),
            config_tcp: Self::create_config_tcp_form(),
            config_serial: Self::create_config_serial_form(),
            config_file: Self::create_config_file_form(),
            output_file: None,
        }
    }

    pub fn handle_key_event(&mut self, key_event: KeyEvent) -> Result<SetupAction, Error> {
        if key_event.kind != KeyEventKind::Press {
            return Ok(SetupAction::Continue);
        }

        if matches!(key_event.code, KeyCode::Char('c' | 'C') if key_event.modifiers == KeyModifiers::CONTROL)
            || matches!(key_event.code, KeyCode::Esc)
        {
            return Ok(SetupAction::Cancel);
        }

        match self.step {
            SetupStep::IoConfig => {
                self.config_io.handle_key_event(key_event);
                match self.config_io.state() {
                    FormState::Cancelled => Ok(SetupAction::Cancel),
                    FormState::Active => Ok(SetupAction::Continue),
                    FormState::Submitted(results) => {
                        let source_kind = SourceKind::from(results);
                        self.output_file = PathBuf::try_from(results).ok();
                        self.step = SetupStep::SourceConfig(source_kind);
                        Ok(SetupAction::Continue)
                    }
                }
            }
            SetupStep::SourceConfig(SourceKind::Tcp) => {
                self.config_tcp.handle_key_event(key_event);
                match self.config_tcp.state() {
                    FormState::Cancelled => {
                        self.step = SetupStep::IoConfig;
                        Ok(SetupAction::Continue)
                    }
                    FormState::Active => Ok(SetupAction::Continue),
                    FormState::Submitted(results) => {
                        let input = DataSource::Tcp(TcpConfig::from(results));
                        let output = self.output_file.clone();
                        Ok(SetupAction::Complete(input, output))
                    }
                }
            }
            SetupStep::SourceConfig(SourceKind::Serial) => {
                self.config_serial.handle_key_event(key_event);
                match self.config_serial.state() {
                    FormState::Cancelled => {
                        self.step = SetupStep::IoConfig;
                        Ok(SetupAction::Continue)
                    }
                    FormState::Active => Ok(SetupAction::Continue),
                    FormState::Submitted(results) => {
                        let input = DataSource::Serial(SerialConfig::from(results));
                        let output = self.output_file.clone();
                        Ok(SetupAction::Complete(input, output))
                    }
                }
            }
            SetupStep::SourceConfig(SourceKind::File) => {
                self.config_file.handle_key_event(key_event);
                match self.config_file.state() {
                    FormState::Cancelled => {
                        self.step = SetupStep::IoConfig;
                        Ok(SetupAction::Continue)
                    }
                    FormState::Active => Ok(SetupAction::Continue),
                    FormState::Submitted(results) => {
                        let input = DataSource::File(FileConfig::from(results));
                        let output = self.output_file.clone();
                        Ok(SetupAction::Complete(input, output))
                    }
                }
            }
            _ => Ok(SetupAction::Continue),
        }
    }

    pub fn get_key_bindings(&self) -> Vec<(&str, &str)> {
        vec![
            ("⭾ / ⬇", "Next"),
            ("⇧+⭾ / ⬆", "Previous"),
            ("⏎ / ␣", "Open/Select"),
            ("Esc / Ctrl+C", "Quit"),
        ]
    }

    fn create_config_io_form() -> Form {
        Form::new()
            .field(
                ChoiceInput::new("Input source")
                    .options(
                        SourceKind::ALL
                            .into_iter()
                            .map(|s| (FieldValue::Text(s.as_str().to_string()), s.as_str()))
                            .collect(),
                    )
                    .required(),
            )
            .field(TextInput::new("Output file"))
            .cancel_button("Cancel")
            .submit_button("Next")
            .style(THEME.popups)
            .buttons_style(THEME.popups_button)
            .highlight_style(THEME.popups_highlight)
    }

    fn create_config_tcp_form() -> Form {
        Form::new()
            .field(TextInput::new("Host").required().with_input("127.0.0.1"))
            .field(
                TextInput::new("Port")
                    .required()
                    .with_input("23000")
                    .validator(Box::new(NumericString)),
            )
            .field(TextInput::new("Timeout [ms]").validator(Box::new(NumericString)))
            .cancel_button("Back")
            .submit_button("Finish")
            .style(THEME.popups)
            .buttons_style(THEME.popups_button)
            .highlight_style(THEME.popups_highlight)
    }

    fn create_config_serial_form() -> Form {
        Form::new()
            .field(
                TextInput::new("Path")
                    .required()
                    .validator(Box::new(PathString)),
            )
            .field(
                ChoiceInput::new("Baud rate")
                    .options(
                        AppSetup::BAUD_RATES
                            .into_iter()
                            .map(|b| (FieldValue::Int(b as i64), b.to_string()))
                            .collect(),
                    )
                    .with_selected(FieldValue::Int(9600))
                    .required(),
            )
            .field(
                ChoiceInput::new("Data bits")
                    .options(
                        (5..=8)
                            .map(|d| (FieldValue::Int(d as i64), d.to_string()))
                            .collect(),
                    )
                    .required(),
            )
            .field(
                ChoiceInput::new("Parity")
                    .options(vec![
                        (FieldValue::Text("None".to_string()), "None"),
                        (FieldValue::Text("Odd".to_string()), "Odd"),
                        (FieldValue::Text("Even".to_string()), "Even"),
                    ])
                    .required(),
            )
            .field(
                ChoiceInput::new("Stop bits")
                    .options(vec![(FieldValue::Int(1), "1"), (FieldValue::Int(2), "2")])
                    .required(),
            )
            .field(
                ChoiceInput::new("Flow control")
                    .options(vec![
                        (FieldValue::Text("None".to_string()), "None"),
                        (FieldValue::Text("SW".to_string()), "Software"),
                        (FieldValue::Text("HW".to_string()), "Hardware"),
                    ])
                    .required(),
            )
            .field(TextInput::new("Timeout [ms]").validator(Box::new(NumericString)))
            .field(CheckboxInput::new("Exclusive access"))
            .cancel_button("Back")
            .submit_button("Finish")
            .style(THEME.popups)
            .buttons_style(THEME.popups_button)
            .highlight_style(THEME.popups_highlight)
    }

    fn create_config_file_form() -> Form {
        Form::new()
            .field(
                TextInput::new("Path")
                    .required()
                    .validator(Box::new(PathString)),
            )
            .field(CheckboxInput::new("Replay"))
            .field(
                TextInput::new("Replay speed")
                    .with_input("1.0")
                    .validator(Box::new(ReplaySpeed)),
            )
            .cancel_button("Back")
            .submit_button("Finish")
            .style(THEME.popups)
            .buttons_style(THEME.popups_button)
            .highlight_style(THEME.popups_highlight)
    }
}

#[derive(Debug)]
pub enum SetupStep {
    IoConfig,
    SourceConfig(SourceKind),
    Done,
}

pub enum SetupAction {
    Continue,
    Cancel,
    Complete(DataSource, Option<PathBuf>),
}

#[derive(Clone, Copy, Debug)]
pub enum SourceKind {
    Tcp,
    Serial,
    File,
}

impl SourceKind {
    pub const ALL: [Self; 3] = [Self::Tcp, Self::Serial, Self::File];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "TCP stream",
            Self::Serial => "Serial port",
            Self::File => "File",
        }
    }
}

impl From<&FormResults> for SourceKind {
    fn from(results: &FormResults) -> Self {
        let mut source_kind = SourceKind::Tcp;

        for field_results in results {
            if let ("Input source", FieldValue::Text(v)) = field_results.decompose() {
                match v.as_str() {
                    v if v == SourceKind::Tcp.as_str() => {
                        source_kind = SourceKind::Tcp;
                    }
                    v if v == SourceKind::Serial.as_str() => {
                        source_kind = SourceKind::Serial;
                    }
                    v if v == SourceKind::File.as_str() => {
                        source_kind = SourceKind::File;
                    }
                    _ => {}
                }
            }
        }
        source_kind
    }
}

impl TryFrom<&FormResults> for PathBuf {
    type Error = ();
    fn try_from(results: &FormResults) -> Result<Self, Self::Error> {
        for field_results in results {
            if let ("Output file", FieldValue::Text(v)) = field_results.decompose() {
                if v.trim().is_empty() {
                    return Err(());
                } else {
                    return Ok(v.into());
                }
            }
        }
        Err(())
    }
}

impl From<&FormResults> for TcpConfig {
    fn from(results: &FormResults) -> Self {
        let mut tcp_config = TcpConfig::default();
        for field_results in results {
            match field_results.decompose() {
                ("Host", FieldValue::Text(v)) => {
                    tcp_config.host = v.clone();
                }
                ("Port", FieldValue::Text(v)) => {
                    tcp_config.port = v.parse::<u16>().unwrap_or_default();
                }
                ("Timeout [ms]", FieldValue::Text(v)) => {
                    tcp_config.timeout = v.parse::<u64>().ok();
                }
                _ => {}
            }
        }
        tcp_config
    }
}

impl From<&FormResults> for SerialConfig {
    fn from(results: &FormResults) -> Self {
        let mut serial_config = SerialConfig::default();

        for field_results in results {
            match field_results.decompose() {
                ("Path", FieldValue::Text(v)) => {
                    serial_config.serial_path = v.clone();
                }
                ("Baud rate", FieldValue::Int(v)) => {
                    serial_config.baudrate = *v as u32;
                }
                ("Data bits", FieldValue::Int(v)) => {
                    serial_config.data_bits = CliDataBits::from(*v as u32);
                }
                ("Parity", FieldValue::Text(v)) => {
                    serial_config.parity = CliParity::from(v.as_str());
                }
                ("Stop bits", FieldValue::Int(v)) => {
                    serial_config.stop_bits = CliStopBits::from(*v as u32);
                }
                ("Flow control", FieldValue::Text(v)) => {
                    serial_config.flow_control = CliFlowControl::from(v.as_str());
                }
                ("Timeout [ms]", FieldValue::Text(v)) => {
                    serial_config.timeout = v.parse::<u64>().ok();
                }
                ("Exclusive access", FieldValue::Bool(v)) => {
                    serial_config.exclusive = Some(*v);
                }
                _ => {}
            }
        }
        serial_config
    }
}

impl From<&FormResults> for FileConfig {
    fn from(results: &FormResults) -> Self {
        let mut file_config = FileConfig::default();
        for field_results in results {
            match field_results.decompose() {
                ("Path", FieldValue::Text(v)) => {
                    file_config.path = PathBuf::from(v);
                }
                ("Replay", FieldValue::Bool(v)) => {
                    file_config.replay = *v;
                }
                ("Replay speed", FieldValue::Text(v)) => {
                    file_config.replay_speed =
                        parse_replay_speed(v).unwrap_or(file_config.replay_speed);
                }
                _ => {}
            }
        }
        file_config
    }
}

impl TcpConfig {
    pub fn read_timeout(&self) -> Duration {
        self.timeout
            .filter(|&millis| millis > 0)
            .map_or(DEFAULT_STREAM_READ_TIMEOUT, Duration::from_millis)
    }
}

impl SerialConfig {
    pub fn read_timeout(&self) -> Duration {
        self.timeout
            .map_or(DEFAULT_STREAM_READ_TIMEOUT, Duration::from_millis)
    }
}

struct PathString;

impl Validator for PathString {
    fn validate(&self, value: &str) -> Result<(), String> {
        let path = Path::new(value);
        path.exists()
            .then_some(())
            .ok_or("Path does not exists".to_string())
    }
}

struct NumericString;

impl Validator for NumericString {
    fn validate(&self, value: &str) -> Result<(), String> {
        // Allow empty string to be valid. If the field is required, the form will handle that
        // validation separately, if not required, the field should be considered valid if empty.
        if value.is_empty() {
            Ok(())
        } else {
            value
                .parse::<u64>()
                .map(|_| ())
                .map_err(|_| "Value is not a valid number".to_string())
        }
    }
}

struct ReplaySpeed;

impl Validator for ReplaySpeed {
    fn validate(&self, value: &str) -> Result<(), String> {
        // An empty value falls back to the default replay speed.
        if value.is_empty() {
            Ok(())
        } else {
            parse_replay_speed(value).map(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::form::field::FieldResult;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn press_with(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn esc_cancels_from_io_config() {
        let mut setup = AppSetup::new();

        let action = setup.handle_key_event(press(KeyCode::Esc)).unwrap();

        assert!(matches!(action, SetupAction::Cancel));
    }

    #[test]
    fn esc_cancels_from_source_config() {
        let mut setup = AppSetup::new();
        setup.step = SetupStep::SourceConfig(SourceKind::Tcp);

        let action = setup.handle_key_event(press(KeyCode::Esc)).unwrap();

        assert!(matches!(action, SetupAction::Cancel));
    }

    #[test]
    fn ctrl_c_cancels_setup() {
        let mut setup = AppSetup::new();

        let action = setup
            .handle_key_event(press_with(KeyCode::Char('c'), KeyModifiers::CONTROL))
            .unwrap();

        assert!(matches!(action, SetupAction::Cancel));
    }

    fn serial_config_with_flow_control(value: &str) -> SerialConfig {
        let results = FormResults::from_results(vec![FieldResult::new(
            "Flow control",
            FieldValue::Text(value.to_string()),
        )]);

        SerialConfig::from(&results)
    }

    #[test]
    fn serial_config_maps_flow_control_values() {
        assert!(matches!(
            serial_config_with_flow_control("None").flow_control,
            CliFlowControl::None
        ));
        assert!(matches!(
            serial_config_with_flow_control("SW").flow_control,
            CliFlowControl::Software
        ));
        assert!(matches!(
            serial_config_with_flow_control("HW").flow_control,
            CliFlowControl::Hardware
        ));
    }

    fn file_config_with_replay(replay: bool, speed: &str) -> FileConfig {
        let results = FormResults::from_results(vec![
            FieldResult::new("Path", FieldValue::Text("track.nmea".to_string())),
            FieldResult::new("Replay", FieldValue::Bool(replay)),
            FieldResult::new("Replay speed", FieldValue::Text(speed.to_string())),
        ]);

        FileConfig::from(&results)
    }

    #[test]
    fn file_config_maps_replay_options() {
        let config = file_config_with_replay(true, "0.5");
        assert_eq!(config.path, PathBuf::from("track.nmea"));
        assert!(config.replay);
        assert_eq!(config.replay_speed, 0.5);

        let config = file_config_with_replay(false, "2.0");
        assert!(!config.replay);
        assert_eq!(config.replay_speed, 2.0);
    }

    #[test]
    fn file_config_keeps_default_speed_for_invalid_input() {
        let config = file_config_with_replay(true, "invalid");
        assert_eq!(config.replay_speed, FileConfig::default().replay_speed);
    }

    #[test]
    fn replay_speed_validator_accepts_empty_and_valid_values() {
        assert!(ReplaySpeed.validate("").is_ok());
        assert!(ReplaySpeed.validate("0.01").is_ok());
        assert!(ReplaySpeed.validate("2.0").is_ok());
        assert!(ReplaySpeed.validate("0.005").is_err());
        assert!(ReplaySpeed.validate("invalid").is_err());
    }

    fn tcp_config_with_timeout(value: &str) -> TcpConfig {
        let results = FormResults::from_results(vec![
            FieldResult::new("Host", FieldValue::Text("127.0.0.1".to_string())),
            FieldResult::new("Port", FieldValue::Text("23000".to_string())),
            FieldResult::new("Timeout [ms]", FieldValue::Text(value.to_string())),
        ]);

        TcpConfig::from(&results)
    }

    #[test]
    fn tcp_config_maps_timeout() {
        assert_eq!(tcp_config_with_timeout("500").timeout, Some(500));
        assert_eq!(tcp_config_with_timeout("").timeout, None);
    }

    #[test]
    fn tcp_read_timeout_falls_back_when_unset_or_zero() {
        assert_eq!(
            tcp_config_with_timeout("").read_timeout(),
            DEFAULT_STREAM_READ_TIMEOUT
        );
        assert_eq!(
            tcp_config_with_timeout("0").read_timeout(),
            DEFAULT_STREAM_READ_TIMEOUT
        );
    }

    #[test]
    fn tcp_read_timeout_uses_custom_value() {
        assert_eq!(
            tcp_config_with_timeout("250").read_timeout(),
            Duration::from_millis(250)
        );
    }

    #[test]
    fn serial_read_timeout_defaults_and_uses_custom_value() {
        assert_eq!(
            SerialConfig::default().read_timeout(),
            DEFAULT_STREAM_READ_TIMEOUT
        );
        assert_eq!(
            SerialConfig {
                timeout: Some(0),
                ..Default::default()
            }
            .read_timeout(),
            Duration::ZERO
        );
        assert_eq!(
            SerialConfig {
                timeout: Some(250),
                ..Default::default()
            }
            .read_timeout(),
            Duration::from_millis(250)
        );
    }

    fn output_path_from(value: &str) -> Option<PathBuf> {
        let results = FormResults::from_results(vec![FieldResult::new(
            "Output file",
            FieldValue::Text(value.to_string()),
        )]);

        PathBuf::try_from(&results).ok()
    }

    #[test]
    fn empty_output_file_is_treated_as_not_provided() {
        assert_eq!(output_path_from(""), None);
        assert_eq!(output_path_from("   "), None);
    }

    #[test]
    fn non_empty_output_file_is_preserved() {
        assert_eq!(
            output_path_from("track.nmea"),
            Some(PathBuf::from("track.nmea"))
        );
    }
}
