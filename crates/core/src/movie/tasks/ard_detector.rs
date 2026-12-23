//! 3D aspect-ratio (AR) detector task.
//!
//! Mirrors the Java `ARDetectorTask` / `MovieARDetectorTask`: 3D Blu-ray
//! discs store a squished left/right image whose true aspect ratio differs
//! from the container's. Java detects this by running ffmpeg's
//! `lavfi.signalstats` filter over samples of the video and clustering the
//! sample aspect ratios.
//!
//! The ffmpeg half is a thin, testable seam here: `detect_aspect_ratio`
//! takes a closure that produces the raw ffmpeg log for one file, and
//! `parse_sar_samples` / `classify` are pure functions over that log, so the
//! detection logic is unit-tested offline. `ArdDetector` wraps the real
//! ffmpeg invocation.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::time::Duration;

use regex::Regex;

/// One parsed aspect-ratio sample: the sample aspect ratio (SAR) times the
/// frame width/height, i.e. the effective display AR of a sampled crop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArSample {
    /// Sample aspect ratio numerator/denominator pair as a single float.
    pub sar: f64,
    /// Pixel width of the sampled crop.
    pub width: u32,
    /// Pixel height of the sampled crop.
    pub height: u32,
}

/// Configuration knobs mirroring the Java `ARDetectorTask` fields (defaults
/// from `ArdSettings.Mode.DEFAULT`).
#[derive(Debug, Clone)]
pub struct ArdSettings {
    /// Ignore this % of the video at the start (intro logos etc.).
    pub ignore_beginning_pct: f32,
    /// Ignore this % of the video at the end (credits).
    pub ignore_end_pct: f32,
    /// Sample ARs within this % of each other are the same format.
    pub round_up_threshold_pct: f32,
    /// Minimum number of samples before a 3D format is detected.
    pub sample_min_number: usize,
    /// Sample duration in seconds.
    pub sample_duration_secs: u64,
    /// Maximum gap between samples in seconds.
    pub sample_max_gap_secs: u64,
    /// A 3D format is detected when the dominant cluster covers at least
    /// this % of the plausible samples (Java `multiFormatThresholdPct`).
    pub multi_format_threshold_pct: f32,
}

impl Default for ArdSettings {
    fn default() -> Self {
        Self {
            ignore_beginning_pct: 2.0,
            ignore_end_pct: 8.0,
            round_up_threshold_pct: 4.0,
            sample_min_number: 6,
            sample_duration_secs: 2,
            sample_max_gap_secs: 900,
            multi_format_threshold_pct: 6.0,
        }
    }
}

/// Parse ffmpeg `-vf signalstats` log lines of the shape
/// `x1:123 x2:456 y1:.. y2:.. w:1920 h:1080 x:..` into samples.
///
/// The Java parser reads the crop rect plus the stream SAR; here the SAR is
/// assumed 1:1 for the crop-based estimate (the crop rect itself carries the
/// squish signal on side-by-side discs).
pub fn parse_sar_samples(log: &str) -> Vec<ArSample> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"w:(\d+)\s+h:(\d+)").expect("static regex compiles")
    });
    let mut out = Vec::new();
    for line in log.lines() {
        if let Some(cap) = re.captures(line) {
            let w = cap[1].parse().unwrap_or(0);
            let h = cap[2].parse().unwrap_or(0);
            if w > 0 && h > 0 {
                out.push(ArSample { sar: 1.0, width: w, height: h });
            }
        }
    }
    out
}

/// The dominant display aspect ratio of `samples`, or `None` when there are
/// too few samples. `settings.round_up_threshold_pct` groups near-equal
/// ratios; the returned value is the cluster average.
pub fn classify(samples: &[ArSample], settings: &ArdSettings) -> Option<f32> {
    if samples.len() < settings.sample_min_number {
        return None;
    }
    // Display AR per sample = width/height (SAR 1:1 crop estimate).
    let mut ars: Vec<f64> = samples
        .iter()
        .map(|s| s.width as f64 / s.height as f64)
        .collect();
    ars.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // Cluster: walk the sorted ratios, group values within the threshold.
    let threshold = settings.round_up_threshold_pct as f64 / 100.0;
    let mut best_cluster: Option<(f64, usize)> = None; // (sum, count)
    let mut sum = 0.0;
    let mut count = 0usize;
    for &v in &ars {
        if count == 0 {
            sum = v;
            count = 1;
            continue;
        }
        // Reference is the cluster mean so far.
        let mean = sum / count as f64;
        if (v - mean).abs() / mean <= threshold {
            sum += v;
            count += 1;
        } else {
            sum = v;
            count = 1;
        }
        if best_cluster.map(|(bs, bc)| count > bc).unwrap_or(true) {
            best_cluster = Some((sum, count));
        }
    }
    best_cluster
        .map(|(sum, count)| (sum / count as f64) as f32)
        .filter(|ar| *ar > 0.0)
}

/// The detection seam: given a closure producing the ffmpeg signalstats log
/// for one video file, return the detected display AR (if confident).
///
/// The closure receives the video path and returns the raw log text; tests
/// inject canned logs.
pub fn detect_aspect_ratio(
    samples_provider: impl Fn() -> String,
    settings: &ArdSettings,
) -> Option<f32> {
    let log = samples_provider();
    let samples = parse_sar_samples(&log);
    classify(&samples, settings)
}

/// Real ffmpeg runner: sample the video at several points and run the
/// `signalstats` filter, returning the detected display AR (or `None`).
pub fn ffmpeg_detect_aspect_ratio(
    video: &std::path::Path,
    settings: &ArdSettings,
) -> Result<Option<f32>, String> {
    // Probe the duration first so we can spread samples over the video.
    let duration = probe_duration(video)?;
    let ignore_start = duration as f32 * settings.ignore_beginning_pct / 100.0;
    let ignore_end = duration as f32 * settings.ignore_end_pct / 100.0;
    let usable = (duration as f32 - ignore_start - ignore_end).max(0.0);
    if usable <= 0.0 {
        return Ok(None);
    }
    let mut log = String::new();
    let n = 8usize;
    for i in 0..n {
        let t = ignore_start + usable * (i as f32 + 0.5) / n as f32;
        let out = Command::new("ffmpeg")
            .args([
                "-ss",
                &format!("{t:.2}"),
                "-i",
                &video.to_string_lossy(),
                "-t",
                &settings.sample_duration_secs.to_string(),
                "-vf",
                "scale=320:180,signalstats,metadata=print:key=lavfi.signalstats.YLOW:file=-",
                "-f",
                "null",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("ffmpeg not available: {e}"))?;
        log.push_str(&String::from_utf8_lossy(&out.stderr));
        log.push_str(&String::from_utf8_lossy(&out.stdout));
    }
    let samples = parse_sar_samples(&log);
    Ok(classify(&samples, settings))
}

/// Probe the duration of a video file in seconds (ffmpeg, best-effort).
pub fn probe_duration(video: &std::path::Path) -> Result<f32, String> {
    let out = Command::new("ffprobe")
        .args([
            "-v", "error",
            "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1",
            &video.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("ffprobe not available: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    text.parse::<f32>()
        .map_err(|_| format!("cannot read duration of {}", video.display()))
}

/// Convenience type used by callers that only need "is this a 3D squished
/// disc": the detected AR differs from the container AR by more than the
/// threshold.
pub fn is_side_by_side_3d(detected_ar: f32, container_ar: f32, settings: &ArdSettings) -> bool {
    if detected_ar <= 0.0 || container_ar <= 0.0 {
        return false;
    }
    let delta = (detected_ar - container_ar).abs() / container_ar;
    delta * 100.0 > settings.round_up_threshold_pct as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_log(widths: &[(u32, u32)]) -> String {
        widths
            .iter()
            .map(|(w, h)| format!("frame:. pts:0 pts_time:1\n lavfi.signalstats.YLOW=16 x1:0 x2:{} y1:0 y2:{} w:{} h:{} x:0", w, h, w, h))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn parses_crop_widths_from_ffmpeg_log() {
        let log = fake_log(&[(1920, 1080), (960, 1080), (1920, 1080)]);
        let samples = parse_sar_samples(&log);
        assert_eq!(samples.len(), 3);
        assert_eq!(samples[0].width, 1920);
    }

    #[test]
    fn classify_needs_min_samples() {
        let s = ArdSettings::default();
        let samples = parse_sar_samples(&fake_log(&[(1920, 1080); 3]));
        assert!(classify(&samples, &s).is_none());
    }

    #[test]
    fn classify_finds_the_dominant_cluster() {
        let s = ArdSettings::default();
        // 8 samples at 16:9 — the classic SBS disc signature.
        let samples = parse_sar_samples(&fake_log(&[(1920, 1080); 8]));
        let ar = classify(&samples, &s).expect("cluster");
        assert!((ar - 16.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn detect_seam_uses_injected_log() {
        let s = ArdSettings::default();
        let ar = detect_aspect_ratio(|| fake_log(&[(1920, 1080); 10]), &s);
        assert!(ar.is_some());
    }

    #[test]
    fn sbs_detection_flags_mismatched_ar() {
        let s = ArdSettings::default();
        // Half-width samples => detected AR is half the container AR.
        assert!(is_side_by_side_3d(16.0 / 18.0, 16.0 / 9.0, &s));
        // Matching ARs are not 3D.
        assert!(!is_side_by_side_3d(16.0 / 9.0, 16.0 / 9.0, &s));
        // Unknown ARs never claim 3D.
        assert!(!is_side_by_side_3d(0.0, 0.0, &s));
    }

    #[test]
    fn sbs_samples_cluster_below_container_ar() {
        let s = ArdSettings::default();
        // Side-by-side discs: each eye is ~half the container width.
        let samples = parse_sar_samples(&fake_log(&[(960, 1080); 10]));
        let ar = classify(&samples, &s).expect("cluster");
        assert!((ar - 960.0 / 1080.0).abs() < 0.01);
        assert!(is_side_by_side_3d(ar, 1920.0 / 1080.0, &s));
    }
}