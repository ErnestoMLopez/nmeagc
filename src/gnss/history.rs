use std::iter::FusedIterator;
use std::rc::Rc;
use std::slice;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use circular_buffer::{FixedCircularBuffer, Iter as CircularBufferIter};

use super::SolutionType;

/// A buffer for a condensed history of navigation solutions
pub struct NavigationHistory<const N: usize> {
    /// Navigation history entries ordered from oldest to newest.
    entries: Box<FixedCircularBuffer<NavigationHistoryEntry, N>>,
    /// Minimum time between recorded entries.
    min_interval: TimeDelta,
}

impl<const N: usize> NavigationHistory<N> {
    /// Constructs a new instance of [`NavigationHistory`] with the given minimum interval between
    /// entries.
    pub fn new(min_interval: Duration) -> Self {
        Self {
            entries: FixedCircularBuffer::<NavigationHistoryEntry, N>::boxed(),
            min_interval: TimeDelta::from_std(min_interval).unwrap_or(TimeDelta::seconds(1)),
        }
    }

    /// Adds a new navigation solution to the history if it is at least the configured minimum
    /// interval after the last recorded entry.
    ///
    /// Entries with non-finite values or out-of-range coordinates are discarded.
    pub fn add_entry(&mut self, mut entry: NavigationHistoryEntry) {
        if !entry.is_valid() {
            return;
        }

        let delta = self
            .entries
            .back()
            .map(|last| entry.time.signed_duration_since(last.time));

        if delta.is_some_and(|delta| delta < self.min_interval) {
            return;
        }

        let elapsed = self.entries.back().map_or(0.0, |last| last.elapsed)
            + delta.map_or(0.0, |delta| delta.num_milliseconds() as f64 / 1_000.0);

        entry.elapsed = elapsed;

        self.entries.push_back(entry);
    }

    /// Returns the elapsed time of the oldest recorded entry.
    pub fn oldest_elapsed(&self) -> Option<f64> {
        self.entries.front().map(|entry| entry.elapsed)
    }

    /// Returns the elapsed time of the newest recorded entry.
    pub fn latest_elapsed(&self) -> Option<f64> {
        self.entries.back().map(|entry| entry.elapsed)
    }

    /// Returns an iterator over the entries in the most recent time span, including one entry at
    /// or before the start of the span.
    pub fn recent(&self, span: Duration) -> NavigationHistoryIter<'_> {
        self.window(span, self.latest_elapsed().unwrap_or_default())
    }

    /// Returns the entries in the time span ending at `end`, including one entry at or before the
    /// start of the span. `end` is clamped to the latest recorded entry.
    pub fn window(&self, span: Duration, end: f64) -> NavigationHistoryIter<'_> {
        let empty = || NavigationHistoryIter::from(self.entries.range(0..0));

        let (Some(oldest), Some(latest)) = (self.oldest_elapsed(), self.latest_elapsed()) else {
            return empty();
        };

        let end = end.min(latest);
        if end < oldest {
            return empty();
        }

        let start = end - span.as_secs_f64();
        let start_index = self
            .partition_point(|entry| entry.elapsed <= start)
            .saturating_sub(1);
        let end_index = self.partition_point(|entry| entry.elapsed <= end);

        NavigationHistoryIter::from(self.entries.range(start_index..end_index))
    }

    /// Returns the index of the first entry for which `predicate` becomes false, assuming entries
    /// are ordered so the predicate is true on a prefix of the history.
    fn partition_point(&self, mut predicate: impl FnMut(&NavigationHistoryEntry) -> bool) -> usize {
        let (front, back) = self.entries.as_slices();
        let index = front.partition_point(&mut predicate);
        if index < front.len() {
            index
        } else {
            front.len() + back.partition_point(predicate)
        }
    }
}

#[derive(Debug, Clone)]
pub struct NavigationHistoryEntry {
    /// UTC date and time of the navigation solution.
    time: DateTime<Utc>,
    /// Elapsed time in seconds since the first recorded entry.
    ///
    /// Assigned by [`NavigationHistory::add_entry`] when the entry is stored and ignored when the
    /// entry is inserted.
    elapsed: f64,
    /// Geodetic latitude (°)
    latitude: f64,
    /// Geodetic longitude (°)
    longitude: f64,
    /// Mean-Sea-Level altitude (m)
    altitude: Option<f64>,
    /// Navigation solution type
    solution_type: SolutionType,
}

impl NavigationHistoryEntry {
    /// Creates an entry for insertion. The elapsed time is assigned by the history when stored.
    pub fn new(
        time: DateTime<Utc>,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> Self {
        Self {
            time,
            elapsed: 0.0,
            latitude,
            longitude,
            altitude,
            solution_type,
        }
    }

    /// Returns the UTC date and time of the navigation solution.
    pub fn time(&self) -> DateTime<Utc> {
        self.time
    }

    /// Returns the elapsed time in seconds since the first recorded entry.
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Returns the geodetic latitude (°).
    pub fn latitude(&self) -> f64 {
        self.latitude
    }

    /// Returns the geodetic longitude (°).
    pub fn longitude(&self) -> f64 {
        self.longitude
    }

    /// Returns the mean-sea-level altitude (m).
    pub fn altitude(&self) -> Option<f64> {
        self.altitude
    }

    /// Returns the navigation solution type.
    pub fn solution_type(&self) -> SolutionType {
        self.solution_type
    }

    #[cfg(test)]
    pub(crate) fn with_elapsed(mut self, elapsed: f64) -> Self {
        self.elapsed = elapsed;
        self
    }

    /// Returns whether the entry contains valid coordinates and altitude.
    fn is_valid(&self) -> bool {
        (-90.0..=90.0).contains(&self.latitude)
            && (-180.0..=180.0).contains(&self.longitude)
            && self.altitude.is_none_or(f64::is_finite)
    }
}

/// A sequence of navigation history samples that may have been decimated.
///
/// Exposes the underlying raw samples and decimation stride so consumers can derive timing
/// thresholds that account for decimation.
pub trait NavigationHistorySamples<'a>:
    Iterator<Item = &'a NavigationHistoryEntry> + ExactSizeIterator + FusedIterator + Clone
{
    /// Returns the number of raw samples represented by one retained sample.
    fn stride(&self) -> usize;

    /// Returns an iterator over the raw samples before any decimation.
    fn raw(&self) -> NavigationHistoryIter<'a>;

    /// Computes the minimum positive elapsed-time spacing between raw (pre-decimation) entries
    /// accepted by `include`.
    fn min_interval(&self, include: impl Fn(&NavigationHistoryEntry) -> bool) -> Option<f64> {
        self.raw().min_interval(include)
    }
}

/// Iterator over a sequence of [`NavigationHistoryEntry`] values.
///
/// Wraps the concrete iterator produced by [`NavigationHistory`] and slice iterators so that
/// history consumers can accept either behind one iterator type.
#[derive(Clone)]
pub struct NavigationHistoryIter<'a> {
    inner: NavigationHistoryIterInner<'a>,
}

#[derive(Clone)]
enum NavigationHistoryIterInner<'a> {
    Buffer(CircularBufferIter<'a, NavigationHistoryEntry>),
    Slice(slice::Iter<'a, NavigationHistoryEntry>),
}

impl<'a> NavigationHistoryIter<'a> {
    /// Computes the minimum positive elapsed-time spacing between accepted entries.
    ///
    /// Entries for which `include` returns `false` are skipped. Spacing is measured in elapsed time
    /// so that it is independent of any mapped coordinates.
    pub fn min_interval(&self, include: impl Fn(&NavigationHistoryEntry) -> bool) -> Option<f64> {
        let mut previous_elapsed: Option<f64> = None;
        let mut min_interval: Option<f64> = None;

        for sample in self.clone() {
            if !include(sample) {
                continue;
            }

            if let Some(previous_elapsed) = previous_elapsed {
                let interval = sample.elapsed() - previous_elapsed;
                if interval > 0.0 {
                    min_interval = Some(min_interval.map_or(interval, |min| min.min(interval)));
                }
            }

            previous_elapsed = Some(sample.elapsed());
        }

        min_interval
    }

    /// Decimates this iterator to at most `max_samples` entries.
    ///
    /// Selection is uniform and always keeps the first and last entries. Only selected indices
    /// are stored, never the history entries themselves.
    pub fn decimate(self, max_samples: usize) -> DecimatedNavigationHistoryIter<'a> {
        let len = self.len();
        let stride = decimation_stride(len, max_samples);
        let indices = decimation_indices(len, max_samples);
        let back = indices.len();

        DecimatedNavigationHistoryIter {
            raw: self.clone(),
            raw_front: self.clone(),
            raw_back: self,
            front_raw_index: 0,
            back_raw_index: len.saturating_sub(1),
            indices: Rc::from(indices),
            front: 0,
            back,
            stride,
        }
    }
}

impl<'a> From<CircularBufferIter<'a, NavigationHistoryEntry>> for NavigationHistoryIter<'a> {
    fn from(iter: CircularBufferIter<'a, NavigationHistoryEntry>) -> Self {
        Self {
            inner: NavigationHistoryIterInner::Buffer(iter),
        }
    }
}
impl<'a> From<slice::Iter<'a, NavigationHistoryEntry>> for NavigationHistoryIter<'a> {
    fn from(iter: slice::Iter<'a, NavigationHistoryEntry>) -> Self {
        Self {
            inner: NavigationHistoryIterInner::Slice(iter),
        }
    }
}

impl<'a> From<&'a [NavigationHistoryEntry]> for NavigationHistoryIter<'a> {
    fn from(entries: &'a [NavigationHistoryEntry]) -> Self {
        entries.iter().into()
    }
}

impl<'a> Iterator for NavigationHistoryIter<'a> {
    type Item = &'a NavigationHistoryEntry;

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            NavigationHistoryIterInner::Buffer(iter) => iter.next(),
            NavigationHistoryIterInner::Slice(iter) => iter.next(),
        }
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        match &mut self.inner {
            NavigationHistoryIterInner::Buffer(iter) => iter.nth(n),
            NavigationHistoryIterInner::Slice(iter) => iter.nth(n),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.inner {
            NavigationHistoryIterInner::Buffer(iter) => iter.size_hint(),
            NavigationHistoryIterInner::Slice(iter) => iter.size_hint(),
        }
    }
}

impl<'a> DoubleEndedIterator for NavigationHistoryIter<'a> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            NavigationHistoryIterInner::Buffer(iter) => iter.next_back(),
            NavigationHistoryIterInner::Slice(iter) => iter.next_back(),
        }
    }

    fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
        match &mut self.inner {
            NavigationHistoryIterInner::Buffer(iter) => iter.nth_back(n),
            NavigationHistoryIterInner::Slice(iter) => iter.nth_back(n),
        }
    }
}

impl ExactSizeIterator for NavigationHistoryIter<'_> {}

impl FusedIterator for NavigationHistoryIter<'_> {}

impl<'a> NavigationHistorySamples<'a> for NavigationHistoryIter<'a> {
    fn stride(&self) -> usize {
        1
    }

    fn raw(&self) -> NavigationHistoryIter<'a> {
        self.clone()
    }
}

/// Computes the raw sample indices retained by [`NavigationHistoryIter::decimate`].
fn decimation_indices(len: usize, max_samples: usize) -> Vec<usize> {
    let max_samples = max_samples.max(2);

    if len <= max_samples {
        return (0..len).collect();
    }

    (0..max_samples)
        .map(|slot| slot * (len - 1) / (max_samples - 1))
        .collect()
}

/// Returns the number of raw samples represented by one uniformly selected sample.
fn decimation_stride(len: usize, max_samples: usize) -> usize {
    let max_samples = max_samples.max(2);

    if len <= max_samples {
        1
    } else {
        (len - 1).div_ceil(max_samples - 1)
    }
}

/// Iterator over a decimated sequence of [`NavigationHistoryEntry`] values.
///
/// Useful when iterating over a large window of [`NavigationHistory`] which produces too many
/// samples to be processed.
#[derive(Clone)]
pub struct DecimatedNavigationHistoryIter<'a> {
    raw: NavigationHistoryIter<'a>,
    raw_front: NavigationHistoryIter<'a>,
    raw_back: NavigationHistoryIter<'a>,
    front_raw_index: usize,
    back_raw_index: usize,
    indices: Rc<[usize]>,
    front: usize,
    back: usize,
    stride: usize,
}

impl DecimatedNavigationHistoryIter<'_> {
    /// Returns the number of raw samples represented by one retained sample.
    pub fn stride(&self) -> usize {
        self.stride
    }
}

impl<'a> Iterator for DecimatedNavigationHistoryIter<'a> {
    type Item = &'a NavigationHistoryEntry;

    fn next(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }

        let target = self.indices[self.front];
        self.front += 1;
        let skip = target.saturating_sub(self.front_raw_index);
        let entry = self.raw_front.nth(skip)?;
        self.front_raw_index = target + 1;

        Some(entry)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.back - self.front;
        (remaining, Some(remaining))
    }
}

impl<'a> DoubleEndedIterator for DecimatedNavigationHistoryIter<'a> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }

        self.back -= 1;
        let target = self.indices[self.back];
        let skip = self.back_raw_index.saturating_sub(target);
        let entry = self.raw_back.nth_back(skip)?;
        self.back_raw_index = target.saturating_sub(1);

        Some(entry)
    }
}

impl ExactSizeIterator for DecimatedNavigationHistoryIter<'_> {}

impl FusedIterator for DecimatedNavigationHistoryIter<'_> {}

impl<'a> NavigationHistorySamples<'a> for DecimatedNavigationHistoryIter<'a> {
    fn stride(&self) -> usize {
        self.stride
    }

    fn raw(&self) -> NavigationHistoryIter<'a> {
        self.raw.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(elapsed: f64, altitude: Option<f64>) -> NavigationHistoryEntry {
        NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            0.0,
            0.0,
            altitude,
            SolutionType::Sps3D,
        )
        .with_elapsed(elapsed)
    }

    #[test]
    fn navigation_history_collects_the_oldest_recent_samples() {
        let mut nav_history = NavigationHistory::<3>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();

        nav_history.add_entry(NavigationHistoryEntry::new(
            start,
            34.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(1),
            35.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(2),
            36.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));

        let recent: Vec<_> = nav_history.recent(Duration::from_secs(1)).collect();

        assert_eq!(recent.len(), 2);
        assert_eq!((recent[0].elapsed(), recent[0].latitude()), (1.0, 35.0));
        assert_eq!((recent[1].elapsed(), recent[1].latitude()), (2.0, 36.0));
    }

    #[test]
    fn navigation_history_keeps_solution_types_aligned() {
        let mut nav_history = NavigationHistory::<4>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();

        nav_history.add_entry(NavigationHistoryEntry::new(
            start,
            34.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(1),
            35.0,
            -150.0,
            None,
            SolutionType::RtkFloat,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(2),
            36.0,
            -150.0,
            Some(30.0),
            SolutionType::RtkFixed,
        ));

        let recent: Vec<_> = nav_history.recent(Duration::from_secs(2)).collect();

        assert_eq!(recent.len(), 3);
        assert_eq!(
            (
                recent[0].elapsed(),
                recent[0].latitude(),
                recent[0].solution_type()
            ),
            (0.0, 34.0, SolutionType::Sps3D)
        );
        assert_eq!(
            (
                recent[1].elapsed(),
                recent[1].latitude(),
                recent[1].altitude()
            ),
            (1.0, 35.0, None)
        );
        assert_eq!(
            (
                recent[2].elapsed(),
                recent[2].latitude(),
                recent[2].solution_type()
            ),
            (2.0, 36.0, SolutionType::RtkFixed)
        );
    }

    #[test]
    fn navigation_history_discards_entries_with_invalid_values() {
        let mut nav_history = NavigationHistory::<16>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();
        let entry = |seconds, latitude, longitude, altitude| {
            NavigationHistoryEntry::new(
                start + TimeDelta::seconds(seconds),
                latitude,
                longitude,
                altitude,
                SolutionType::Sps3D,
            )
        };

        nav_history.add_entry(entry(0, f64::NAN, 0.0, Some(10.0)));
        nav_history.add_entry(entry(1, 0.0, f64::INFINITY, Some(10.0)));
        nav_history.add_entry(entry(2, 0.0, 0.0, Some(f64::NAN)));
        nav_history.add_entry(entry(3, 90.1, 0.0, Some(10.0)));
        nav_history.add_entry(entry(4, 0.0, 180.1, Some(10.0)));
        nav_history.add_entry(entry(5, 1.0, 2.0, Some(3.0)));
        nav_history.add_entry(entry(6, -90.0, -180.0, None));

        let recent: Vec<_> = nav_history.recent(Duration::from_secs(10)).collect();
        assert_eq!(recent.len(), 2);
        assert_eq!(
            (
                recent[0].elapsed(),
                recent[0].latitude(),
                recent[0].longitude()
            ),
            (0.0, 1.0, 2.0)
        );
        assert_eq!(
            (
                recent[1].elapsed(),
                recent[1].latitude(),
                recent[1].longitude(),
                recent[1].altitude()
            ),
            (1.0, -90.0, -180.0, None)
        );
    }

    #[test]
    fn navigation_history_window_selects_the_requested_span() {
        let start = DateTime::from_timestamp(1, 0).unwrap();
        let mut nav_history = NavigationHistory::<8>::new(Duration::from_secs(1));

        for second in 0..4 {
            nav_history.add_entry(NavigationHistoryEntry::new(
                start + TimeDelta::seconds(second),
                34.0 + second as f64,
                -150.0,
                Some(10.0),
                SolutionType::Sps3D,
            ));
        }

        let elapsed = |span, end| -> Vec<f64> {
            nav_history
                .window(span, end)
                .map(|entry| entry.elapsed())
                .collect()
        };

        assert_eq!(elapsed(Duration::from_secs(1), 2.5), [1.0, 2.0]);
        assert_eq!(elapsed(Duration::from_secs(1), 100.0), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(2), 2.0), [0.0, 1.0, 2.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::NAN), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::INFINITY), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::NEG_INFINITY), []);
        assert_eq!(elapsed(Duration::from_secs(1), -0.1), []);

        let empty = NavigationHistory::<3>::new(Duration::from_secs(1));
        assert_eq!(empty.window(Duration::from_secs(1), 0.0).count(), 0);
    }

    #[test]
    fn min_interval_uses_accepted_entries_only() {
        let samples = [
            entry(0.0, Some(10.0)),
            entry(0.1, None),
            entry(1.0, Some(12.0)),
            entry(20.0, Some(13.0)),
        ];

        let iter = NavigationHistoryIter::from(samples.as_slice());
        assert_eq!(iter.min_interval(|_| true), Some(0.1));
        assert_eq!(
            iter.min_interval(|sample| sample.altitude().is_some()),
            Some(1.0)
        );
        assert_eq!(
            NavigationHistoryIter::from(&samples[..1]).min_interval(|_| true),
            None
        );
    }

    #[test]
    fn decimated_history_is_bounded_cloneable_and_double_ended() {
        let samples: Vec<_> = (0..100)
            .map(|index| entry(index as f64, Some(0.0)))
            .collect();
        let mut decimated = NavigationHistoryIter::from(samples.as_slice()).decimate(10);

        assert_eq!(decimated.stride(), 11);
        assert_eq!(decimated.len(), 10);
        assert_eq!(decimated.next().unwrap().elapsed(), 0.0);
        assert_eq!(decimated.next_back().unwrap().elapsed(), 99.0);
        assert_eq!(decimated.len(), 8);

        let clone = decimated.clone();
        let forward: Vec<_> = decimated.map(|sample| sample.elapsed()).collect();
        let reverse: Vec<_> = clone.rev().map(|sample| sample.elapsed()).collect();

        assert_eq!(forward.len(), 8);
        assert_eq!(reverse.len(), 8);
        assert_eq!(forward.iter().copied().rev().collect::<Vec<_>>(), reverse);
    }

    #[test]
    fn decimation_selects_uniform_indices() {
        let samples: Vec<_> = (0..100)
            .map(|index| entry(index as f64, Some(0.0)))
            .collect();
        let decimated = NavigationHistoryIter::from(samples.as_slice()).decimate(10);

        assert_eq!(decimated.stride(), 11);
        let elapsed: Vec<_> = decimated.map(|sample| sample.elapsed()).collect();
        assert_eq!(
            elapsed,
            vec![0.0, 11.0, 22.0, 33.0, 44.0, 55.0, 66.0, 77.0, 88.0, 99.0]
        );
        assert_eq!(
            NavigationHistoryIter::from(samples.as_slice())
                .decimate(100)
                .stride(),
            1
        );
    }
}
