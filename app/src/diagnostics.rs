use rune::{Color, El, LineCap, Shape, canvas};
use std::collections::VecDeque;
use std::time::Instant;

const MAX_SAMPLES: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub cpu_pct: f32,
    pub rss_kib: u64,
    pub footprint_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub cores: usize,
    pub total_ram_bytes: Option<u64>,
    pub disk_used_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProbeResult {
    pub sample: Option<Sample>,
    pub total_ram_bytes: Option<u64>,
    pub disk: Option<(u64, u64)>,
}

pub fn should_probe_footprint(tick: u64) -> bool {
    tick.is_multiple_of(4)
}

pub fn should_probe_disk(tick: u64) -> bool {
    tick.is_multiple_of(15)
}

pub struct DiagnosticsSummary {
    pub cpu_values: Vec<f32>,
    pub mem_values: Vec<f32>,
    pub has_footprint: bool,
    pub cpu_text: String,
    pub rss_text: String,
    pub peak_rss_text: String,
    pub footprint_text: String,
    pub peak_footprint_text: String,
    pub total_ram_text: String,
    pub mem_card_title: &'static str,
    pub mem_card_value: String,
    pub mem_card_subtitle: String,
    pub mem_max_hint: f32,
}

pub struct Diagnostics {
    started_at: Instant,
    pid: u32,
    sys: SystemInfo,
    sys_loaded: bool,
    samples: VecDeque<Sample>,
    peak_rss_kib: u64,
    peak_footprint_bytes: Option<u64>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self::new()
    }
}

impl Diagnostics {
    /// Creates an empty collector with zero subprocess calls or disk I/O.
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        Self {
            started_at: Instant::now(),
            pid: std::process::id(),
            sys: SystemInfo {
                cores,
                total_ram_bytes: None,
                disk_used_bytes: None,
                disk_total_bytes: None,
            },
            sys_loaded: false,
            samples: VecDeque::with_capacity(MAX_SAMPLES),
            peak_rss_kib: 0,
            peak_footprint_bytes: None,
        }
    }

    pub fn apply_probe(&mut self, probe: ProbeResult) {
        if let Some(ram) = probe.total_ram_bytes {
            self.sys.total_ram_bytes = Some(ram);
            self.sys_loaded = true;
        }
        if let Some((used, total)) = probe.disk {
            self.sys.disk_used_bytes = Some(used);
            self.sys.disk_total_bytes = Some(total);
        }
        if let Some(sample) = probe.sample {
            self.record_sample(sample);
        }
    }

    pub fn sys_loaded(&self) -> bool {
        self.sys_loaded
    }

    pub fn refresh(&mut self) {
        #[cfg(not(test))]
        {
            let probe = probe_staggered(
                self.pid,
                true,
                true,
                !self.sys_loaded,
                self.latest().and_then(|s| s.footprint_bytes),
            );
            self.apply_probe(probe);
        }
    }

    pub fn record_sample(&mut self, sample: Sample) {
        if self.samples.len() >= MAX_SAMPLES {
            self.samples.pop_front();
        }
        if sample.rss_kib > self.peak_rss_kib {
            self.peak_rss_kib = sample.rss_kib;
        }
        if let Some(fp) = sample.footprint_bytes {
            self.peak_footprint_bytes =
                Some(self.peak_footprint_bytes.map_or(fp, |prev| prev.max(fp)));
        }
        self.samples.push_back(sample);
    }

    pub fn set_system_info(&mut self, info: SystemInfo) {
        self.sys = info;
        self.sys_loaded = true;
    }

    pub fn latest(&self) -> Option<Sample> {
        self.samples.back().copied()
    }

    pub fn peak_rss_kib(&self) -> u64 {
        self.peak_rss_kib
    }

    pub fn peak_footprint_bytes(&self) -> Option<u64> {
        self.peak_footprint_bytes
    }

    pub fn samples(&self) -> &VecDeque<Sample> {
        &self.samples
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn sys(&self) -> SystemInfo {
        self.sys
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    pub fn uptime_text(&self) -> String {
        format_uptime(self.started_at.elapsed().as_secs())
    }

    pub fn summary(&self, unsampled_label: &str) -> DiagnosticsSummary {
        let latest = self.latest();
        let sys = self.sys();
        let cpu_values: Vec<f32> = self.samples.iter().map(|s| s.cpu_pct).collect();
        let has_footprint = latest.and_then(|s| s.footprint_bytes).is_some();
        let mem_values: Vec<f32> = self
            .samples
            .iter()
            .filter_map(|s| {
                if has_footprint {
                    s.footprint_bytes.map(|b| b as f32 / (1024.0 * 1024.0))
                } else {
                    Some(s.rss_kib as f32 / 1024.0)
                }
            })
            .collect();
        let cpu_text = latest
            .map(|s| format!("{:.1}%", s.cpu_pct))
            .unwrap_or_else(|| unsampled_label.to_owned());
        let rss_text = latest
            .map(|s| format_bytes_short(s.rss_kib.saturating_mul(1024)))
            .unwrap_or_else(|| unsampled_label.to_owned());
        let peak_rss_text = if self.peak_rss_kib > 0 {
            format_bytes_short(self.peak_rss_kib.saturating_mul(1024))
        } else {
            unsampled_label.to_owned()
        };
        let footprint_text = latest
            .and_then(|s| s.footprint_bytes)
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let peak_footprint_text = self
            .peak_footprint_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| "Unavailable".to_owned());
        let total_ram_text = sys
            .total_ram_bytes
            .map(format_bytes_short)
            .unwrap_or_else(|| unsampled_label.to_owned());
        let mem_card_title = if has_footprint {
            "Memory (footprint)"
        } else {
            "Memory (RSS)"
        };
        let mem_primary = if has_footprint {
            &footprint_text
        } else {
            &rss_text
        };
        let mem_card_value = format!("{mem_primary} / {total_ram_text}");
        let mem_card_subtitle = if has_footprint {
            format!("Peak {peak_footprint_text} · RSS {rss_text}")
        } else {
            format!("Footprint unavailable · Peak RSS {peak_rss_text}")
        };
        let mem_max_hint = sys
            .total_ram_bytes
            .map(|b| (b / (1024 * 1024)).max(1) as f32)
            .unwrap_or_else(|| {
                let peak = if has_footprint {
                    self.peak_footprint_bytes.unwrap_or(0) as f32 / (1024.0 * 1024.0)
                } else {
                    self.peak_rss_kib as f32 / 1024.0
                };
                peak.max(64.0)
            });
        DiagnosticsSummary {
            cpu_values,
            mem_values,
            has_footprint,
            cpu_text,
            rss_text,
            peak_rss_text,
            footprint_text,
            peak_footprint_text,
            total_ram_text,
            mem_card_title,
            mem_card_value,
            mem_card_subtitle,
            mem_max_hint,
        }
    }
}

pub fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("up {h}h {m}m {s:02}s")
    } else {
        format!("up {m}m {s:02}s")
    }
}

pub fn parse_ps_output(out: &str) -> Option<Sample> {
    let mut parts = out.split_whitespace();
    let cpu_str = parts.next()?;
    let rss_str = parts.next()?;
    let cpu_pct = cpu_str.parse::<f32>().ok()?;
    let rss_kib = rss_str.parse::<u64>().ok()?;
    if !cpu_pct.is_finite() || cpu_pct < 0.0 {
        return None;
    }
    Some(Sample {
        cpu_pct,
        rss_kib,
        footprint_bytes: None,
    })
}

/// Parses `footprint -p <pid>` output matching `benchmarks/sample.py`.
/// Requires exactly 1 matching line; converts units with binary powers of 1024.
pub fn parse_footprint_output(out: &str) -> Option<u64> {
    let mut matched = None;
    for line in out.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let rest = if let Some(after) = lower.strip_prefix("physical") {
            let after_ws = after.trim_start_matches([' ', '\t']);
            if after_ws.len() == after.len() {
                continue;
            }
            after_ws.strip_prefix("footprint:")
        } else if let Some(after) = lower.strip_prefix("phys_footprint:") {
            Some(after)
        } else {
            lower.strip_prefix("footprint:")
        };
        let Some(value_part) = rest else {
            continue;
        };
        let value_part = value_part.trim_start_matches([' ', '\t']);
        let num_end = value_part
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(value_part.len());
        let num_str = &value_part[..num_end];
        if num_str.is_empty() || num_str.starts_with('.') || num_str.ends_with('.') {
            continue;
        }
        let Ok(num) = num_str.parse::<f64>() else {
            continue;
        };
        if !num.is_finite() || num < 0.0 {
            continue;
        }
        let unit_part = value_part[num_end..].trim_start_matches([' ', '\t']);
        let unit_end = unit_part
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(unit_part.len());
        let unit = &unit_part[..unit_end];
        let mult: f64 = match unit {
            "b" | "byte" | "bytes" => 1.0,
            "k" | "kb" | "kib" => 1024.0,
            "m" | "mb" | "mib" => 1024.0 * 1024.0,
            "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
            "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
            _ => continue,
        };
        if matched.is_some() {
            return None;
        }
        matched = Some((num * mult).round() as u64);
    }
    matched
}

pub fn parse_df_k_output(out: &str) -> Option<(u64, u64)> {
    // Expects `df -k /` output: header line followed by filesystem stats.
    // Columns: Filesystem 1024-blocks Used Available Capacity ...
    let line = out.lines().nth(1)?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 4 {
        return None;
    }
    let total_kib = cols[1].parse::<u64>().ok()?;
    let used_kib = cols[2].parse::<u64>().ok()?;
    if total_kib == 0 {
        return None;
    }
    Some((
        used_kib.saturating_mul(1024),
        total_kib.saturating_mul(1024),
    ))
}

pub fn format_bytes_short(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn probe_staggered(
    pid: u32,
    include_footprint: bool,
    include_disk: bool,
    include_ram: bool,
    cached_footprint: Option<u64>,
) -> ProbeResult {
    #[cfg(not(test))]
    {
        let total_ram_bytes = include_ram.then(read_total_ram_bytes).flatten();
        let disk = include_disk.then(read_disk_usage_bytes).flatten();
        let sample = read_ps_sample(pid).map(|mut s| {
            s.footprint_bytes = if include_footprint {
                read_footprint_bytes(pid)
            } else {
                cached_footprint
            };
            s
        });
        ProbeResult {
            sample,
            total_ram_bytes,
            disk,
        }
    }
    #[cfg(test)]
    {
        let _ = (
            pid,
            include_footprint,
            include_disk,
            include_ram,
            cached_footprint,
        );
        ProbeResult::default()
    }
}

#[cfg(all(not(test), unix))]
fn read_ps_sample(pid: u32) -> Option<Sample> {
    let out = std::process::Command::new("/bin/ps")
        .args(["-o", "%cpu=,rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&out.stdout).ok()?;
    parse_ps_output(text)
}

#[cfg(all(not(test), not(unix)))]
fn read_ps_sample(_pid: u32) -> Option<Sample> {
    None
}

#[cfg(all(not(test), target_os = "macos"))]
fn read_footprint_bytes(pid: u32) -> Option<u64> {
    use std::process::Stdio;
    let out = std::process::Command::new("/usr/bin/footprint")
        .args(["-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&out.stdout).ok()?;
    parse_footprint_output(text)
}

#[cfg(all(not(test), not(target_os = "macos")))]
fn read_footprint_bytes(_pid: u32) -> Option<u64> {
    None
}

#[cfg(all(not(test), target_os = "macos"))]
fn read_total_ram_bytes() -> Option<u64> {
    let out = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    std::str::from_utf8(&out.stdout).ok()?.trim().parse().ok()
}

#[cfg(all(not(test), not(target_os = "macos")))]
fn read_total_ram_bytes() -> Option<u64> {
    None
}

#[cfg(all(not(test), unix))]
fn read_disk_usage_bytes() -> Option<(u64, u64)> {
    let out = std::process::Command::new("/bin/df")
        .args(["-k", "/"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&out.stdout).ok()?;
    parse_df_k_output(text)
}

#[cfg(all(not(test), not(unix)))]
fn read_disk_usage_bytes() -> Option<(u64, u64)> {
    None
}

pub fn build_sparkline_shape(
    values: &[f32],
    max_hint: f32,
    stroke: Color,
    fill: Color,
    height: f32,
) -> Shape {
    let w = 240.0_f32;
    let h = height.max(24.0);
    let pad = 4.0_f32;
    let plot_h = (h - pad * 2.0).max(8.0);
    let base = Shape::new().view_box(w, h);
    if values.len() < 2 {
        let y = h - pad;
        let line_d = format!("M0 {y:.2}L{w:.2} {y:.2}");
        return base.stroke_svg(&line_d, 1.5, LineCap::Round, stroke.alpha(0.45));
    }
    let observed_max = values.iter().copied().fold(0.0_f32, f32::max);
    let scale_max = observed_max.max(max_hint).max(1.0);
    let step_x = w / (values.len() - 1) as f32;
    let mut line_d = String::new();
    let mut area_d = String::new();
    for (i, &val) in values.iter().enumerate() {
        let clamped = val.max(0.0).min(scale_max);
        let x = i as f32 * step_x;
        let y = pad + plot_h * (1.0 - clamped / scale_max);
        if i == 0 {
            line_d.push_str(&format!("M{x:.2} {y:.2}"));
            area_d.push_str(&format!("M{x:.2} {:.2}L{x:.2} {y:.2}", h - pad));
        } else {
            line_d.push_str(&format!("L{x:.2} {y:.2}"));
            area_d.push_str(&format!("L{x:.2} {y:.2}"));
        }
    }
    area_d.push_str(&format!("L{w:.2} {:.2}Z", h - pad));
    base.fill_svg(&area_d, fill)
        .stroke_svg(&line_d, 1.75, LineCap::Round, stroke)
}

pub fn sparkline(values: &[f32], max_hint: f32, stroke: Color, fill: Color, height: f32) -> El {
    canvas(build_sparkline_shape(
        values, max_hint, stroke, fill, height,
    ))
    .w_full()
    .h(height.max(24.0))
}

pub fn usage_bar(ratio: f32, track: Color, fill: Color) -> El {
    let clamped = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let w = 240.0_f32;
    let h = 8.0_f32;
    let fill_w = (w * clamped).max(if clamped > 0.0 { 4.0 } else { 0.0 });
    let shape = Shape::new()
        .view_box(w, h)
        .rounded_rect([0.0, 0.0, w, h], 4.0, track)
        .rounded_rect([0.0, 0.0, fill_w, h], 4.0, fill);
    canvas(shape).w_full().h(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ps_and_df_outputs() {
        let sample = parse_ps_output("  12.4  58320\n").unwrap();
        assert!((sample.cpu_pct - 12.4).abs() < 0.001);
        assert_eq!(sample.rss_kib, 58_320);
        assert!(parse_ps_output("").is_none());
        assert!(parse_ps_output("-1.0 100").is_none());

        let df = "Filesystem 1024-blocks Used Available Capacity iused ifree %iused Mounted on\n/dev/disk3s1s1 482797652 241398826 241398826 50% 426196 2413988260 0% /\n";
        let (used, total) = parse_df_k_output(df).unwrap();
        assert_eq!(used, 241_398_826 * 1024);
        assert_eq!(total, 482_797_652 * 1024);
        assert!(parse_df_k_output("only header").is_none());
    }

    #[test]
    fn formats_bytes_and_uptime() {
        assert_eq!(format_bytes_short(512), "512 B");
        assert_eq!(format_bytes_short(2048), "2 KiB");
        assert_eq!(format_bytes_short(5 * 1024 * 1024), "5.0 MiB");
        assert_eq!(format_bytes_short(3 * 1024 * 1024 * 1024), "3.0 GiB");
        assert_eq!(format_uptime(42), "up 0m 42s");
        assert_eq!(format_uptime(3665), "up 1h 1m 05s");
    }

    #[test]
    fn caps_samples_at_30_and_tracks_peak_rss() {
        let mut d = Diagnostics::new();
        for i in 1..=35_u64 {
            d.record_sample(Sample {
                cpu_pct: i as f32,
                rss_kib: if i == 10 { 99_999 } else { i * 100 },
                footprint_bytes: if i == 12 {
                    Some(77 * 1024 * 1024)
                } else {
                    Some(i * 1024 * 1024)
                },
            });
        }
        assert_eq!(d.sample_count(), 30);
        assert_eq!(d.peak_rss_kib(), 99_999);
        assert_eq!(d.peak_footprint_bytes(), Some(77 * 1024 * 1024));
        assert_eq!(d.latest().unwrap().rss_kib, 3500);
        assert!(!build_sparkline_shape(&[1.0], 10.0, Color::WHITE, Color::WHITE, 40.0).is_empty());
        assert!(
            !build_sparkline_shape(&[1.0, 5.0, 3.0], 10.0, Color::WHITE, Color::WHITE, 40.0)
                .is_empty()
        );
    }

    #[test]
    fn parses_footprint_output_strictly() {
        assert_eq!(
            parse_footprint_output("phys_footprint: 56.2 MB\n"),
            Some((56.2_f64 * 1024.0 * 1024.0).round() as u64)
        );
        assert_eq!(
            parse_footprint_output("Physical footprint: 42 MiB\n"),
            Some(42 * 1024 * 1024)
        );
        assert_eq!(
            parse_footprint_output("footprint: 1024 bytes\n"),
            Some(1024)
        );
        assert!(parse_footprint_output("no footprint line").is_none());
        assert!(
            parse_footprint_output("Physical footprint: 10 MiB\nfootprint: 12 MiB\n").is_none()
        );
        assert!(parse_footprint_output("footprint: -5 MiB").is_none());
        assert!(parse_footprint_output("footprint: 10 bananas").is_none());
    }

    #[test]
    fn staggered_cadence_and_apply_probe() {
        assert!(should_probe_footprint(0));
        assert!(!should_probe_footprint(1));
        assert!(!should_probe_footprint(3));
        assert!(should_probe_footprint(4));
        assert!(should_probe_footprint(8));
        assert!(should_probe_disk(0));
        assert!(!should_probe_disk(1));
        assert!(should_probe_disk(15));
        assert!(should_probe_disk(30));

        let mut d = Diagnostics::new();
        assert!(!d.sys_loaded());
        d.apply_probe(ProbeResult {
            sample: Some(Sample {
                cpu_pct: 5.0,
                rss_kib: 4096,
                footprint_bytes: Some(12 * 1024 * 1024),
            }),
            total_ram_bytes: Some(16 * 1024 * 1024 * 1024),
            disk: Some((100, 500)),
        });
        assert!(d.sys_loaded());
        assert_eq!(d.sys().total_ram_bytes, Some(16 * 1024 * 1024 * 1024));
        assert_eq!(d.sys().disk_used_bytes, Some(100));
        assert_eq!(d.sys().disk_total_bytes, Some(500));
        assert_eq!(d.peak_footprint_bytes(), Some(12 * 1024 * 1024));
        assert_eq!(d.latest().unwrap().rss_kib, 4096);
    }
}
