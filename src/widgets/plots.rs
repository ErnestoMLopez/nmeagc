pub mod groundtrack_plot;
pub mod position_plot;
pub mod satellite;
pub mod scatter_plot;
pub mod skyplot;

use std::ops::Range;

use ratatui::style::Color;
use ratatui::symbols::Marker;
use strum::EnumIter;

use crate::gnss::SolutionType;
use crate::gnss::history::{NavigationHistoryEntry, NavigationHistorySamples};

/// Maximum multiple of the nominal sample spacing that is still connected by a line.
const GAP_FACTOR: f64 = 1.5;

/// Maximum number of samples passed to a plot series after decimation.
const MAX_SERIES_SAMPLES: usize = 1024;

/// Owned, contiguous points for one plot series and the runs into which they are split.
#[derive(Debug, Default)]
struct SeriesData {
    points: Vec<(f64, f64)>,
    elapsed: Vec<f64>,
    runs: Vec<RunSpan>,
}

#[derive(Debug)]
struct RunSpan {
    status: SolutionStatus,
    range: Range<usize>,
}

#[derive(Debug)]
struct SeriesRun<'a> {
    status: SolutionStatus,
    points: &'a [(f64, f64)],
    elapsed: &'a [f64],
}

impl SeriesData {
    /// Maps navigation history samples into data points for a [`Series`], splitting runs on
    /// solution-status changes, time gaps larger than the nominal sample spacing, and missing
    /// values.
    ///
    /// This allows to construct various plots based on different information from the same
    /// navigation history.
    #[cfg(test)]
    pub fn from_samples(
        samples: &[NavigationHistoryEntry],
        mapper: impl Fn(&NavigationHistoryEntry) -> Option<(f64, f64)>,
    ) -> Self {
        use crate::gnss::history::NavigationHistoryIter;

        Self::from_samples_iter(NavigationHistoryIter::from(samples), mapper)
    }

    /// Maps an iterator over navigation history entries into data points for a [`Series`].
    ///
    /// The gap threshold is derived from the raw samples and the iterator's decimation stride so
    /// that decimation does not introduce false gaps.
    pub fn from_samples_iter<'a>(
        samples: impl NavigationHistorySamples<'a>,
        mapper: impl Fn(&NavigationHistoryEntry) -> Option<(f64, f64)>,
    ) -> Self {
        let nominal_interval = samples.min_interval(|sample| mapper(sample).is_some());
        let max_gap = Self::max_gap(nominal_interval, samples.stride());
        let capacity = samples.size_hint().0;
        let mut points = Vec::with_capacity(capacity);
        let mut elapsed = Vec::with_capacity(capacity);
        let mut runs = Vec::new();
        let mut run_start = 0;
        let mut run_status: Option<SolutionStatus> = None;
        let mut previous_elapsed: Option<f64> = None;

        // Now that we have the maximum gap determined for the desired series, we construct the
        // definitive data for it, saving the ranges of each run so the consumer of the data can
        // proccess them separately but accessing to the same contiguous dataset
        for sample in samples {
            let Some((x, y)) = mapper(sample) else {
                if let Some(status) = run_status.take() {
                    runs.push(RunSpan {
                        status,
                        range: run_start..points.len(),
                    });
                }

                previous_elapsed = None;
                continue;
            };

            let status = SolutionStatus::from(sample.solution_type());
            let gap_exceeded = max_gap
                .zip(previous_elapsed)
                .is_some_and(|(max_gap, previous)| sample.elapsed() - previous > max_gap);
            let starts_new_run =
                run_status != Some(status) || previous_elapsed.is_none() || gap_exceeded;

            if starts_new_run {
                if let Some(previous_status) = run_status {
                    runs.push(RunSpan {
                        status: previous_status,
                        range: run_start..points.len(),
                    });
                }

                run_status = Some(status);
                run_start = points.len();
            }

            points.push((x, y));
            elapsed.push(sample.elapsed());
            previous_elapsed = Some(sample.elapsed());
        }

        if let Some(status) = run_status {
            runs.push(RunSpan {
                status,
                range: run_start..points.len(),
            });
        }

        Self {
            points,
            elapsed,
            runs,
        }
    }

    /// Scale the X coordinate of the [`SeriesData`] points
    pub fn scale_x(&mut self, scale: f64) {
        for (x, _) in &mut self.points {
            *x *= scale;
        }
    }

    /// Scale the Y coordinate of the [`SeriesData`] points
    pub fn scale_y(&mut self, scale: f64) {
        for (_, y) in &mut self.points {
            *y *= scale;
        }
    }

    /// Returns each run as a slice over this series' points.
    fn runs(&self) -> impl Iterator<Item = SeriesRun<'_>> {
        self.runs.iter().map(|run| SeriesRun {
            status: run.status,
            points: &self.points[run.range.clone()],
            elapsed: &self.elapsed[run.range.clone()],
        })
    }

    fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// Returns the oldest and newest elapsed times among the kept points.
    fn elapsed_range(&self) -> Option<(f64, f64)> {
        let mut elapsed = self.elapsed.iter().copied();
        let first = elapsed.next()?;

        Some(elapsed.fold((first, first), |(oldest, newest), elapsed| {
            (oldest.min(elapsed), newest.max(elapsed))
        }))
    }

    /// Returns the maximum elapsed-time gap that is still connected for the given stride.
    ///
    /// The threshold is the nominal raw spacing scaled by the decimation stride, plus the usual
    /// tolerance for one raw sample.
    fn max_gap(nominal_interval: Option<f64>, stride: usize) -> Option<f64> {
        nominal_interval.map(|interval| interval * (stride as f64 - 1.0 + GAP_FACTOR))
    }
}

/// Broad solution status used to style plot runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, Hash)]
enum SolutionStatus {
    Sps,
    Rtk,
    Filtered,
    Propagated,
    Manual,
    Invalid,
}

impl SolutionStatus {
    const fn label(self) -> &'static str {
        match self {
            Self::Sps => "SPS",
            Self::Rtk => "RTK",
            Self::Filtered => "Filtered",
            Self::Propagated => "Propagated",
            Self::Manual => "Manual",
            Self::Invalid => "Invalid",
        }
    }

    const fn glyph(self) -> &'static str {
        match self {
            Self::Sps | Self::Rtk | Self::Filtered => "⣿",
            Self::Propagated => "•",
            Self::Manual => "■",
            Self::Invalid => "x",
        }
    }
}

impl From<SolutionType> for SolutionStatus {
    fn from(solution_type: SolutionType) -> Self {
        match solution_type {
            SolutionType::Invalid => Self::Invalid,
            SolutionType::Sps2D => Self::Sps,
            SolutionType::Sps3D => Self::Sps,
            SolutionType::Pps => Self::Filtered,
            SolutionType::RtkFixed => Self::Rtk,
            SolutionType::RtkFloat => Self::Rtk,
            SolutionType::Differential => Self::Rtk,
            SolutionType::Extrapolated => Self::Propagated,
            SolutionType::Manual => Self::Manual,
            SolutionType::Simulated => Self::Sps,
        }
    }
}

impl From<SolutionStatus> for Color {
    fn from(solution_status: SolutionStatus) -> Self {
        match solution_status {
            SolutionStatus::Sps => Self::White,
            SolutionStatus::Rtk => Self::LightGreen,
            SolutionStatus::Filtered => Self::Cyan,
            SolutionStatus::Propagated => Self::Yellow,
            SolutionStatus::Manual => Self::Magenta,
            SolutionStatus::Invalid => Self::Red,
        }
    }
}

impl From<SolutionStatus> for Marker {
    fn from(solution_status: SolutionStatus) -> Self {
        match solution_status {
            SolutionStatus::Sps => Self::Braille,
            SolutionStatus::Rtk => Self::Braille,
            SolutionStatus::Filtered => Self::Braille,
            SolutionStatus::Propagated => Self::Dot,
            SolutionStatus::Manual => Self::Custom('■'),
            SolutionStatus::Invalid => Self::Custom('x'),
        }
    }
}

/// Rectangular bounds of a plot viewport in data coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotBounds {
    /// Left edge.
    pub x_min: f64,
    /// Right edge.
    pub x_max: f64,
    /// Bottom edge.
    pub y_min: f64,
    /// Top edge.
    pub y_max: f64,
}

impl PlotBounds {
    /// Creates bounds from explicit minimum and maximum coordinates.
    pub const fn new(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Self {
        Self {
            x_min,
            x_max,
            y_min,
            y_max,
        }
    }

    /// Returns full-world longitude and latitude bounds.
    pub const fn world() -> Self {
        Self::new(-180.0, 180.0, -90.0, 90.0)
    }

    /// Builds tight bounds containing all points, or `None` when there are no points.
    fn from_points(points: &[(f64, f64)]) -> Option<Self> {
        let (&(x, y), rest) = points.split_first()?;
        let mut bounds = Self::new(x, x, y, y);

        for &(x, y) in rest {
            bounds.x_min = bounds.x_min.min(x);
            bounds.x_max = bounds.x_max.max(x);
            bounds.y_min = bounds.y_min.min(y);
            bounds.y_max = bounds.y_max.max(y);
        }

        Some(bounds)
    }

    /// Pads the y range so that a constant or single-valued series remains visible.
    fn y_bounds(self, min_y_pad: f64) -> [f64; 2] {
        let y_pad = ((self.y_max - self.y_min) * 0.05).max(min_y_pad);
        [self.y_min - y_pad, self.y_max + y_pad]
    }
}

/// View behaviour for the time span of a plot data series
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum PlotAnchor {
    /// Last sample is always the newest
    #[default]
    Follow,
    /// Last sample is fixed at this elapsed time (seconds)
    At(f64),
}

/// Unit used to display a linear axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LengthUnit {
    Meters,
    Kilometers,
}

impl LengthUnit {
    /// Selects kilometers or meters based on the maximum extent to provide a better label
    /// display.
    fn from_max_meters(max_meters: f64) -> Self {
        if max_meters > 1000.0 {
            Self::Kilometers
        } else {
            Self::Meters
        }
    }

    fn title(self, axis: &str) -> String {
        let suffix = match self {
            Self::Meters => "m",
            Self::Kilometers => "km",
        };

        format!("{axis} [{suffix}]")
    }

    fn decimals(self) -> usize {
        1
    }

    /// Number of display units covered by one meter.
    fn scale(self) -> f64 {
        match self {
            Self::Meters => 1.0,
            Self::Kilometers => 1.0 / 1000.0,
        }
    }
}

/// Unit used to display a time axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
}

impl TimeUnit {
    /// Selects days, hours, minutes or seconds as the time unit based on the maximum seconds count
    /// to provide a better label display.
    fn from_max_seconds(max_seconds: f64) -> Self {
        if max_seconds > 86_400.0 {
            Self::Days
        } else if max_seconds > 3600.0 {
            Self::Hours
        } else if max_seconds > 60.0 {
            Self::Minutes
        } else {
            Self::Seconds
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Seconds => "Time [s]",
            Self::Minutes => "Time [m]",
            Self::Hours => "Time [h]",
            Self::Days => "Time [d]",
        }
    }

    /// Number of decimals needed to keep the axis labels distinct for the given range.
    fn decimals(self, x_min: f64, x_max: f64) -> usize {
        let step = (x_max - x_min) / 2.0;

        (-step.log10()).ceil().clamp(0.0, 4.0) as usize
    }

    /// Number of display units covered by one second.
    fn scale(self) -> f64 {
        match self {
            Self::Seconds => 1.0,
            Self::Minutes => 1.0 / 60.0,
            Self::Hours => 1.0 / 3600.0,
            Self::Days => 1.0 / 86_400.0,
        }
    }
}

/// Formats a time span in seconds with the largest practical units.
fn format_span(span_seconds: f64) -> String {
    if span_seconds >= 3600.0 {
        let hours = span_seconds.div_euclid(3600.0) as i32;
        let seconds = span_seconds.rem_euclid(3600.0) as i32;
        if seconds >= 60 {
            let minutes = seconds / 60;
            let seconds = seconds % 60;
            format!("{} h {} m {} s", hours, minutes, seconds)
        } else if seconds > 0 {
            format!("{} h {} s", hours, seconds)
        } else {
            format!("{} h", hours)
        }
    } else if span_seconds >= 60.0 {
        let minutes = span_seconds.div_euclid(60.0) as i32;
        let seconds = span_seconds.rem_euclid(60.0) as i32;
        if seconds > 0 {
            format!("{} m {} s", minutes, seconds)
        } else {
            format!("{} m", minutes)
        }
    } else {
        let seconds = span_seconds as i32;
        format!("{} s", seconds)
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use strum::IntoEnumIterator;

    use super::*;
    use crate::gnss::history::NavigationHistoryIter;

    fn sample(
        elapsed: f64,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> NavigationHistoryEntry {
        NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            latitude,
            longitude,
            altitude,
            solution_type,
        )
        .with_elapsed(elapsed)
    }

    fn data_with_statuses(statuses: &[SolutionType]) -> SeriesData {
        let samples: Vec<_> = statuses
            .iter()
            .enumerate()
            .map(|(index, &solution_type)| {
                let elapsed = index as f64;
                sample(elapsed, elapsed, -elapsed, Some(elapsed), solution_type)
            })
            .collect();

        SeriesData::from_samples(&samples, |sample| {
            Some((sample.elapsed(), sample.latitude()))
        })
    }

    #[test]
    fn iterator_construction_matches_slice_construction() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, Some(20.0), SolutionType::RtkFixed),
        ];
        let mapper = |sample: &NavigationHistoryEntry| Some((sample.elapsed(), sample.latitude()));
        let by_slice = SeriesData::from_samples(&samples, mapper);
        let by_iter =
            SeriesData::from_samples_iter(NavigationHistoryIter::from(samples.as_slice()), mapper);

        assert_eq!(by_slice.points(), by_iter.points());
        assert_eq!(by_slice.elapsed, by_iter.elapsed);
        assert_eq!(by_slice.runs().count(), by_iter.runs().count());
    }

    #[test]
    fn decimated_series_do_not_split_on_selected_spacing() {
        let samples: Vec<_> = (0..3000)
            .map(|index| {
                let elapsed = index as f64;
                sample(elapsed, elapsed, 0.0, Some(0.0), SolutionType::Sps3D)
            })
            .collect();
        let decimated = NavigationHistoryIter::from(samples.as_slice()).decimate(100);
        let mapper = |sample: &NavigationHistoryEntry| Some((sample.elapsed(), sample.latitude()));
        let data = SeriesData::from_samples_iter(decimated, mapper);

        assert!(data.points().len() <= 100);
        assert_eq!(data.runs().count(), 1);
    }

    #[test]
    fn decimated_series_still_split_on_raw_time_gaps() {
        let samples: Vec<_> = (0..3000)
            .map(|index| {
                let elapsed = index as f64 + if index >= 1500 { 500.0 } else { 0.0 };
                sample(elapsed, index as f64, 0.0, Some(0.0), SolutionType::Sps3D)
            })
            .collect();
        let decimated = NavigationHistoryIter::from(samples.as_slice()).decimate(100);
        let mapper = |sample: &NavigationHistoryEntry| Some((sample.elapsed(), sample.latitude()));
        let data = SeriesData::from_samples_iter(decimated, mapper);

        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn decimated_series_respect_missing_values() {
        let samples: Vec<_> = (0..3000)
            .map(|index| {
                let elapsed = index as f64;
                let altitude = (index != 1500).then_some(index as f64);
                sample(elapsed, elapsed, 0.0, altitude, SolutionType::Sps3D)
            })
            .collect();
        let decimated = NavigationHistoryIter::from(samples.as_slice()).decimate(100);
        let data = SeriesData::from_samples_iter(decimated, |sample| {
            sample
                .altitude()
                .map(|altitude| (sample.elapsed(), altitude))
        });

        assert!(data.points().len() <= 100);
        assert_eq!(data.runs().count(), 1);
    }

    #[test]
    fn runs_are_slices_over_the_series_points() {
        let data = data_with_statuses(&[
            SolutionType::Sps3D,
            SolutionType::Sps3D,
            SolutionType::RtkFixed,
        ]);
        let runs: Vec<_> = data.runs().collect();

        assert_eq!(data.points(), &[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].status, SolutionStatus::Sps);
        assert_eq!(runs[0].points, &[(0.0, 0.0), (1.0, 1.0)]);
        assert_eq!(runs[0].elapsed, &[0.0, 1.0]);
        assert_eq!(runs[1].status, SolutionStatus::Rtk);
        assert_eq!(runs[1].points, &[(2.0, 2.0)]);
        assert_eq!(runs[1].elapsed, &[2.0]);
    }

    #[test]
    fn elapsed_range_spans_the_kept_points() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, None, SolutionType::Sps3D),
            sample(3.0, 3.0, 0.0, Some(30.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(&samples, |sample| {
            sample
                .altitude()
                .map(|altitude| (sample.elapsed(), altitude))
        });
        let runs: Vec<_> = data.runs().collect();

        assert_eq!(data.elapsed_range(), Some((0.0, 3.0)));
        assert_eq!(runs[0].elapsed, &[0.0]);
        assert_eq!(runs[1].elapsed, &[3.0]);
    }

    #[test]
    fn runs_split_on_large_gaps() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(1.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, Some(2.0), SolutionType::Sps3D),
            sample(5.0, 3.0, 0.0, Some(3.0), SolutionType::Sps3D),
            sample(6.0, 4.0, 0.0, Some(4.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(&samples, |sample| {
            Some((sample.elapsed(), sample.latitude()))
        });

        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn runs_split_on_status_changes() {
        let data = data_with_statuses(&[
            SolutionType::Sps3D,
            SolutionType::Sps3D,
            SolutionType::RtkFixed,
            SolutionType::RtkFixed,
        ]);

        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn missing_values_break_the_run() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, None, SolutionType::Sps3D),
            sample(2.0, 3.0, 0.0, Some(30.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(&samples, |sample| {
            sample
                .altitude()
                .map(|altitude| (sample.elapsed(), altitude))
        });

        assert_eq!(data.points(), &[(0.0, 10.0), (2.0, 30.0)]);
        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn samples_without_points_do_not_shrink_the_gap_threshold() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(10.0), SolutionType::Sps3D),
            sample(0.1, 2.0, 0.0, None, SolutionType::Sps3D),
            sample(1.0, 3.0, 0.0, Some(11.0), SolutionType::Sps3D),
            sample(2.0, 4.0, 0.0, Some(12.0), SolutionType::Sps3D),
            sample(3.0, 5.0, 0.0, Some(13.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(&samples, |sample| {
            sample
                .altitude()
                .map(|altitude| (sample.elapsed(), altitude))
        });

        // The missing sample at 0.1 s forces a single break. The remaining one-second spacing
        // must stay connected instead of being split by a threshold derived from every sample.
        assert_eq!(data.points().len(), 4);
        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn gaps_are_measured_in_time_not_in_mapped_coordinates() {
        let samples = [
            sample(0.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 5.0, 0.0, Some(0.0), SolutionType::Sps3D),
            sample(5.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
            sample(6.0, 5.0, 0.0, Some(0.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(&samples, |sample| {
            Some((sample.latitude(), sample.longitude()))
        });

        // The mapped coordinate revisits the same values, so its spacing alone would hide the time
        // gap between 1 s and 5 s.
        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn solution_statuses_have_distinct_colors() {
        let colors: Vec<Color> = SolutionStatus::iter().map(Color::from).collect();

        for (index, color) in colors.iter().enumerate() {
            assert!(!colors[index + 1..].contains(color));
        }
    }

    #[test]
    fn solution_statuses_map_to_solution_kind_markers() {
        assert_eq!(Marker::from(SolutionStatus::Sps), Marker::Braille);
        assert_eq!(Marker::from(SolutionStatus::Rtk), Marker::Braille);
        assert_eq!(Marker::from(SolutionStatus::Filtered), Marker::Braille);
        assert_eq!(Marker::from(SolutionStatus::Propagated), Marker::Dot);
        assert_eq!(Marker::from(SolutionStatus::Manual), Marker::Custom('■'));
        assert_eq!(Marker::from(SolutionStatus::Invalid), Marker::Custom('x'));
    }

    #[test]
    fn solution_types_are_grouped_into_solution_statuses() {
        assert_eq!(
            SolutionStatus::from(SolutionType::Sps2D),
            SolutionStatus::Sps
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Sps3D),
            SolutionStatus::Sps
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Simulated),
            SolutionStatus::Sps
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::RtkFixed),
            SolutionStatus::Rtk
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::RtkFloat),
            SolutionStatus::Rtk
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Differential),
            SolutionStatus::Rtk
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Pps),
            SolutionStatus::Filtered
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Extrapolated),
            SolutionStatus::Propagated
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Manual),
            SolutionStatus::Manual
        );
        assert_eq!(
            SolutionStatus::from(SolutionType::Invalid),
            SolutionStatus::Invalid
        );
    }
}
