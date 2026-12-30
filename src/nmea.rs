use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use color_eyre::Result;
use color_eyre::eyre::WrapErr;
use log::debug;
use nmea::ParseResult;
use nmea::sentences::gns::NavigationStatus;
use nmea::sentences::{FixType, GgaData, GllData, GnsData, GsaData, GsvData, RmcData};

use crate::app::{App, AppEvent};
use crate::event::{Event, EventThread};
use crate::gnss::history::NavigationHistoryEntry;
use crate::gnss::{Gnss, GnssSignal, SolutionType, SvData};
use crate::replay::{ReplayThrottle, ReplayTimestamp};

/// NMEA messages relevant to the application, already parsed from their raw sentence.
#[derive(Debug)]
pub enum NmeaGnssMessage {
    Gga(GgaData),
    Rmc(RmcData),
    Gns(GnsData),
    Gsa(GsaData),
    Gsv(GsvData),
    Gll(GllData),
}

impl TryFrom<ParseResult> for NmeaGnssMessage {
    type Error = ();
    fn try_from(result: ParseResult) -> Result<Self, Self::Error> {
        match result {
            ParseResult::GGA(data) => Ok(Self::Gga(data)),
            ParseResult::RMC(data) => Ok(Self::Rmc(data)),
            ParseResult::GNS(data) => Ok(Self::Gns(data)),
            ParseResult::GSA(data) => Ok(Self::Gsa(data)),
            ParseResult::GSV(data) => Ok(Self::Gsv(data)),
            ParseResult::GLL(data) => Ok(Self::Gll(data)),
            _ => Err(()),
        }
    }
}

/// GSV cycle being assembled for a constellation.
#[derive(Debug, Default)]
pub struct GsvAssembler {
    /// Parts of the cycle being assembled, keyed by sentence number.
    pending: BTreeMap<u16, GsvData>,
    /// Number of sentences expected in the cycle being assembled.
    expected: u16,
}

impl GsvAssembler {
    /// Adds a part received from a GSV sentence.
    ///
    /// The sentences of a cycle describe the satellites at the same instant, so parts from
    /// different cycles must not be combined. The cycle is committed only once all its parts have
    /// been received; an incomplete cycle is discarded when the next one starts.
    fn push(&mut self, part: GsvData) {
        if part.sentence_num == 0 || part.sentence_num > part.number_of_sentences {
            return;
        }

        if part.sentence_num == 1 {
            self.pending.clear();
            self.expected = part.number_of_sentences;
        } else if self.pending.is_empty() || part.number_of_sentences != self.expected {
            // Without the first sentence there is no way to tell which cycle the part belongs
            // to, and a cycle with a different number of sentences cannot be mixed with the one
            // being assembled.
            return;
        }

        self.pending.insert(part.sentence_num, part);
    }

    /// Returns the parts of the cycle being assembled, ordered by sentence number, once all of
    /// them have been received.
    fn try_assemble(&mut self) -> Option<Vec<GsvData>> {
        if !self.pending.is_empty() && self.pending.len() == usize::from(self.expected) {
            Some(mem::take(&mut self.pending).into_values().collect())
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
pub struct RawNmeaLog {
    pub sentence: String,
    pub status: RawNmeaStatus,
}

#[derive(Clone, Debug)]
pub enum RawNmeaStatus {
    Gnss,
    Unimplemented,
    Other,
    Error,
}

impl From<nmea::sentences::FixType> for SolutionType {
    fn from(source: nmea::sentences::FixType) -> Self {
        match source {
            nmea::sentences::FixType::Invalid => Self::Invalid,
            nmea::sentences::FixType::Gps => Self::Sps3D,
            nmea::sentences::FixType::DGps => Self::Differential,
            nmea::sentences::FixType::Pps => Self::Pps,
            nmea::sentences::FixType::Rtk => Self::RtkFixed,
            nmea::sentences::FixType::FloatRtk => Self::RtkFloat,
            nmea::sentences::FixType::Estimated => Self::Extrapolated,
            nmea::sentences::FixType::Manual => Self::Manual,
            nmea::sentences::FixType::Simulation => Self::Simulated,
        }
    }
}

impl From<nmea::sentences::GnssType> for Gnss {
    fn from(source: nmea::sentences::GnssType) -> Self {
        match source {
            nmea::sentences::GnssType::Gps => Self::Gps,
            nmea::sentences::GnssType::Glonass => Self::Glonass,
            nmea::sentences::GnssType::Galileo => Self::Galileo,
            nmea::sentences::GnssType::Beidou => Self::Beidou,
            _ => Self::Other,
        }
    }
}

impl TryFrom<(DateTime<Utc>, SolutionType, &nmea::sentences::GgaData)> for NavigationHistoryEntry {
    type Error = ();

    fn try_from(
        value: (DateTime<Utc>, SolutionType, &nmea::sentences::GgaData),
    ) -> Result<Self, Self::Error> {
        let (time, solution_type, gga) = value;
        let latitude = gga.latitude.ok_or(())?;
        let longitude = gga.longitude.ok_or(())?;
        let altitude = gga.altitude.map(f64::from);

        Ok(Self::new(
            time,
            latitude,
            longitude,
            altitude,
            solution_type,
        ))
    }
}

impl TryFrom<(DateTime<Utc>, SolutionType, &nmea::sentences::GnsData)> for NavigationHistoryEntry {
    type Error = ();

    fn try_from(
        value: (DateTime<Utc>, SolutionType, &nmea::sentences::GnsData),
    ) -> Result<Self, Self::Error> {
        let (time, solution_type, gns) = value;
        let latitude = gns.lat.ok_or(())?;
        let longitude = gns.lon.ok_or(())?;
        let altitude = gns.alt.map(f64::from);

        Ok(Self::new(
            time,
            latitude,
            longitude,
            altitude,
            solution_type,
        ))
    }
}

/// State accumulated from the received NMEA sentences that is needed to interpret them.
#[derive(Debug, Default)]
pub struct NmeaParserData {
    /// GSV cycle assemblers per constellation.
    gsv_assemblers: BTreeMap<Gnss, GsvAssembler>,
}

impl App {
    pub fn update_from_gga(&mut self, gga: &GgaData) {
        let solution_type = gga
            .fix_type
            .map_or(SolutionType::Invalid, SolutionType::from);
        let svs_used = gga.fix_satellites.unwrap_or_default();

        self.nav_data.update_solution(solution_type, svs_used);
        self.nav_data.update_time_of_day(gga.fix_time);
        self.nav_data.update_position(gga.latitude, gga.longitude);
        self.nav_data.update_altitude(
            gga.altitude.map(f64::from),
            gga.geoid_separation.map(f64::from),
        );

        if let Some(time) = self.nav_data.time
            && let Ok(nav_entry) = NavigationHistoryEntry::try_from((time, solution_type, gga))
        {
            self.nav_history.add_entry(nav_entry);
        }
    }

    pub fn update_from_rmc(&mut self, rmc: &RmcData) {
        let time = rmc
            .fix_date
            .zip(rmc.fix_time)
            .map(|(date, time)| date.and_time(time).and_utc());

        self.nav_data.update_time(time);
        self.nav_data.update_position(rmc.lat, rmc.lon);
    }

    pub fn update_from_gns(&mut self, gns: &GnsData) {
        let solution_type = match gns.nav_status {
            Some(NavigationStatus::NotValidForNavigation) => SolutionType::Invalid,
            _ => FixType::from(gns.faa_modes).into(),
        };
        let svs_used = gns.nsattelites as u32;

        self.nav_data.update_solution(solution_type, svs_used);
        self.nav_data.update_time_of_day(gns.fix_time);
        self.nav_data.update_position(gns.lat, gns.lon);
        self.nav_data
            .update_altitude(gns.alt.map(f64::from), gns.geoid_separation.map(f64::from));

        if let Some(time) = self.nav_data.time
            && let Ok(nav_entry) = NavigationHistoryEntry::try_from((time, solution_type, gns))
        {
            self.nav_history.add_entry(nav_entry);
        }
    }

    pub fn update_from_gsv(&mut self, gsv: &GsvData) {
        let gnss: Gnss = gsv.gnss_type.into();
        let gsv_assembler = self
            .nmea_parser_data
            .gsv_assemblers
            .entry(gnss)
            .or_default();

        gsv_assembler.push(gsv.clone());

        if let Some(gsv_block) = gsv_assembler.try_assemble() {
            self.update_sv_data(gnss, &gsv_block);
        }
    }

    pub fn update_from_gll(&mut self, gll: &GllData) {
        // GLL sentences are less informative than other similar sentences. If it does not carry a
        // valid set of data we don't update anything setted by other sentences. If it has valid
        // data we update the solution data, but the solution status is updated only if we don't
        // have nothing previously valid (which would be the case of a receiver startup or a GLL
        // only stream).
        if !gll.valid || gll.latitude.is_none() || gll.longitude.is_none() {
            return;
        }

        self.nav_data.update_time_of_day(gll.fix_time);
        self.nav_data.update_position(gll.latitude, gll.longitude);

        if self.nav_data.solution_type == SolutionType::Invalid {
            let solution_type = gll
                .faa_mode
                .map_or(SolutionType::Sps2D, |mode| FixType::from(mode).into());
            self.nav_data
                .update_solution(solution_type, self.nav_data.svs_used);
        }
    }

    pub fn update_from_gsa(&mut self, gsa: &GsaData) {
        // GN-talker receivers may omit the system ID, making the PRNs ambiguous across
        // constellations, so they cannot be attributed to any of them.
        let Some(system_id) = gsa.system_id else {
            return;
        };

        let gnss = Gnss::from(nmea::sentences::GnssType::from(system_id));
        let signal = GnssSignal::from(gnss);

        // Each GSA sentence reports the satellites used for one constellation during the current
        // epoch, so a new sentence for the same constellation replaces the previous set.
        let used_prns = gsa
            .fix_sats_prn
            .iter()
            .filter_map(|prn| u8::try_from(*prn).ok())
            .collect::<Vec<_>>();

        self.sv_data
            .iter_mut()
            .filter(|sv| sv.gnss == gnss)
            .for_each(|sv| sv.update_signal(signal, None, Some(used_prns.contains(&sv.svid))));
    }

    /// Replaces the satellites of a constellation with those of a completed GSV cycle.
    fn update_sv_data(&mut self, gnss: Gnss, gsv_block: &[GsvData]) {
        // NMEA does not identify the signal, so the data is attributed to the default signal of
        // the constellation.
        let signal = GnssSignal::from(gnss);

        // Each GSV entry gives data of a visible satellite, so we add an SvData. It could report
        // `00` when the signal is visible but not tracked, so a missing or zero SNR leaves the
        // satellite without a signal entry. It also does not report whether the satellite is used
        // in the navigation solution, so we preserve the value set by the last GSA.
        let sv_data = gsv_block
            .iter()
            .rev()
            .flat_map(|part| part.sats_info.iter().flatten())
            .map(|satellite| {
                let svid = satellite.prn() as u8;

                let mut sv = SvData::new(gnss, svid);

                sv.update_geometry(satellite.elevation(), satellite.azimuth());

                if let Some(cn0) = satellite.snr().filter(|cn0| *cn0 > 0.0) {
                    let is_used = self
                        .sv_data
                        .iter()
                        .find(|sv| sv.gnss == gnss && sv.svid == svid)
                        .and_then(|sv| sv.signals().iter().find(|data| data.signal == signal))
                        .is_some_and(|data| data.is_used);

                    sv.update_signal(signal, Some(cn0), Some(is_used));
                }

                sv
            })
            .collect::<Vec<_>>();

        // Replace the previous report of this constellation, leaving the others untouched.
        self.sv_data.retain(|sv| sv.gnss != gnss);
        self.sv_data.extend(sv_data);

        // The sort is stable, so the newest report of each satellite stays first and is the one
        // kept by the deduplication.
        self.sv_data.sort_by_key(|sv| (sv.gnss, sv.svid));
        self.sv_data.dedup_by_key(|sv| (sv.gnss, sv.svid));
    }
}

/// NMEA timestamps are time-of-day values, so a backward jump near midnight is interpreted
/// as a rollover, and gaps above 12 hours are rejected.
impl ReplayTimestamp for NaiveTime {
    fn delta_since(self, earlier: Self) -> Option<Duration> {
        const MAX_DELTA: Duration = Duration::from_hours(12);
        const DAY: TimeDelta = TimeDelta::days(1);

        let delta = self.signed_duration_since(earlier);

        delta
            .to_std()
            .ok()
            .or_else(|| (delta + DAY).to_std().ok())
            .filter(|&d| d <= MAX_DELTA)
    }
}

fn sentence_time(result: &ParseResult) -> Option<NaiveTime> {
    match result {
        ParseResult::GGA(data) => data.fix_time,
        ParseResult::RMC(data) => data.fix_time,
        ParseResult::GNS(data) => data.fix_time,
        ParseResult::GLL(data) => data.fix_time,
        _ => None,
    }
}

/// Runs the NMEA event thread.
///
/// This function emits NMEA events.
pub fn run_nmea_handler<R: BufRead>(
    actor: EventThread,
    app_running: Arc<AtomicBool>,
    mut reader: R,
    mut throttle: Option<ReplayThrottle<NaiveTime>>,
) -> Result<()> {
    let mut line = Vec::new();

    debug!("NMEA handler worker thread started");

    while app_running.load(Ordering::Relaxed) {
        match reader.read_until(b'\n', &mut line) {
            Err(e) if is_read_timeout(&e) => continue,
            Err(e) => return Err(e).wrap_err("Error reading input source"),
            Ok(0) => return Ok(()),
            _ => {
                let sentence =
                    std::str::from_utf8(&line).wrap_err("Error decoding NMEA sentence")?;
                let sentence = sentence.trim_end_matches(['\r', '\n']);

                let parsed = nmea::parse_str(sentence);

                if let Some(throttle) = throttle.as_mut() {
                    let timestamp = parsed.as_ref().ok().and_then(sentence_time);
                    let delta = throttle.delta_time(timestamp);

                    if throttle.sleep_delay(delta, &app_running).is_break() {
                        return Ok(());
                    }
                }

                let raw_status = match &parsed {
                    Ok(ParseResult::GGA(_))
                    | Ok(ParseResult::RMC(_))
                    | Ok(ParseResult::GSA(_))
                    | Ok(ParseResult::GSV(_))
                    | Ok(ParseResult::GNS(_))
                    | Ok(ParseResult::GLL(_)) => RawNmeaStatus::Gnss,
                    Ok(ParseResult::GST(_)) => RawNmeaStatus::Unimplemented,
                    Ok(_) => RawNmeaStatus::Other,
                    Err(_) => RawNmeaStatus::Error,
                };

                if let Ok(result) = parsed
                    && let Ok(message) = NmeaGnssMessage::try_from(result)
                {
                    actor.send(Event::App(AppEvent::NmeaMessage(Box::new(message))));
                }

                let nmea_log = RawNmeaLog {
                    sentence: sentence.to_string(),
                    status: raw_status,
                };

                actor.send(Event::App(AppEvent::RawNmeaSentence(nmea_log)));
            }
        }

        line.clear();
    }

    Ok(())
}

fn is_read_timeout(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use chrono::{NaiveDate, NaiveTime};
    use clap::Parser;

    use super::*;
    use crate::cli::Cli;
    use crate::frames::Height;

    const RMC: &str = "$GPRMC,092750.000,A,5321.6802,N,00630.3372,W,0.02,31.66,280511,,,A*43";
    const GGA: &str = "$GPGGA,092750.000,5321.6802,N,00630.3372,W,1,8,1.03,61.7,M,55.2,M,,*76";
    const GSA: &str = "$GPGSA,A,3,02,05,09,12,17,19,23,28,,,,,1.5,0.9,1.2*34";
    const GNS: &str =
        "$GPGNS,224749.00,3333.4268304,N,11153.3538273,W,D,19,0.6,406.110,-26.294,6.0,0138,S,*46";
    const GNS_INVALID_STATUS: &str =
        "$GNGNS,224749.00,3333.4268304,N,11153.3538273,W,A,19,0.6,406.110,-26.294,6.0,0138,V,*58";
    const GLL: &str = "$GPGLL,5107.0013414,N,11402.3279144,W,205412.00,A,A*73";
    const GLL_DIFFERENTIAL: &str = "$GNGLL,5107.0013414,N,11402.3279144,W,205412.00,A,D*68";
    const INVALID_GLL: &str = "$GNGLL,,,,,181604.00,V,N*5E";
    const VALID_GLL_WITHOUT_POSITION: &str = "$GNGLL,,,,,181604.00,A,N*49";
    const GSV_CYCLE: [&str; 3] = [
        "$GPGSV,3,1,10,2,45,120,45,5,30,250,40,9,60,300,42,12,15,180,35*4C",
        "$GPGSV,3,2,10,17,25,45,38,19,50,210,44,23,10,315,30,28,40,90,41*7A",
        "$GPGSV,3,3,10,31,20,270,39,32,35,150,37*70",
    ];
    const DEMO: &str = include_str!("../examples/demo.nmea");

    fn app() -> App {
        let args = Cli::try_parse_from(["nmeagc", "-i"]).unwrap();
        App::new(args)
    }

    fn gga(sentence: &str) -> GgaData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::GGA(data) => data,
            _ => unreachable!("expected a GGA sentence"),
        }
    }

    fn rmc(sentence: &str) -> RmcData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::RMC(data) => data,
            _ => unreachable!("expected an RMC sentence"),
        }
    }

    fn gsa(sentence: &str) -> GsaData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::GSA(data) => data,
            _ => unreachable!("expected a GSA sentence"),
        }
    }

    fn gns(sentence: &str) -> GnsData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::GNS(data) => data,
            _ => unreachable!("expected a GNS sentence"),
        }
    }

    fn gll(sentence: &str) -> GllData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::GLL(data) => data,
            _ => unreachable!("expected a GLL sentence"),
        }
    }

    fn gsv(sentence: &str) -> GsvData {
        match nmea::parse_str(sentence).unwrap() {
            ParseResult::GSV(data) => data,
            _ => unreachable!("expected a GSV sentence"),
        }
    }

    #[test]
    fn gga_updates_navigation_data() {
        let mut app = app();

        app.update_from_gga(&gga(GGA));

        let latitude = app.nav_data.latitude.unwrap().degrees();
        let longitude = app.nav_data.longitude.unwrap().degrees();

        assert_eq!(app.nav_data.solution_type, SolutionType::Sps3D);
        assert!((latitude - 53.3613366667).abs() < 1e-9);
        assert!((longitude - -6.50562).abs() < 1e-9);
        assert_eq!(
            app.nav_data.altitude,
            Some(Height::MeanSeaLevel(f64::from(61.7_f32)))
        );
        assert_eq!(app.nav_data.geoid_separation, Some(f64::from(55.2_f32)));
        assert_eq!(app.nav_data.svs_used, 8);
        // GGA has no date, so the UTC timestamp can't be built from it alone
        assert_eq!(app.nav_data.time, None);
    }

    #[test]
    fn gga_time_uses_date_from_last_rmc() {
        let mut app = app();

        app.update_from_rmc(&rmc(RMC));
        app.update_from_gga(&gga(GGA));

        let expected = NaiveDate::from_ymd_opt(2011, 5, 28)
            .unwrap()
            .and_hms_opt(9, 27, 50)
            .unwrap()
            .and_utc();

        assert_eq!(app.nav_data.time, Some(expected));
        assert_eq!(
            app.nav_history
                .recent(Duration::ZERO)
                .next()
                .unwrap()
                .solution_type(),
            SolutionType::Sps3D
        );
    }

    #[test]
    fn gns_updates_navigation_data() {
        let mut app = app();

        app.update_from_rmc(&rmc(RMC));
        app.update_from_gns(&gns(GNS));

        let latitude = app.nav_data.latitude.unwrap().degrees();
        let longitude = app.nav_data.longitude.unwrap().degrees();

        assert_eq!(app.nav_data.solution_type, SolutionType::Differential);
        assert_eq!(app.nav_data.svs_used, 19);
        assert!((latitude - 33.55711384).abs() < 1e-9);
        assert!((longitude - -111.889230455).abs() < 1e-9);
        assert_eq!(
            app.nav_data.altitude,
            Some(Height::MeanSeaLevel(f64::from(406.11_f32)))
        );
        assert_eq!(app.nav_data.geoid_separation, Some(f64::from(-26.294_f32)));

        let expected = NaiveDate::from_ymd_opt(2011, 5, 28)
            .unwrap()
            .and_hms_opt(22, 47, 49)
            .unwrap()
            .and_utc();
        assert_eq!(app.nav_data.time, Some(expected));
        assert_eq!(
            app.nav_history
                .recent(Duration::ZERO)
                .next()
                .unwrap()
                .solution_type(),
            SolutionType::Differential
        );
    }

    #[test]
    fn gll_updates_position_and_time() {
        let mut app = app();

        app.update_from_rmc(&rmc(RMC));
        app.update_from_gll(&gll(GLL));

        let latitude = app.nav_data.latitude.unwrap().degrees();
        let longitude = app.nav_data.longitude.unwrap().degrees();

        // The shared FaaMode -> FixType conversion maps an autonomous GLL to FixType::Gps,
        // which in turn maps to Sps3D.
        assert_eq!(app.nav_data.solution_type, SolutionType::Sps3D);
        assert_eq!(app.nav_data.svs_used, 0);
        assert!((latitude - 51.116689023333336).abs() < 1e-9);
        assert!((longitude - -114.03879857333334).abs() < 1e-9);

        let expected = NaiveDate::from_ymd_opt(2011, 5, 28)
            .unwrap()
            .and_hms_opt(20, 54, 12)
            .unwrap()
            .and_utc();
        assert_eq!(app.nav_data.time, Some(expected));
    }

    #[test]
    fn gll_mode_indicator_sets_the_solution_type() {
        let mut app = app();

        app.update_from_gll(&gll(GLL_DIFFERENTIAL));

        assert_eq!(app.nav_data.solution_type, SolutionType::Differential);
    }

    #[test]
    fn valid_gll_keeps_a_richer_solution_type() {
        let mut app = app();

        app.update_from_gga(&gga(GGA));
        app.update_from_gll(&gll(GLL));

        assert_eq!(app.nav_data.solution_type, SolutionType::Sps3D);
        assert_eq!(app.nav_data.svs_used, 8);
    }

    #[test]
    fn invalid_gll_keeps_the_previous_solution() {
        let mut app = app();

        app.update_from_rmc(&rmc(RMC));
        app.update_from_gga(&gga(GGA));
        app.update_from_gll(&gll(INVALID_GLL));

        // An invalid GLL must not update the time or erase a richer solution.
        let latitude = app.nav_data.latitude.unwrap().degrees();
        let longitude = app.nav_data.longitude.unwrap().degrees();

        assert_eq!(app.nav_data.solution_type, SolutionType::Sps3D);
        assert_eq!(app.nav_data.svs_used, 8);
        assert!((latitude - 53.3613366667).abs() < 1e-9);
        assert!((longitude - -6.50562).abs() < 1e-9);
        assert_eq!(
            app.nav_data.altitude,
            Some(Height::MeanSeaLevel(f64::from(61.7_f32)))
        );

        let expected = NaiveDate::from_ymd_opt(2011, 5, 28)
            .unwrap()
            .and_hms_opt(9, 27, 50)
            .unwrap()
            .and_utc();
        assert_eq!(app.nav_data.time, Some(expected));
    }

    #[test]
    fn valid_gll_without_position_does_not_promote_the_solution() {
        let mut app = app();

        app.update_from_gll(&gll(VALID_GLL_WITHOUT_POSITION));

        assert_eq!(app.nav_data.solution_type, SolutionType::Invalid);
        assert_eq!(app.nav_data.latitude, None);
        assert_eq!(app.nav_data.longitude, None);
    }

    #[test]
    fn gns_nav_status_not_valid_invalidates_the_solution() {
        let mut app = app();

        app.update_from_gns(&gns(GNS_INVALID_STATUS));

        assert_eq!(app.nav_data.solution_type, SolutionType::Invalid);
    }

    #[test]
    fn gsv_parts_are_accumulated_and_deduplicated() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }

        let svids = app
            .sv_data
            .iter()
            .map(|sv| (sv.gnss, sv.svid))
            .collect::<Vec<_>>();
        let expected = [
            (Gnss::Gps, 2),
            (Gnss::Gps, 5),
            (Gnss::Gps, 9),
            (Gnss::Gps, 12),
            (Gnss::Gps, 17),
            (Gnss::Gps, 19),
            (Gnss::Gps, 23),
            (Gnss::Gps, 28),
            (Gnss::Gps, 31),
            (Gnss::Gps, 32),
        ];
        assert_eq!(svids, expected);

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.elevation, Some(45.0));
        assert_eq!(sv.azimuth, Some(120.0));
        assert_eq!(sv.signals().len(), 1);
        assert_eq!(sv.signals()[0].cn0, 45.0);
        assert!(!sv.signals()[0].is_used);

        // Repeating the cycle updates the existing satellites instead of duplicating them.
        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }
        assert_eq!(app.sv_data.len(), expected.len());
    }

    #[test]
    fn old_gsv_cycle_is_dropped() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }

        for part in [
            "$GPGSV,3,1,03,01,10,100,30*4A",
            "$GPGSV,3,2,03,02,20,200,31*4B",
            "$GPGSV,3,3,03,03,30,300,32*48",
        ] {
            app.update_from_gsv(&gsv(part));
        }

        let svids = app.sv_data.iter().map(|sv| sv.svid).collect::<Vec<_>>();
        assert_eq!(svids, [1, 2, 3]);
    }

    #[test]
    fn incomplete_gsv_cycle_does_not_mix_with_previous_data() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }

        // A cycle with a missing part is discarded instead of being combined with the previous
        // complete one, so the previous satellites remain visible.
        app.update_from_gsv(&gsv("$GPGSV,3,1,03,01,10,100,30*4A"));
        app.update_from_gsv(&gsv("$GPGSV,3,3,03,03,30,300,32*48"));

        let svids = app.sv_data.iter().map(|sv| sv.svid).collect::<Vec<_>>();
        assert_eq!(svids, [2, 5, 9, 12, 17, 19, 23, 28, 31, 32]);

        // Once the missing part arrives, the new cycle replaces the previous data as a whole.
        app.update_from_gsv(&gsv("$GPGSV,3,2,03,02,20,200,31*4B"));

        let svids = app.sv_data.iter().map(|sv| sv.svid).collect::<Vec<_>>();
        assert_eq!(svids, [1, 2, 3]);
    }

    #[test]
    fn gsv_parts_without_a_cycle_start_are_ignored() {
        let mut app = app();

        // This part cannot be attributed to any cycle because its first sentence was not seen.
        app.update_from_gsv(&gsv("$GPGSV,3,2,03,02,20,200,31*4B"));
        assert!(app.sv_data.is_empty());

        for part in [
            "$GPGSV,3,1,03,01,10,100,30*4A",
            "$GPGSV,3,2,03,02,20,200,31*4B",
            "$GPGSV,3,3,03,03,30,300,32*48",
        ] {
            app.update_from_gsv(&gsv(part));
        }

        let svids = app.sv_data.iter().map(|sv| sv.svid).collect::<Vec<_>>();
        assert_eq!(svids, [1, 2, 3]);
    }

    #[test]
    fn duplicated_satellite_keeps_the_newest_report() {
        let mut app = app();

        // PRN 02 appears in both parts of the cycle; the one from the later sentence wins.
        for part in [
            "$GPGSV,2,1,02,02,10,100,20,05,20,200,30*7E",
            "$GPGSV,2,2,02,02,40,400,50*4C",
        ] {
            app.update_from_gsv(&gsv(part));
        }

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.elevation, Some(40.0));
        assert_eq!(sv.signals()[0].cn0, 50.0);
        assert_eq!(app.sv_data.len(), 2);
    }

    #[test]
    fn satellites_with_the_same_svid_in_different_constellations_are_kept() {
        let mut app = app();

        app.update_from_gsv(&gsv("$GPGSV,1,1,01,02,20,200,30*49"));
        app.update_from_gsv(&gsv("$GLGSV,1,1,01,02,20,200,30*55"));

        let satellites = app
            .sv_data
            .iter()
            .map(|sv| (sv.gnss, sv.svid))
            .collect::<Vec<_>>();
        assert_eq!(satellites, [(Gnss::Gps, 2), (Gnss::Glonass, 2)]);
    }

    #[test]
    fn gsa_marks_the_satellites_used_in_the_solution() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }
        app.update_from_gsa(&gsa(GSA));

        let used = app
            .sv_data
            .iter()
            .filter(|sv| sv.signals()[0].is_used)
            .map(|sv| sv.svid)
            .collect::<Vec<_>>();
        assert_eq!(used, [2, 5, 9, 12, 17, 19, 23, 28]);

        // GSA only updates the used flag, so the C/N0 from GSV is preserved.
        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.signals()[0].cn0, 45.0);

        // A new GSA for the same constellation replaces the previous used set.
        app.update_from_gsa(&gsa("$GPGSA,A,3,02,,,,,,,,,,,,1.5,0.9,1.2*3E"));

        let used = app
            .sv_data
            .iter()
            .filter(|sv| sv.signals()[0].is_used)
            .map(|sv| sv.svid)
            .collect::<Vec<_>>();
        assert_eq!(used, [2]);
    }

    #[test]
    fn gsv_cycle_preserves_the_used_state_from_gsa() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }
        app.update_from_gsa(&gsa(GSA));

        // GSV reports the satellites again, but not whether they are used, so the state set by
        // the last GSA must survive the cycle.
        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }

        let used = app
            .sv_data
            .iter()
            .filter(|sv| sv.signals()[0].is_used)
            .map(|sv| sv.svid)
            .collect::<Vec<_>>();
        assert_eq!(used, [2, 5, 9, 12, 17, 19, 23, 28]);

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.signals()[0].cn0, 45.0);
    }

    #[test]
    fn gsv_cycle_without_snr_drops_the_signal() {
        let mut app = app();

        app.update_from_gsv(&gsv("$GPGSV,1,1,01,02,45,120,45*49"));
        app.update_from_gsa(&gsa("$GPGSA,A,3,02,,,,,,,,,,,,1.5,0.9,1.2*3E"));

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.signals()[0].cn0, 45.0);
        assert!(sv.signals()[0].is_used);

        // The satellite is still visible, but the receiver no longer reports a C/N0.
        app.update_from_gsv(&gsv("$GPGSV,1,1,01,02,45,120,*48"));

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.elevation, Some(45.0));
        assert_eq!(sv.azimuth, Some(120.0));
        assert!(sv.signals().is_empty());

        // GSA cannot add a signal while it is not tracking.
        app.update_from_gsa(&gsa("$GPGSA,A,3,02,,,,,,,,,,,,1.5,0.9,1.2*3E"));

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert!(sv.signals().is_empty());
    }

    #[test]
    fn gsv_zero_snr_drops_the_signal() {
        let mut app = app();

        app.update_from_gsv(&gsv("$GPGSV,1,1,01,02,45,120,45*49"));
        app.update_from_gsa(&gsa("$GPGSA,A,3,02,,,,,,,,,,,,1.5,0.9,1.2*3E"));

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.signals()[0].cn0, 45.0);
        assert!(sv.signals()[0].is_used);

        // A zero SNR is NMEA's way of reporting a visible but untracked signal.
        app.update_from_gsv(&gsv("$GPGSV,1,1,01,02,45,120,00*48"));

        let sv = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert_eq!(sv.elevation, Some(45.0));
        assert!(sv.signals().is_empty());
    }

    #[test]
    fn satellites_new_in_a_gsv_cycle_start_unused() {
        let mut app = app();

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }
        app.update_from_gsa(&gsa(GSA));

        // This cycle adds PRN 15, which the last GSA did not report.
        app.update_from_gsv(&gsv("$GPGSV,1,1,02,02,45,120,45,15,35,150,25*7B"));

        let known = app.sv_data.iter().find(|sv| sv.svid == 2).unwrap();
        assert!(known.signals()[0].is_used);

        let new = app.sv_data.iter().find(|sv| sv.svid == 15).unwrap();
        assert!(!new.signals()[0].is_used);

        // Satellites of the constellation that the cycle no longer reports are removed.
        assert_eq!(app.sv_data.len(), 2);
    }

    #[test]
    fn gsa_before_gsv_does_not_mark_new_satellites_used() {
        let mut app = app();

        app.update_from_gsa(&gsa(GSA));

        for part in GSV_CYCLE {
            app.update_from_gsv(&gsv(part));
        }

        assert!(app.sv_data.iter().all(|sv| !sv.signals()[0].is_used));
    }

    struct TimeoutReader;

    impl io::Read for TimeoutReader {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::WouldBlock, "timeout"))
        }
    }

    impl io::BufRead for TimeoutReader {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            Err(io::Error::new(io::ErrorKind::WouldBlock, "timeout"))
        }

        fn consume(&mut self, _amt: usize) {}
    }

    #[test]
    fn read_timeouts_are_retryable() {
        assert!(is_read_timeout(&io::Error::from(io::ErrorKind::TimedOut)));
        assert!(is_read_timeout(&io::Error::from(io::ErrorKind::WouldBlock)));
        assert!(!is_read_timeout(&io::Error::from(
            io::ErrorKind::UnexpectedEof
        )));
    }

    fn time(hour: u32, minute: u32, second: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(hour, minute, second).unwrap()
    }

    #[test]
    fn replay_starts_without_delay() {
        let mut throttle = ReplayThrottle::new(1.0);

        assert_eq!(throttle.delta_time(Some(time(12, 0, 0))), None);
    }

    #[test]
    fn replay_does_not_delay_sentences_of_the_same_epoch() {
        let mut throttle = ReplayThrottle::new(1.0);
        throttle.delta_time(Some(time(12, 0, 0)));

        assert_eq!(throttle.delta_time(Some(time(12, 0, 0))), None);
    }

    #[test]
    fn replay_waits_the_timestamp_delta_between_epochs() {
        let mut throttle = ReplayThrottle::new(1.0);
        throttle.delta_time(Some(time(12, 0, 0)));

        assert_eq!(
            throttle.delta_time(Some(time(12, 0, 1))),
            Some(Duration::from_secs(1))
        );
    }

    #[test]
    fn replay_ignores_missing_and_backward_timestamps() {
        let mut throttle = ReplayThrottle::new(1.0);
        throttle.delta_time(Some(time(12, 0, 0)));

        assert_eq!(throttle.delta_time(None), None);
        assert_eq!(throttle.delta_time(Some(time(11, 0, 0))), None);
        assert_eq!(
            throttle.delta_time(Some(time(11, 0, 1))),
            Some(Duration::from_secs(1))
        );
    }

    #[test]
    fn replay_handles_midnight_rollover() {
        let mut throttle = ReplayThrottle::new(1.0);
        throttle.delta_time(Some(time(23, 59, 59)));

        assert_eq!(
            throttle.delta_time(Some(time(0, 0, 0))),
            Some(Duration::from_secs(1))
        );
    }

    #[test]
    fn handler_exits_after_shutdown_when_reader_times_out() {
        let (sender, _receiver) = mpsc::channel();
        let actor = EventThread::new(sender);
        let running = Arc::new(AtomicBool::new(true));
        let worker_running = Arc::clone(&running);

        let handle =
            thread::spawn(move || run_nmea_handler(actor, worker_running, TimeoutReader, None));

        thread::sleep(Duration::from_millis(50));
        running.store(false, Ordering::Relaxed);

        let result = handle.join().expect("worker thread panicked");
        assert!(result.is_ok());
    }

    #[test]
    fn handler_accepts_lf_and_crlf_line_endings() {
        let input = format!("{GGA}\n{RMC}\r\n");
        let (sender, receiver) = mpsc::channel();
        let actor = EventThread::new(sender);
        let running = Arc::new(AtomicBool::new(true));

        run_nmea_handler(actor, running, io::Cursor::new(input), None).unwrap();

        let raw_sentences = receiver
            .try_iter()
            .filter_map(|event| match event {
                Event::App(AppEvent::RawNmeaSentence(log)) => Some(log.sentence),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(raw_sentences, [GGA, RMC]);
    }

    #[test]
    fn handler_replays_sentences_with_a_throttle() {
        let later_gga = "$GPGGA,092751.000,5321.6802,N,00630.3372,W,1,8,1.03,61.7,M,55.2,M,,*77";
        let input = format!("{GGA}\n{RMC}\n{later_gga}\n");
        let (sender, receiver) = mpsc::channel();
        let actor = EventThread::new(sender);
        let running = Arc::new(AtomicBool::new(true));

        run_nmea_handler(
            actor,
            running,
            io::Cursor::new(input),
            Some(ReplayThrottle::new(1000.0)),
        )
        .unwrap();

        let raw_sentences = receiver
            .try_iter()
            .filter_map(|event| match event {
                Event::App(AppEvent::RawNmeaSentence(log)) => Some(log.sentence),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(raw_sentences, [GGA, RMC, later_gga]);
    }

    #[test]
    fn demo_file_exercises_all_satellite_states() {
        let mut app = app();

        for sentence in DEMO.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let parsed = nmea::parse_str(sentence)
                .unwrap_or_else(|error| panic!("invalid demo sentence {sentence}: {error}"));

            match parsed {
                ParseResult::GGA(data) => app.update_from_gga(&data),
                ParseResult::RMC(data) => app.update_from_rmc(&data),
                ParseResult::GSA(data) => app.update_from_gsa(&data),
                ParseResult::GSV(data) => app.update_from_gsv(&data),
                _ => {}
            }
        }

        for gnss in [Gnss::Gps, Gnss::Glonass, Gnss::Galileo, Gnss::Beidou] {
            assert!(
                app.sv_data.iter().any(|sv| sv.gnss == gnss),
                "demo is missing {gnss:?} satellites"
            );
        }

        assert!(
            app.sv_data.iter().any(|sv| sv.signals().is_empty()),
            "demo is missing a visible satellite"
        );
        assert!(
            app.sv_data.iter().any(|sv| {
                !sv.signals().is_empty() && sv.signals().iter().all(|signal| !signal.is_used)
            }),
            "demo is missing a tracked but unused satellite"
        );
        assert!(
            app.sv_data
                .iter()
                .any(|sv| sv.signals().iter().any(|signal| signal.is_used)),
            "demo is missing a used satellite"
        );
    }
}
