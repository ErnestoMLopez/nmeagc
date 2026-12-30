use clap::{crate_name, crate_version};
use ratatui::Frame;
use ratatui::layout::{
    Constraint, Direction, HorizontalAlignment, Layout, Margin, Offset, Position, Rect,
};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Tabs};
use strum::IntoEnumIterator;

use crate::app::{App, AppTab};
use crate::frames::Lla;
use crate::gnss::SvData;
use crate::nmea::{RawNmeaLog, RawNmeaStatus};
use crate::setup::{SetupStep, SourceKind};
use crate::theme::THEME;
use crate::widgets::plots::groundtrack_plot::GroundtrackPlot;
use crate::widgets::plots::position_plot::PositionPlot;
use crate::widgets::plots::satellite::{Satellite, SatelliteState};
use crate::widgets::plots::scatter_plot::{Colormap, ScatterPlot};
use crate::widgets::plots::skyplot::Skyplot;
use crate::widgets::signals_monitor::{SignalInfo, SignalsMonitor};

impl App {
    pub fn render(&mut self, frame: &mut Frame) {
        let screen = Block::new().style(THEME.root);
        frame.render_widget(screen, frame.area());

        if self.interactive_setup {
            let interactive_setup_area = centered_rect(60, 75, frame.area());
            render_interactive_setup(self, frame, interactive_setup_area);
            return;
        }

        let layout = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ]);
        let [titlebar_area, tabcontent_area, footer_area] = frame.area().layout(&layout);

        render_tabs_title(self, frame, titlebar_area);
        render_footer(self, frame, footer_area);

        match self.tab {
            AppTab::Monitor => render_monitor_tab(self, frame, tabcontent_area),
            AppTab::Map => render_map_tab(self, frame, tabcontent_area),
            AppTab::Raw => render_raw_tab(self, frame, tabcontent_area),
        }
    }
}

fn render_tabs_title(app: &App, frame: &mut Frame, area: Rect) {
    let app_name = format!("{} {}", crate_name!(), crate_version!());

    let layout = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(app_name.len() as u16 + 2),
    ]);
    let [tabs_area, title_area] = area.layout(&layout);

    let title = Paragraph::new(app_name)
        .right_aligned()
        .style(THEME.app_title);
    let tab_titles = AppTab::iter().map(|tab| tab.as_str());
    let tabs = Tabs::new(tab_titles)
        .style(THEME.tabs)
        .highlight_style(THEME.tabs_selected)
        .select(app.tab as usize)
        .divider("");

    frame.render_widget(title, title_area);
    frame.render_widget(tabs, tabs_area);
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    let mouse = app.mouse_position.map_or_else(
        || "Mouse at: (-,-)".to_string(),
        |position| format!("Mouse at: {:?}", position),
    );
    let debug_data = Paragraph::new(mouse)
        .alignment(HorizontalAlignment::Right)
        .bg(Color::Black);
    frame.render_widget(debug_data, area);
}

fn render_monitor_tab(app: &mut App, frame: &mut Frame, area: Rect) {
    let layout = Layout::horizontal([Constraint::Min(35), Constraint::Percentage(70)]);
    let [left_area, right_area] = area.layout(&layout);

    let layout = Layout::vertical([
        Constraint::Max(4),
        Constraint::Fill(1),
        Constraint::Length(left_area.width / 2 + ScatterPlot::LEGEND_HEIGHT),
    ]);
    let [time_area, position_area, scatter_area] = left_area.layout(&layout);

    let layout = Layout::vertical([Constraint::Max(15), Constraint::Min(20)]);
    let [signals_monitor_area, lower_area] = right_area.layout(&layout);

    let layout = Layout::horizontal([Constraint::Percentage(60), Constraint::Min(15)]);
    let [chartsplot_area, skyplot_area] = lower_area.layout(&layout);

    let time_block = Block::bordered().title("Time").style(THEME.borders);
    let position_block = Block::bordered().title("Position").style(THEME.borders);

    let lines = vec![
        Line::from(format!(
            "Latitude:  {}",
            app.nav_data
                .latitude
                .map_or("-".to_string(), |latitude| latitude.to_string())
        )),
        Line::from(format!(
            "Longitude: {}",
            app.nav_data
                .longitude
                .map_or("-".to_string(), |longitude| longitude.to_string())
        )),
        Line::from(format!(
            "Altitude:  {}",
            app.nav_data
                .altitude
                .map_or("-".to_string(), |altitude| altitude.to_string())
        )),
    ];
    let position_text = Paragraph::new(lines).block(position_block);

    let signals_monitor = SignalsMonitor::from(&*app)
        .block(
            Block::bordered()
                .title("Signals monitor")
                .style(THEME.borders),
        )
        .style(THEME.content);

    let skyplot = Skyplot::from(&*app)
        .block(Block::bordered().title("Skyplot").style(THEME.borders))
        .style(THEME.content)
        .with_hover(app.mouse_position.map(Position::from));
    let position_state = &app.widgets.position_plot_state;
    let scatter_state = &app.widgets.scatter_plot_state;
    let position_end = position_state.end_elapsed(&app.nav_history);
    let position_history = app.nav_history.window(position_state.span, position_end);
    let scatter_history = app.nav_history.recent(ScatterPlot::TIME_SPAN);
    let scatter_plot = ScatterPlot::from_history(scatter_history, scatter_state)
        .block(Block::bordered().title("Scatter plot").style(THEME.borders))
        .colormap(Colormap::Viridis)
        .style(THEME.content);
    let position_plots = PositionPlot::from_history(position_history, position_state)
        .block(
            Block::bordered()
                .title("Position plot")
                .style(THEME.borders),
        )
        .style(THEME.content);

    frame.render_widget(time_block, time_area);
    frame.render_widget(position_text, position_area);
    frame.render_widget(signals_monitor, signals_monitor_area);
    frame.render_widget(scatter_plot, scatter_area);
    frame.render_widget(position_plots, chartsplot_area);
    frame.render_widget(skyplot, skyplot_area);
}

fn render_map_tab(app: &App, frame: &mut Frame, area: Rect) {
    let layout = Layout::horizontal([Constraint::Percentage(30), Constraint::Percentage(70)]);
    let [nav_area, map_area] = area.layout(&layout);

    let block = Block::bordered().title("Navigation").style(THEME.borders);
    let groundtrack_history = app.nav_history.recent(GroundtrackPlot::TIME_SPAN);
    let receiver = groundtrack_history.clone().next_back().map(|entry| {
        Lla::new(
            entry.latitude(),
            entry.longitude(),
            entry.altitude().unwrap_or(0.0),
        )
    });
    let satellites = Satellite::geodetic_from_sv_data(&app.sv_data, receiver);
    let groundtrack_state = &app.widgets.groundtrack_plot_state;
    let groundtrack = GroundtrackPlot::from_history(groundtrack_history, groundtrack_state)
        .block(Block::bordered().title("Groundtrack").style(THEME.borders))
        .style(THEME.content)
        .with_satellites(satellites)
        .with_hover(app.mouse_position.map(Position::from));

    frame.render_widget(block, nav_area);
    frame.render_widget(groundtrack, map_area);
}

fn render_raw_tab(app: &App, frame: &mut Frame, area: Rect) {
    let layout = Layout::horizontal([Constraint::Percentage(30), Constraint::Percentage(70)]);
    let [left_area, right_area] = area.layout(&layout);
    let layout = Layout::vertical([Constraint::Min(0), Constraint::Max(3)]);
    let [upper_area, lower_area] = right_area.layout(&layout);

    let msg_area = left_area;
    let raw_area = upper_area;
    let search_area = lower_area;

    let block_msg = Block::bordered().title("Messages").style(THEME.borders);
    let block_raw = Block::bordered().title("Raw data").style(THEME.borders);
    let block_search = Block::bordered().title("Search").style(THEME.borders);

    let logs = Text::from(app.raw_data.iter().map(Line::from).collect::<Vec<Line>>());

    let scroll_offset =
        (app.raw_data.len() as u16).saturating_sub(raw_area.height.saturating_sub(2));

    let logs_paragraph = Paragraph::new(logs)
        .block(block_raw)
        .left_aligned()
        .scroll((scroll_offset, 0));

    frame.render_widget(block_msg, msg_area);
    frame.render_widget(logs_paragraph, raw_area);
    frame.render_widget(block_search, search_area);
}

fn render_interactive_setup(app: &mut App, frame: &mut Frame, area: Rect) {
    frame.render_widget(Clear, area);
    let key_bindings = app.setup.get_key_bindings();
    let key_bindings_line = Line::from(
        key_bindings
            .iter()
            .enumerate()
            .flat_map(|(i, (key, label))| {
                vec![
                    Span::styled("[", THEME.popups),
                    Span::styled(*key, THEME.key_binding.key),
                    Span::styled(" : ", THEME.key_binding.description),
                    Span::styled(*label, THEME.key_binding.description),
                    Span::styled("]", THEME.popups),
                    if i != key_bindings.len() - 1 { " " } else { "" }.into(),
                ]
            })
            .collect::<Vec<Span>>(),
    )
    .centered();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(THEME.popups)
        .style(THEME.popups)
        .title_bottom(key_bindings_line);
    let inner_area = block.inner(area);
    let layout = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]);
    let [app_name_area, setup_area] = inner_area.layout(&layout);

    let app_name = format!("{} {}", crate_name!(), crate_version!());

    frame.render_widget(block, area);
    frame.render_widget(Text::from(app_name).bold().centered(), app_name_area);

    match app.setup.step {
        SetupStep::IoConfig => render_setup_io(app, frame, setup_area),
        SetupStep::SourceConfig(SourceKind::Tcp) => render_setup_tcp(app, frame, setup_area),
        SetupStep::SourceConfig(SourceKind::Serial) => render_setup_serial(app, frame, setup_area),
        SetupStep::SourceConfig(SourceKind::File) => render_setup_file(app, frame, setup_area),
        _ => {}
    }
}

fn render_setup_io(app: &mut App, frame: &mut Frame, area: Rect) {
    let area = area.inner(Margin::new(2, 1));
    let options_area = area.inner(Margin::new(2, 1));
    let options_area = options_area.offset(Offset::new(0, 1));

    frame.render_widget(Text::from("Enter input/output configuration:"), area);
    frame.render_widget(&app.setup.config_io, options_area);
}

fn render_setup_tcp(app: &mut App, frame: &mut Frame, area: Rect) {
    let area = area.inner(Margin::new(2, 1));
    let options_area = area.inner(Margin::new(2, 1));
    let options_area = options_area.offset(Offset::new(0, 1));

    frame.render_widget(Text::from("Enter TCP stream configuration:"), area);
    frame.render_widget(&app.setup.config_tcp, options_area);
}

fn render_setup_serial(app: &mut App, frame: &mut Frame, area: Rect) {
    let area = area.inner(Margin::new(2, 1));
    let options_area = area.inner(Margin::new(2, 1));
    let options_area = options_area.offset(Offset::new(0, 1));

    frame.render_widget(Text::from("Enter serial port configuration:"), area);
    frame.render_widget(&app.setup.config_serial, options_area);
}
fn render_setup_file(app: &mut App, frame: &mut Frame, area: Rect) {
    let area = area.inner(Margin::new(2, 1));
    let options_area = area.inner(Margin::new(2, 1));
    let options_area = options_area.offset(Offset::new(0, 1));

    frame.render_widget(Text::from("Enter input file configuration:"), area);
    frame.render_widget(&app.setup.config_file, options_area);
}

impl From<&SvData> for SatelliteState {
    fn from(sv: &SvData) -> Self {
        if sv.signals().iter().any(|signal| signal.is_used) {
            Self::Used
        } else if !sv.signals().is_empty() {
            Self::Tracked
        } else {
            Self::Visible
        }
    }
}

impl Satellite {
    /// Builds topocentric satellites for the skyplot from the geometry exposed by `SvData`.
    pub fn topocentric_from_sv_data(sv_data: &[SvData]) -> Vec<Self> {
        sv_data
            .iter()
            .filter_map(|sv| {
                let aer = sv.topocentric_position()?;

                Some(Self::from_topocentric(
                    sv.gnss,
                    sv.svid,
                    SatelliteState::from(sv),
                    aer.elevation,
                    aer.azimuth,
                ))
            })
            .collect()
    }

    /// Resolves geodetic satellites for the groundtrack from `SvData`.
    pub fn geodetic_from_sv_data(sv_data: &[SvData], receiver: Option<Lla>) -> Vec<Self> {
        sv_data
            .iter()
            .filter_map(|sv| {
                let lla = sv.geodetic_position(receiver)?;
                Some(Self::from_geodetic(
                    sv.gnss,
                    sv.svid,
                    SatelliteState::from(sv),
                    lla.latitude,
                    lla.longitude,
                ))
            })
            .collect()
    }
}

impl<'a> From<&RawNmeaLog> for Line<'a> {
    fn from(log: &RawNmeaLog) -> Self {
        let sentence = log.sentence.clone();
        match log.status {
            RawNmeaStatus::Gnss => Line::styled(sentence, Style::new().gray()),
            RawNmeaStatus::Error => Line::styled(sentence, Style::new().red()),
            RawNmeaStatus::Other => Line::styled(sentence, Style::new().light_blue()),
            RawNmeaStatus::Unimplemented => Line::styled(sentence, Style::new().yellow()),
        }
    }
}

impl<'a> From<&App> for Skyplot<'a> {
    fn from(app: &App) -> Self {
        Skyplot::new(Satellite::topocentric_from_sv_data(&app.sv_data))
    }
}

impl<'a> From<&App> for SignalsMonitor<'a> {
    fn from(app: &App) -> Self {
        let signals = app
            .sv_data
            .iter()
            .flat_map(|sv| {
                sv.signals().iter().map(|signal| {
                    SignalInfo::new(signal.signal, sv.svid, signal.cn0 as u8, signal.is_used)
                })
            })
            .collect();

        SignalsMonitor::new(signals)
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::cli::Cli;

    fn render_setup(kind: SourceKind, width: u16, height: u16) -> String {
        let args = Cli::try_parse_from(["nmeagc", "-i"]).unwrap();
        let mut app = App::new(args);
        app.setup.step = SetupStep::SourceConfig(kind);

        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();

        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn serial_setup_fits_in_standard_terminal() {
        let screen = render_setup(SourceKind::Serial, 80, 24);

        for text in [
            "Path*:",
            "Baud rate*:",
            "Data bits*:",
            "Parity*:",
            "Stop bits*:",
            "Flow control*:",
            "Timeout [ms]:",
            "Exclusive access",
            "Finish",
        ] {
            assert!(screen.contains(text), "missing {text} in serial setup");
        }
    }

    #[test]
    fn file_setup_fits_in_standard_terminal() {
        let screen = render_setup(SourceKind::File, 80, 24);

        for text in ["Path*:", "Replay", "Replay speed:", "Finish"] {
            assert!(screen.contains(text), "missing {text} in file setup");
        }
    }

    mod satellites {
        use super::super::*;
        use crate::gnss::{Gnss, GnssSignal, GpsSignal};

        fn sv() -> SvData {
            SvData::new(Gnss::Gps, 2)
        }

        #[test]
        fn satellite_state_is_visible_without_tracked_signals() {
            assert_eq!(SatelliteState::from(&sv()), SatelliteState::Visible);
        }

        #[test]
        fn satellite_state_is_tracked_when_no_signal_is_used() {
            let mut sv = sv();
            sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(false));

            assert_eq!(SatelliteState::from(&sv), SatelliteState::Tracked);
        }

        #[test]
        fn satellite_state_is_used_when_any_signal_is_used() {
            let mut sv = sv();
            sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(false));
            sv.update_signal(GnssSignal::Gps(GpsSignal::L5I), Some(30.0), Some(true));

            assert_eq!(SatelliteState::from(&sv), SatelliteState::Used);
        }

        #[test]
        fn topocentric_satellites_require_position() {
            assert!(Satellite::topocentric_from_sv_data(&[sv()]).is_empty());
        }

        #[test]
        fn topocentric_satellites_are_built_from_sv_data() {
            let mut sv = sv();
            sv.update_geometry(Some(45.0), Some(120.0));
            sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(true));

            let satellites = Satellite::topocentric_from_sv_data(&[sv]);

            assert_eq!(satellites.len(), 1);
            let satellite = satellites[0];
            assert_eq!(satellite.gnss(), Gnss::Gps);
            assert_eq!(satellite.svid(), 2);
            assert_eq!(satellite.state(), SatelliteState::Used);
            assert_eq!(satellite.topocentric(), Some((45.0, 120.0)));
            assert_eq!(satellite.geodetic(), None);
        }

        #[test]
        fn topocentric_satellites_skip_invalid_geometry() {
            let mut below_horizon = sv();
            below_horizon.update_geometry(Some(-1.0), Some(0.0));
            let mut invalid_azimuth = sv();
            invalid_azimuth.update_geometry(Some(45.0), Some(361.0));

            assert!(
                Satellite::topocentric_from_sv_data(&[sv(), below_horizon, invalid_azimuth])
                    .is_empty()
            );
        }

        #[test]
        fn geodetic_satellites_are_built_from_sv_data() {
            let receiver = Some(Lla::new(0.0, 0.0, 0.0));
            let mut sv = sv();
            sv.update_geometry(Some(45.0), Some(0.0));
            sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(true));

            let satellites = Satellite::geodetic_from_sv_data(&[sv], receiver);

            assert_eq!(satellites.len(), 1);
            let satellite = satellites[0];
            assert_eq!(satellite.gnss(), Gnss::Gps);
            assert_eq!(satellite.svid(), 2);
            assert_eq!(satellite.state(), SatelliteState::Used);
            assert_eq!(satellite.topocentric(), None);
            let (latitude, longitude) = satellite.geodetic().unwrap();
            assert!(latitude > 0.0);
            assert!(longitude.abs() < 1e-6);
        }

        #[test]
        fn geodetic_satellites_skip_missing_or_invalid_geometry() {
            let receiver = Some(Lla::new(0.0, 0.0, 0.0));
            let mut horizontal = sv();
            horizontal.update_geometry(Some(0.0), Some(0.0));
            let mut below_horizon = sv();
            below_horizon.update_geometry(Some(-1.0), Some(0.0));
            let mut used = horizontal.clone();
            used.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(true));

            let satellites =
                Satellite::geodetic_from_sv_data(&[sv(), below_horizon, used], receiver);

            assert_eq!(satellites.len(), 1);
            assert_eq!(satellites[0].state(), SatelliteState::Used);
            assert_eq!(satellites[0].topocentric(), None);
            assert!(satellites[0].geodetic().unwrap().0 > 0.0);
        }

        #[test]
        fn geodetic_satellites_require_a_valid_receiver_for_approximation() {
            let mut satellite = sv();
            satellite.update_geometry(Some(45.0), Some(0.0));

            assert!(Satellite::geodetic_from_sv_data(&[satellite.clone()], None).is_empty());
            assert!(
                Satellite::geodetic_from_sv_data(&[satellite], Some(Lla::new(f64::NAN, 0.0, 0.0)),)
                    .is_empty()
            );
        }
    }
}
