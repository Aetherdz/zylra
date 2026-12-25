use super::*;

/// A probe JSON older than this is not trusted for a download any more; the
/// media URLs inside it start expiring around six hours.
pub(super) const PROBE_CACHE_TTL: Duration = Duration::from_secs(3 * 60 * 60);
/// Keeps the cache bounded on machines that probe hundreds of links.
pub(super) const PROBE_CACHE_MAX_FILES: usize = 120;

#[derive(Debug, Clone)]
pub struct ProbeMetadata {
    pub extractor: String,
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    pub duration: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    pub percent: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub speed_bps: u64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub total_bytes_estimate: Option<u64>,
    pub format_id: Option<String>,
    pub status: Option<String>,
}

/// One stream yt-dlp plans to download for a merged video+audio result.
/// `total_exact` distinguishes a known `filesize` from `filesize_approx`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStream {
    pub format_id: String,
    pub total_bytes: Option<u64>,
    pub total_exact: bool,
}

/// The formats yt-dlp selected before the first byte, printed via `before_dl`.
/// Knowing every stream up front keeps the CLI's per-stream progress resets
/// (video 100% -> audio 0%) from making the app's total size jump backwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPlan {
    pub streams: Vec<PlanStream>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TotalSource {
    None,
    PlanExact,
    PlanApprox,
    EventExact,
    FragmentEstimate,
}

#[derive(Debug, Clone)]
pub(super) struct StreamState {
    format_id: String,
    downloaded: u64,
    total: Option<u64>,
    total_source: TotalSource,
    finished: bool,
    fragment_count: Option<u32>,
    last_fragment_index: u32,
    fragment_boundary_bytes: u64,
}

impl StreamState {
    fn new(format_id: String, total_bytes: Option<u64>, total_exact: bool) -> Self {
        let (total, total_source) = match total_bytes.filter(|value| *value > 0) {
            Some(bytes) => (
                Some(bytes),
                if total_exact {
                    TotalSource::PlanExact
                } else {
                    TotalSource::PlanApprox
                },
            ),
            None => (None, TotalSource::None),
        };
        Self {
            format_id,
            downloaded: 0,
            total,
            total_source,
            finished: false,
            fragment_count: None,
            last_fragment_index: 0,
            fragment_boundary_bytes: 0,
        }
    }
}

/// Folds yt-dlp's per-stream, per-fragment progress into one stable card:
/// - merged streams are summed so `downloaded` never resets to zero;
/// - fragmented downloads use the average size of completed fragments instead
///   of yt-dlp's noisy running `total_bytes_estimate`;
/// - totals and percentages never move backwards, even across retries.
#[derive(Debug, Default)]
pub struct ProgressAggregator {
    streams: Vec<StreamState>,
    active: Option<usize>,
    planned_total: Option<u64>,
    last_percent: f64,
    saw_bytes: bool,
}

impl ProgressAggregator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_plan(&mut self, plan: DownloadPlan) {
        self.streams = plan
            .streams
            .into_iter()
            .filter(|stream| !stream.format_id.is_empty())
            .map(|stream| {
                StreamState::new(stream.format_id, stream.total_bytes, stream.total_exact)
            })
            .collect();
        self.planned_total = plan.total_bytes.filter(|value| *value > 0);
        self.active = None;
        self.last_percent = 0.0;
        self.saw_bytes = false;
    }

    fn ensure_stream(&mut self, format_id: &str, composite: bool) -> usize {
        if let Some(index) = self
            .streams
            .iter()
            .position(|stream| stream.format_id == format_id)
        {
            return index;
        }
        let untouched = self
            .streams
            .iter()
            .all(|stream| stream.downloaded == 0 && !stream.finished);
        if composite || self.streams.is_empty() || untouched {
            // FFmpeg-driven downloads (trimmed sections, merged live streams)
            // report one combined format id and one output size. If the
            // extractor switched format selection the first progress line is
            // authoritative, not the stale plan.
            self.streams.clear();
            self.streams
                .push(StreamState::new(format_id.to_string(), None, false));
            self.active = Some(0);
            self.planned_total = None;
            self.last_percent = 0.0;
            self.saw_bytes = false;
            return 0;
        }
        self.streams
            .push(StreamState::new(format_id.to_string(), None, false));
        self.streams.len() - 1
    }

    pub fn push(&mut self, update: ProgressUpdate) -> ProgressUpdate {
        let composite = update
            .format_id
            .as_deref()
            .is_some_and(|format_id| format_id.contains('+'));
        let index = match update.format_id.as_deref().filter(|id| !id.is_empty()) {
            Some(format_id) => self.ensure_stream(format_id, composite),
            None => match self.active {
                Some(index) => index,
                None => {
                    if self.streams.is_empty() {
                        self.streams
                            .push(StreamState::new(String::new(), None, false));
                    }
                    0
                }
            },
        };

        if let Some(previous) = self.active {
            if previous != index {
                let stream = &mut self.streams[previous];
                // Sequential downloads only advance to the next stream once
                // the previous one completed, even if its final hook was lost.
                if !stream.finished {
                    stream.finished = true;
                    if let Some(total) = stream.total {
                        stream.downloaded = stream.downloaded.max(total);
                    }
                }
            }
        }
        self.active = Some(index);

        let status = update
            .status
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let finished = status == "finished";
        let event_had_bytes = update.downloaded_bytes.is_some() || update.total_bytes.is_some();

        {
            let stream = &mut self.streams[index];
            if finished {
                let size = update
                    .downloaded_bytes
                    .or(update.total_bytes)
                    .or(stream.total)
                    .unwrap_or(stream.downloaded)
                    .max(stream.downloaded);
                stream.downloaded = size;
                stream.total = Some(size);
                stream.total_source = TotalSource::EventExact;
                stream.finished = true;
            } else {
                if let Some(downloaded) = update.downloaded_bytes {
                    // A retry can rewind yt-dlp's counter; keep the card
                    // monotonic instead of flashing back to zero.
                    stream.downloaded = stream.downloaded.max(downloaded);
                }
                if let Some(fragment_count) = update.fragment_count.filter(|count| *count > 0) {
                    stream.fragment_count = Some(fragment_count);
                }
                if let Some(total) = update.total_bytes.filter(|value| *value > 0) {
                    match stream.total_source {
                        TotalSource::PlanExact | TotalSource::EventExact => {
                            let next = stream.total.unwrap_or(0).max(total).max(stream.downloaded);
                            stream.total = Some(next);
                        }
                        _ => {
                            stream.total = Some(total.max(stream.downloaded));
                            stream.total_source = TotalSource::EventExact;
                        }
                    }
                } else if matches!(
                    stream.total_source,
                    TotalSource::None | TotalSource::FragmentEstimate
                ) {
                    if let (Some(fragment_count), Some(fragment_index)) =
                        (stream.fragment_count, update.fragment_index)
                    {
                        if fragment_index > stream.last_fragment_index {
                            stream.last_fragment_index = fragment_index;
                            stream.fragment_boundary_bytes = stream.downloaded;
                        }
                        if stream.last_fragment_index > 0 && stream.fragment_boundary_bytes > 0 {
                            let estimate = ((stream.fragment_boundary_bytes as u128
                                * fragment_count as u128)
                                / stream.last_fragment_index as u128)
                                as u64;
                            let estimate = estimate.max(stream.downloaded).max(1);
                            let replace = match stream.total {
                                None => true,
                                Some(previous) if stream.downloaded > previous => true,
                                Some(previous) => {
                                    let difference = estimate.abs_diff(previous);
                                    difference.saturating_mul(10) > previous
                                }
                            };
                            if replace {
                                stream.total = Some(estimate);
                                stream.total_source = TotalSource::FragmentEstimate;
                            }
                        }
                    }
                }
                if let Some(total) = stream.total {
                    if total < stream.downloaded {
                        stream.total = Some(stream.downloaded);
                    }
                }
            }
        }

        if event_had_bytes
            || (finished
                && self
                    .streams
                    .iter()
                    .any(|stream| stream.total.is_some() || stream.downloaded > 0))
        {
            self.saw_bytes = true;
        }

        let downloaded_sum: u64 = self.streams.iter().map(|stream| stream.downloaded).sum();
        let all_known =
            !self.streams.is_empty() && self.streams.iter().all(|stream| stream.total.is_some());
        let mut total_sum = if all_known {
            Some(
                self.streams
                    .iter()
                    .filter_map(|stream| stream.total)
                    .sum::<u64>(),
            )
        } else {
            self.planned_total
        };
        if let Some(total) = total_sum {
            total_sum = Some(total.max(downloaded_sum));
        }

        let byte_percent = total_sum
            .filter(|total| *total > 0)
            .map(|total| (downloaded_sum as f64 / total as f64 * 100.0).clamp(0.0, 100.0));
        let fallback_percent = if self.streams.len() > 1 {
            let fraction: f64 = self
                .streams
                .iter()
                .enumerate()
                .map(|(stream_index, stream)| {
                    if stream.finished {
                        1.0
                    } else if Some(stream_index) == self.active {
                        if let Some(total) = stream.total.filter(|total| *total > 0) {
                            (stream.downloaded as f64 / total as f64).clamp(0.0, 1.0)
                        } else {
                            (update.percent / 100.0).clamp(0.0, 1.0)
                        }
                    } else {
                        0.0
                    }
                })
                .sum();
            (fraction / self.streams.len() as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            update.percent.clamp(0.0, 100.0)
        };
        let percent = byte_percent
            .unwrap_or(fallback_percent)
            .max(self.last_percent)
            .clamp(0.0, 100.0);
        self.last_percent = percent;

        let eta = if finished {
            None
        } else if let Some(total) = total_sum.filter(|total| *total > downloaded_sum) {
            if update.speed_bps > 0 {
                let seconds =
                    ((total - downloaded_sum) as f64 / update.speed_bps as f64).ceil() as u64;
                Some(format_eta_seconds(seconds))
            } else {
                update.eta.clone()
            }
        } else if total_sum.is_some() && downloaded_sum >= total_sum.unwrap_or(0) {
            None
        } else {
            update.eta.clone()
        };

        let (downloaded_bytes, total_bytes) = if self.saw_bytes {
            (Some(downloaded_sum), total_sum)
        } else {
            (None, None)
        };

        ProgressUpdate {
            percent,
            speed: update.speed,
            eta,
            fragment_index: update.fragment_index,
            fragment_count: update.fragment_count,
            speed_bps: update.speed_bps,
            downloaded_bytes,
            total_bytes,
            total_bytes_estimate: update.total_bytes_estimate,
            format_id: update.format_id,
            status: update.status,
        }
    }
}

pub(super) fn format_eta_seconds(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}
