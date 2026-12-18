// SPDX-License-Identifier: GPL-3.0-or-later
//! Turn yt-dlp's progress lines into a steady status line.
//!
//! yt-dlp reports progress many times a second, and its ETA follows the
//! instantaneous speed, so it jumps around. Here the speed is averaged over the
//! last few seconds, the ETA is rounded to whole seconds, and the text changes
//! at most every two seconds. Only parsed numbers reach the text, never raw output.
use std::time::Duration;

/// Machine-readable fields: percent, downloaded bytes, total bytes (exact or
/// estimated), format id and video codec. Missing values print as `NA`.
pub(crate) const TEMPLATE: &str = "download:LINKDROP:%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(info.format_id)s|%(info.vcodec)s";
pub(crate) const PREFIX: &str = "LINKDROP:";

/// How often the progress bar may move, and how often the text may change.
const BAR_INTERVAL: Duration = Duration::from_millis(250);
const TEXT_INTERVAL: Duration = Duration::from_secs(2);
/// Seconds over which the speed is averaged.
const SMOOTHING: f64 = 3.0;
/// Speed samples shorter than this are merged with the next one.
const MIN_SAMPLE: f64 = 0.5;
/// No ETA until the speed has been measured for this long.
const WARM_UP: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sample {
    pub percent: Option<f32>,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub stream: String,
    pub audio_only: bool,
}

fn number(field: &str) -> Option<f64> {
    field
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// Parse the text after [`PREFIX`]. Returns `None` for anything unexpected.
pub(crate) fn parse(line: &str) -> Option<Sample> {
    let fields: Vec<&str> = line.trim().split('|').collect();
    let [percent, downloaded, total, stream, vcodec] = fields[..] else {
        return None;
    };
    let downloaded = number(downloaded).map(|v| v as u64);
    let total = number(total).map(|v| v as u64).filter(|v| *v > 0);
    let percent = number(percent)
        .map(|v| v as f32)
        .or_else(|| Some((downloaded? as f64 / total? as f64 * 100.0) as f32))
        .map(|v| v.clamp(0.0, 100.0));
    percent?;
    Some(Sample {
        percent,
        downloaded,
        total,
        stream: stream.trim().to_owned(),
        audio_only: vcodec.trim() == "none",
    })
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 100.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// Coarse on purpose: a precise-looking number that keeps changing reads as
/// wrong. Under 5 s is "a few seconds", under a minute rounds to the nearest
/// second, then whole minutes.
fn time_left(seconds: f64) -> String {
    if seconds < 5.0 {
        return "a few seconds left".into();
    }
    if seconds < 60.0 {
        let s = seconds.round() as u64;
        return if s >= 60 {
            "about 1 min left".into()
        } else {
            format!("about {s} s left")
        };
    }
    let minutes = (seconds / 60.0).round() as u64;
    if minutes < 60 {
        return format!("about {minutes} min left");
    }
    let (h, m) = (minutes / 60, minutes % 60);
    if m == 0 {
        format!("about {h} h left")
    } else {
        format!("about {h} h {m} min left")
    }
}

/// Averages speed per stream. yt-dlp downloads video and audio separately and
/// restarts at 0% for each, so a new stream starts a new estimate.
#[derive(Default)]
pub(crate) struct Meter {
    stream: Option<String>,
    /// Bytes and time of the last speed sample.
    anchor: Option<(u64, f64)>,
    /// Smoothed bytes per second, and how long it has been measured.
    rate: Option<f64>,
    measured: f64,
    last_bar: Option<f64>,
    last_text: Option<f64>,
    text: String,
}

impl Meter {
    /// Feed one sample taken `now` after the download started. Returns the
    /// percent and status text when the window should update.
    pub(crate) fn observe(&mut self, now: Duration, sample: &Sample) -> Option<(f32, String)> {
        let t = now.as_secs_f64();
        let percent = sample.percent?;
        let restarted = self.stream.as_deref() != Some(sample.stream.as_str())
            || matches!((self.anchor, sample.downloaded), (Some((before, _)), Some(bytes)) if bytes < before);
        if restarted {
            *self = Meter {
                stream: Some(sample.stream.clone()),
                ..Meter::default()
            };
        }
        if let Some(bytes) = sample.downloaded {
            match self.anchor {
                None => self.anchor = Some((bytes, t)),
                Some((before, at)) if t - at >= MIN_SAMPLE => {
                    let dt = t - at;
                    let instant = (bytes - before) as f64 / dt;
                    let weight = 1.0 - (-dt / SMOOTHING).exp();
                    self.rate = Some(match self.rate {
                        None => instant,
                        Some(rate) => rate + weight * (instant - rate),
                    });
                    self.measured += dt;
                    self.anchor = Some((bytes, t));
                }
                Some(_) => {}
            }
        }
        let finished = percent >= 100.0;
        let due = |last: Option<f64>, interval: Duration| {
            last.is_none_or(|at| t - at >= interval.as_secs_f64())
        };
        if restarted || finished || due(self.last_text, TEXT_INTERVAL) {
            self.text = self.describe(sample, finished);
            self.last_text = Some(t);
        } else if !due(self.last_bar, BAR_INTERVAL) {
            return None;
        }
        self.last_bar = Some(t);
        Some((percent, self.text.clone()))
    }

    fn describe(&self, sample: &Sample, finished: bool) -> String {
        let mut parts = Vec::new();
        if sample.audio_only {
            parts.push("Audio".to_owned());
        }
        match (sample.downloaded, sample.total) {
            (Some(done), Some(total)) => parts.push(format!("{} of {}", size(done), size(total))),
            (Some(done), None) => parts.push(size(done)),
            (None, Some(total)) => parts.push(format!("of {}", size(total))),
            (None, None) => parts.push(format!("{:.0}%", sample.percent.unwrap_or(0.0))),
        }
        if finished {
            return parts.join(" · ");
        }
        if let Some(rate) = self.rate.filter(|r| *r > 0.0) {
            parts.push(format!("{}/s", size(rate as u64)));
            if let (Some(done), Some(total), true) =
                (sample.downloaded, sample.total, self.measured >= WARM_UP)
            {
                parts.push(time_left(total.saturating_sub(done) as f64 / rate));
            }
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(percent: &str, done: &str, total: &str, stream: &str, vcodec: &str) -> Sample {
        parse(&format!("{percent}|{done}|{total}|{stream}|{vcodec}")).unwrap()
    }
    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    const MB: u64 = 1024 * 1024;

    #[test]
    fn parses_fields_and_missing_values() {
        let s = line("  45.3%", "1048576", "2097152", "137", "avc1.640028");
        assert_eq!(s.percent, Some(45.3));
        assert_eq!((s.downloaded, s.total), (Some(MB), Some(2 * MB)));
        assert!(!s.audio_only);
        // Without a percent or a total there is nothing to show.
        assert!(parse("NA|512|NA|140|none").is_none());
        assert!(parse("NA|NA|NA|140|none").is_none());
        assert!(parse("12%|garbage").is_none());
        // Percent falls back to bytes, and an estimated total may be fractional.
        let s = line("NA", "1048576", "4194304.5", "140", "none");
        assert_eq!(s.percent, Some(25.0));
        assert!(s.audio_only);
    }

    #[test]
    fn parses_real_ytdlp_output() {
        // yt-dlp 2026.12.12 with TEMPLATE on a local test file (no codec metadata).
        let first = parse("  0.3%|3072|1046839|mp4|NA").unwrap();
        assert_eq!(
            (first.percent, first.downloaded, first.total),
            (Some(0.3), Some(3072), Some(1_046_839))
        );
        assert!(!first.audio_only);
        let last = parse("100.0%|1046839|1046839|mp4|NA").unwrap();
        assert_eq!(last.percent, Some(100.0));
    }

    #[test]
    fn text_changes_at_most_every_two_seconds() {
        let mut m = Meter::default();
        let mut texts = Vec::new();
        let mut updates = 0;
        // 40 lines a second, a steady 1 MB/s.
        for i in 0..200u64 {
            let done = i * MB / 40;
            let s = line(
                &format!("{}%", done * 100 / (100 * MB)),
                &done.to_string(),
                &(100 * MB).to_string(),
                "137",
                "avc1",
            );
            if let Some((_, text)) = m.observe(at(i * 25), &s) {
                updates += 1;
                if texts.last() != Some(&text) {
                    texts.push(text);
                }
            }
        }
        // 5 seconds: the bar may move 4 times a second, the text every 2 s.
        assert!(updates <= 21, "{updates} updates");
        assert!(texts.len() <= 4, "{texts:?}");
    }

    #[test]
    fn eta_is_steady_despite_bursty_speed() {
        let mut m = Meter::default();
        let total = 600 * MB;
        let mut done = 0u64;
        let mut etas = std::collections::BTreeSet::new();
        // Alternate 0.5 s bursts of 4 MB/s and 0 MB/s: about 2 MB/s on average.
        for i in 0..120u64 {
            if (i / 5) % 2 == 0 {
                done += 4 * MB / 10;
            }
            let s = line("NA", &done.to_string(), &total.to_string(), "137", "avc1");
            if let Some((_, text)) = m.observe(at(i * 100), &s) {
                if let Some(eta) = text.split(" · ").find(|p| p.ends_with("left")) {
                    etas.insert(eta.to_owned());
                }
            }
        }
        // Remaining ~576 MB at ~2 MB/s is roughly 5 minutes; it shouldn't swing.
        assert!(etas.len() <= 2, "{etas:?}");
        assert!(
            etas.iter().all(
                |e| ["about 4 min left", "about 5 min left", "about 6 min left"]
                    .contains(&e.as_str())
            ),
            "{etas:?}"
        );
    }

    #[test]
    fn no_eta_until_speed_is_measured() {
        let mut m = Meter::default();
        let s = |done: u64| {
            line(
                "NA",
                &(done * MB).to_string(),
                &(50 * MB).to_string(),
                "137",
                "avc1",
            )
        };
        let (_, first) = m.observe(at(0), &s(0)).unwrap();
        assert_eq!(first, "0 B of 50.0 MB");
        // The text only refreshes every 2 s, so 1 s still shows the first line.
        let (_, early) = m.observe(at(1000), &s(1)).unwrap();
        assert!(!early.contains("left"), "{early}");
        // 2 s of speed measured: the ETA appears (48 MB at 1 MB/s).
        let (_, later) = m.observe(at(2000), &s(2)).unwrap();
        assert!(later.ends_with("about 48 s left"), "{later}");
    }

    #[test]
    fn steady_download_counts_down_by_about_two_seconds_per_update() {
        let mut m = Meter::default();
        let total = 100 * MB;
        let mut etas = Vec::new();
        // A steady 1 MB/s, one line every 100 ms.
        for i in 0..800u64 {
            let done = i * MB / 10;
            let s = line("NA", &done.to_string(), &total.to_string(), "137", "avc1");
            if let Some((_, text)) = m.observe(at(i * 100), &s) {
                let eta = text
                    .split(" · ")
                    .find_map(|p| p.strip_prefix("about ")?.strip_suffix(" s left"))
                    .and_then(|n| n.parse::<i64>().ok());
                if let Some(n) = eta {
                    if etas.last() != Some(&n) {
                        etas.push(n);
                    }
                }
            }
        }
        assert!(etas.len() >= 5, "{etas:?}");
        for pair in etas.windows(2) {
            assert_eq!(pair[0] - pair[1], 2, "{etas:?}");
        }
    }

    #[test]
    fn audio_stream_starts_a_new_estimate() {
        let mut m = Meter::default();
        for i in 0..10u64 {
            m.observe(
                at(i * 500),
                &line(
                    "NA",
                    &(i * 10 * MB).to_string(),
                    &(100 * MB).to_string(),
                    "137",
                    "avc1",
                ),
            );
        }
        let (percent, text) = m
            .observe(
                at(5100),
                &line("1.0%", "40960", &(4 * MB).to_string(), "140", "none"),
            )
            .expect("a new stream updates immediately");
        assert_eq!(percent, 1.0);
        assert_eq!(text, "Audio · 40.0 KB of 4.0 MB");
    }

    #[test]
    fn finished_and_unknown_totals() {
        let mut m = Meter::default();
        m.observe(at(0), &line("50%", "1024", "2048", "18", "avc1"));
        let (p, text) = m
            .observe(at(100), &line("100%", "2048", "2048", "18", "avc1"))
            .unwrap();
        assert_eq!((p, text.as_str()), (100.0, "2.0 KB of 2.0 KB"));
        let mut m = Meter::default();
        m.observe(at(0), &line("0%", "0", "NA", "hls", "avc1"));
        let (_, text) = m
            .observe(
                at(3000),
                &line("10%", &(3 * MB).to_string(), "NA", "hls", "avc1"),
            )
            .unwrap();
        assert_eq!(text, "3.0 MB · 1.0 MB/s");
    }

    #[test]
    fn rounds_time_left() {
        assert_eq!(time_left(4.0), "a few seconds left");
        assert_eq!(time_left(4.9), "a few seconds left");
        assert_eq!(time_left(5.0), "about 5 s left");
        assert_eq!(time_left(21.0), "about 21 s left");
        assert_eq!(time_left(21.6), "about 22 s left");
        assert_eq!(time_left(58.0), "about 58 s left");
        assert_eq!(time_left(59.6), "about 1 min left");
        assert_eq!(time_left(60.0), "about 1 min left");
        assert_eq!(time_left(150.0), "about 3 min left");
        assert_eq!(time_left(3600.0), "about 1 h left");
        assert_eq!(time_left(5000.0), "about 1 h 23 min left");
    }
}
