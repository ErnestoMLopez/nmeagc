pub mod position_plot;

use std::ops::Range;

use ratatui::style::Color;
use ratatui::symbols::Marker;
use strum::EnumIter;

use crate::gnss::{NavigationHistorySample, SolutionType};

/// Owned, contiguous points for one plot series and the runs into which they are split.
#[derive(Debug, Default)]
struct SeriesData {
    points: Vec<(f64, f64)>,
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
}

impl SeriesData {
    /// Maps navigation history samples into data points for a [´Series´], splitting runs on
    /// solution-status changes, gaps larger than `max_gap`, and missing or non-finite values.
    ///
    /// This allows to construct various plots based on different information from the same
    /// navigation history.
    pub fn from_samples(
        samples: &[NavigationHistorySample],
        mapper: impl Fn(&NavigationHistorySample) -> Option<(f64, f64)>,
        max_gap: Option<f64>,
    ) -> Self {
        let mut points = Vec::with_capacity(samples.len());
        let mut runs = Vec::new();
        let mut run_start = 0;
        let mut run_status: Option<SolutionStatus> = None;
        let mut previous_elapsed: Option<f64> = None;

        for sample in samples {
            let Some((x, y)) = mapper(sample).filter(|&(x, y)| x.is_finite() && y.is_finite())
            else {
                if let Some(status) = run_status.take() {
                    runs.push(RunSpan {
                        status,
                        range: run_start..points.len(),
                    });
                }

                previous_elapsed = None;
                continue;
            };

            let status = SolutionStatus::from(sample.solution_type);
            let gap_exceeded = max_gap
                .zip(previous_elapsed)
                .is_some_and(|(max_gap, previous)| sample.elapsed - previous > max_gap);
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
            previous_elapsed = Some(sample.elapsed);
        }

        if let Some(status) = run_status {
            runs.push(RunSpan {
                status,
                range: run_start..points.len(),
            });
        }

        Self { points, runs }
    }

    /// Returns each run as a slice over this series' points.
    fn runs(&self) -> impl Iterator<Item = SeriesRun<'_>> {
        self.runs.iter().map(|run| SeriesRun {
            status: run.status,
            points: &self.points[run.range.clone()],
        })
    }

    fn points(&self) -> &[(f64, f64)] {
        &self.points
    }
}

/// Broad solution status used to style plot runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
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
            SolutionStatus::Propagated => Self::DarkGray,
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
            SolutionStatus::Manual => Self::Custom('o'),
            SolutionStatus::Invalid => Self::Custom('x'),
        }
    }
}

/// Returns the largest elapsed-time interval that should still be connected by a line.
fn gap_threshold(samples: &[NavigationHistorySample], factor: f64) -> Option<f64> {
    samples
        .windows(2)
        .map(|pair| pair[1].elapsed - pair[0].elapsed)
        .filter(|interval| interval.is_finite() && *interval > 0.0)
        .reduce(f64::min)
        .map(|interval| interval * factor)
}

#[cfg(test)]
mod tests {
    use strum::IntoEnumIterator;

    use super::*;

    fn sample(
        elapsed: f64,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> NavigationHistorySample {
        NavigationHistorySample {
            elapsed,
            latitude,
            longitude,
            altitude,
            solution_type,
        }
    }

    fn data_with_statuses(statuses: &[SolutionType], max_gap: Option<f64>) -> SeriesData {
        let samples: Vec<_> = statuses
            .iter()
            .enumerate()
            .map(|(index, &solution_type)| {
                let elapsed = index as f64;
                sample(elapsed, elapsed, -elapsed, Some(elapsed), solution_type)
            })
            .collect();

        SeriesData::from_samples(
            &samples,
            |sample| Some((sample.elapsed, sample.latitude)),
            max_gap,
        )
    }

    #[test]
    fn runs_are_slices_over_the_series_points() {
        let data = data_with_statuses(
            &[
                SolutionType::Sps3D,
                SolutionType::Sps3D,
                SolutionType::RtkFixed,
            ],
            None,
        );
        let runs: Vec<_> = data.runs().collect();

        assert_eq!(data.points(), &[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].status, SolutionStatus::Sps);
        assert_eq!(runs[0].points, &[(0.0, 0.0), (1.0, 1.0)]);
        assert_eq!(runs[1].status, SolutionStatus::Rtk);
        assert_eq!(runs[1].points, &[(2.0, 2.0)]);
    }

    #[test]
    fn runs_split_on_large_gaps() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(1.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, Some(2.0), SolutionType::Sps3D),
            sample(5.0, 3.0, 0.0, Some(3.0), SolutionType::Sps3D),
            sample(6.0, 4.0, 0.0, Some(4.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(
            &samples,
            |sample| Some((sample.elapsed, sample.latitude)),
            gap_threshold(&samples, 1.5),
        );

        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn runs_split_on_status_changes() {
        let data = data_with_statuses(
            &[
                SolutionType::Sps3D,
                SolutionType::Sps3D,
                SolutionType::RtkFixed,
                SolutionType::RtkFixed,
            ],
            None,
        );

        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn missing_values_break_the_run() {
        let samples = [
            sample(0.0, 1.0, 0.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 2.0, 0.0, None, SolutionType::Sps3D),
            sample(2.0, 3.0, 0.0, Some(30.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(
            &samples,
            |sample| sample.altitude.map(|altitude| (sample.elapsed, altitude)),
            None,
        );

        assert_eq!(data.points(), &[(0.0, 10.0), (2.0, 30.0)]);
        assert_eq!(data.runs().count(), 2);
    }

    #[test]
    fn non_finite_values_are_filtered_and_break_the_run() {
        let samples = [
            sample(0.0, f64::NAN, 0.0, None, SolutionType::Sps3D),
            sample(1.0, 53.0, 0.0, None, SolutionType::Sps3D),
            sample(f64::INFINITY, 53.1, 0.0, None, SolutionType::Sps3D),
            sample(2.0, f64::NEG_INFINITY, 0.0, None, SolutionType::Sps3D),
            sample(3.0, 54.0, 0.0, None, SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(
            &samples,
            |sample| Some((sample.elapsed, sample.latitude)),
            None,
        );

        assert_eq!(data.points(), &[(1.0, 53.0), (3.0, 54.0)]);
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
