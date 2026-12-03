//! Dynamic GPU cap for MediaTek `gpufreqv2` kernels.
//!
//! While the Dynamic GPU Cap toggle is on, binprofiles only publishes a ceiling
//! to [`GPU_CEILING_PATH`] and this module is the single writer of
//! `/proc/gpufreqv2/fix_target_opp_index`. The chosen OPP is the highest one at
//! or below the ceiling that also fits a nominal power budget and a GPU
//! temperature derating table. Lower caps apply immediately; raising the cap
//! needs a few seconds of headroom to avoid oscillation.

use crate::android_ffi::Logger;
use crate::utils::get_monotonic_time;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub const GPU_OPP_TABLE: &str = "/proc/gpufreqv2/gpu_working_opp_table";
pub const GPU_FIX_NODE: &str = "/proc/gpufreqv2/fix_target_opp_index";
pub const GPU_CEILING_PATH: &str = "/data/adb/.config/AZenith/gpu_cap_ceiling";
pub const PROFILE_PATH: &str = "/data/adb/.config/AZenith/API/current_profile";

const DEFAULT_CEILING_PCT: u64 = 100;
const MIN_CEILING_PCT: u64 = 50;
/// Consecutive seconds of headroom required before raising the cap.
const RAISE_TICKS: u32 = 3;
/// Only one actuation per second even when inotify fires faster.
const TICK_INTERVAL_SECS: u64 = 1;

/// Ceiling published by binprofiles. New values are MHz, so a selected OPP
/// step is honored exactly. Values from 5.6.x are percentages of the table
/// top and are still accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuCeiling {
    Mhz(u64),
    Percent(u64),
}

impl GpuCeiling {
    fn label(self) -> String {
        match self {
            GpuCeiling::Mhz(mhz) => format!("{mhz} MHz"),
            GpuCeiling::Percent(pct) => format!("{pct}%"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuOpp {
    pub index: i32,
    pub freq: u64,
    /// Nominal power from the OPP table in mW. `0` when the kernel omits it.
    pub power: u64,
}

fn first_int(s: &str) -> Option<i64> {
    let mut start = None;
    for (i, ch) in s.char_indices() {
        if ch.is_ascii_digit() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(st) = start {
            return s[st..i].parse().ok();
        }
    }
    start.and_then(|st| s[st..].parse().ok())
}

/// Parse one `gpufreqv2` table row, for example:
/// `[00] freq: 1750000, volt: 108750, ..., power: 2505`
pub fn parse_opp_line(line: &str) -> Option<GpuOpp> {
    let lower = line.to_ascii_lowercase();
    let index = lower
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .and_then(|(inside, _)| first_int(inside))?;
    let freq = lower
        .find("freq")
        .and_then(|pos| first_int(&lower[pos + 4..]))?;
    let power = lower
        .find("power")
        .and_then(|pos| first_int(&lower[pos + 5..]))
        .unwrap_or(0);

    if !(0..=255).contains(&index) || freq <= 10_000 {
        return None;
    }
    Some(GpuOpp {
        index: index as i32,
        freq: freq as u64,
        power: power.max(0) as u64,
    })
}

fn read_opps() -> Vec<GpuOpp> {
    let Ok(content) = fs::read_to_string(GPU_OPP_TABLE) else {
        return Vec::new();
    };
    let mut opps: Vec<GpuOpp> = content.lines().filter_map(parse_opp_line).collect();
    opps.sort_by_key(|opp| opp.freq);
    opps.dedup_by_key(|opp| opp.index);
    opps
}

/// Percentage of the top frequency allowed at a given GPU temperature.
pub fn temp_multiplier(temp_c: i32) -> u64 {
    if temp_c >= 80 {
        50
    } else if temp_c >= 75 {
        60
    } else if temp_c >= 70 {
        72
    } else if temp_c >= 65 {
        85
    } else if temp_c >= 60 {
        95
    } else {
        100
    }
}

/// Nominal power budget (mW) allowed at a given GPU temperature.
pub fn power_budget_mw(temp_c: i32) -> u64 {
    if temp_c >= 80 {
        1300
    } else if temp_c >= 75 {
        1500
    } else if temp_c >= 70 {
        1700
    } else if temp_c >= 65 {
        2000
    } else if temp_c >= 60 {
        2200
    } else {
        // Cool enough for the top OPP (2505 mW); a 2400 budget here would
        // silently shave the highest step off even at a 100% ceiling.
        2600
    }
}

/// Parse the coordination file. Values above 100 are MHz; 50-100 stay
/// percentages for files written by 5.6.x. Anything else means "no cap".
fn parse_ceiling(raw: &str) -> GpuCeiling {
    let raw = raw.trim();
    if let Some(pct) = raw.strip_suffix('%') {
        if let Ok(pct) = pct.trim().parse::<u64>() {
            return GpuCeiling::Percent(pct.clamp(MIN_CEILING_PCT, 100));
        }
    }
    match raw.parse::<u64>() {
        Ok(mhz) if mhz > 100 => GpuCeiling::Mhz(mhz),
        Ok(pct) if (MIN_CEILING_PCT..=100).contains(&pct) => GpuCeiling::Percent(pct),
        _ => GpuCeiling::Percent(DEFAULT_CEILING_PCT),
    }
}

fn read_ceiling() -> GpuCeiling {
    fs::read_to_string(GPU_CEILING_PATH)
        .map(|raw| parse_ceiling(&raw))
        .unwrap_or(GpuCeiling::Percent(DEFAULT_CEILING_PCT))
}

/// Pick the highest-frequency OPP that fits both the ceiling and the budget.
/// The ceiling is either an absolute MHz value or a percentage of the table
/// top; the temperature multiplier and power budget apply on top of it.
pub fn pick_index(opps: &[GpuOpp], ceiling: GpuCeiling, temp_c: i32) -> Option<i32> {
    let top = opps.iter().map(|opp| opp.freq).max()?;
    let ceiling_freq = match ceiling {
        GpuCeiling::Mhz(mhz) => mhz.saturating_mul(1000),
        GpuCeiling::Percent(pct) => {
            top.saturating_mul(pct.clamp(MIN_CEILING_PCT, 100)) / 100
        }
    };
    let target_freq = ceiling_freq.saturating_mul(temp_multiplier(temp_c)) / 100;
    let budget = power_budget_mw(temp_c);

    let within_ceiling = || opps.iter().filter(move |opp| opp.freq <= target_freq);

    within_ceiling()
        .filter(|opp| opp.power == 0 || opp.power <= budget)
        .max_by_key(|opp| opp.freq)
        .or_else(|| within_ceiling().max_by_key(|opp| opp.freq))
        .map(|opp| opp.index)
}

fn performance_profile_active() -> bool {
    fs::read_to_string(PROFILE_PATH)
        .map(|raw| raw.trim() == "1")
        .unwrap_or(false)
}

fn read_gpu_temp_c() -> Option<i32> {
    let entries = fs::read_dir("/sys/class/thermal").ok()?;
    let mut hottest: Option<i32> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().map(|value| value.to_string_lossy()) else {
            continue;
        };
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let zone_type = match fs::read_to_string(path.join("type")) {
            Ok(value) => value.to_ascii_lowercase(),
            Err(_) => continue,
        };
        if !zone_type.contains("gpu") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path.join("temp")) else {
            continue;
        };
        let Ok(temp) = raw.trim().parse::<i32>() else {
            continue;
        };
        let temp_c = temp / 1000;
        hottest = Some(hottest.map_or(temp_c, |current| current.max(temp_c)));
    }

    hottest
}

fn write_index(index: i32, logger: &Logger) -> bool {
    let path = Path::new(GPU_FIX_NODE);
    if !path.exists() {
        return false;
    }
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o644));
    if let Err(error) = fs::write(path, format!("{index}\n")) {
        logger.warn(&format!("Dynamic GPU cap: write index={index} failed: {error}"));
        return false;
    }
    true
}

/// Parse the currently pinned OPP index from `fix_target_opp_index`.
/// Returns `None` when the kernel reports that no fixed OPP is active.
pub fn parse_fixed_index(raw: &str) -> Option<i32> {
    let lower = raw.to_ascii_lowercase();
    let pos = lower.find("fix opp index:")?;
    first_int(&lower[pos + "fix opp index:".len()..]).map(|value| value as i32)
}

fn read_fixed_index() -> Option<i32> {
    parse_fixed_index(&fs::read_to_string(GPU_FIX_NODE).ok()?)
}

pub struct DynamicGpuCap {
    active: bool,
    current_index: Option<i32>,
    raise_ticks: u32,
    last_tick: u64,
}

impl DynamicGpuCap {
    pub fn new() -> Self {
        Self {
            active: false,
            current_index: None,
            raise_ticks: 0,
            last_tick: 0,
        }
    }

    /// Called once per thermal tick. Does nothing unless the toggle is on and
    /// the Performance profile is active.
    pub fn tick(&mut self, logger: &Logger) {
        let now = get_monotonic_time();
        if now.saturating_sub(self.last_tick) < TICK_INTERVAL_SECS {
            return;
        }
        self.last_tick = now;

        if !crate::utils::config_bool("dynamic_gpu_cap")
            || !crate::utils::config_bool("thermalcore")
            || !performance_profile_active()
        {
            self.disable(logger);
            return;
        }

        let opps = read_opps();
        if opps.is_empty() {
            return;
        }
        let temp_c = match read_gpu_temp_c() {
            Some(temp) => temp,
            None => {
                // No GPU zone: keep the current decision instead of guessing.
                return;
            }
        };
        let ceiling = read_ceiling();
        let Some(desired) = pick_index(&opps, ceiling, temp_c) else {
            return;
        };

        let target = match self.current_index {
            None => Some(desired),
            Some(current) if desired > current => {
                // Lower frequency: act immediately.
                self.raise_ticks = 0;
                Some(desired)
            }
            Some(current) if desired < current => {
                // Higher frequency: only after sustained headroom, and move one
                // OPP step at a time so the cap walks up instead of jumping
                // between the hottest and coolest decision.
                self.raise_ticks = self.raise_ticks.saturating_add(1);
                if self.raise_ticks >= RAISE_TICKS && temp_c <= 62 {
                    self.raise_ticks = 0;
                    let current_freq = opps
                        .iter()
                        .find(|opp| opp.index == current)
                        .map(|opp| opp.freq);
                    let desired_freq = opps
                        .iter()
                        .find(|opp| opp.index == desired)
                        .map(|opp| opp.freq);
                    match (current_freq, desired_freq) {
                        (Some(current_freq), Some(desired_freq)) => opps
                            .iter()
                            .filter(|opp| opp.freq > current_freq && opp.freq <= desired_freq)
                            .min_by_key(|opp| opp.freq)
                            .map(|opp| opp.index)
                            .or(Some(desired)),
                        _ => Some(desired),
                    }
                } else {
                    None
                }
            }
            Some(_) => {
                self.raise_ticks = 0;
                None
            }
        };

        if let Some(target) = target {
            if write_index(target, logger) {
                logger.info(&format!(
                    "Dynamic GPU cap: ceiling={} temp={temp_c}C index={target} (was {})",
                    ceiling.label(),
                    self.current_index
                        .map(|idx| idx.to_string())
                        .unwrap_or_else(|| "auto".to_string())
                ));
                self.current_index = Some(target);
                self.active = true;
            }
        }
    }

    /// Release the fixed OPP and let the kernel scale the GPU again.
    ///
    /// Two guards keep this from undoing the profile's static cap:
    /// - if the ceiling file is gone, binprofiles is already restoring the
    ///   static cap after the toggle was turned off, so leave the node alone;
    /// - if the node no longer holds our index, another writer owns it.
    pub fn disable(&mut self, logger: &Logger) {
        if !self.active {
            return;
        }
        let ceiling_present = Path::new(GPU_CEILING_PATH).exists();
        let still_ours = self.current_index.map_or(true, |current| {
            read_fixed_index().map_or(true, |node_index| node_index == current)
        });
        if ceiling_present && still_ours && write_index(-1, logger) {
            logger.info("Dynamic GPU cap: released, GPU scaling restored");
        }
        self.active = false;
        self.current_index = None;
        self.raise_ticks = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
[00] freq: 1750000, volt: 108750, vsram: 108750, posdiv: 1, vaging: 1875, power: 2505
[01] freq: 1700000, volt: 107500, vsram: 107500, posdiv: 1, vaging: 1875, power: 2388
[02] freq: 1650000, volt: 102500, vsram: 102500, posdiv: 1, vaging: 1875, power: 2110
[03] freq: 1500000, volt: 100000, vsram: 100000, posdiv: 1, vaging: 1875, power: 1818
[04] freq: 1400000, volt: 90000, vsram: 90000, posdiv: 1, vaging: 1875, power: 1367
[05] freq: 1300000, volt: 86875, vsram: 86875, posdiv: 1, vaging: 1875, power: 1199
[06] freq: 1100000, volt: 86250, vsram: 86250, posdiv: 1, vaging: 1875, power: 996
[07] freq: 1003000, volt: 85625, vsram: 85625, posdiv: 1, vaging: 1875, power: 889
[08] freq: 900000, volt: 85000, vsram: 85000, posdiv: 1, vaging: 1875, power: 800
[09] freq: 800000, volt: 84375, vsram: 84375, posdiv: 1, vaging: 1875, power: 700
";

    fn opps() -> Vec<GpuOpp> {
        let mut rows: Vec<GpuOpp> = TABLE.lines().filter_map(parse_opp_line).collect();
        rows.sort_by_key(|opp| opp.freq);
        rows
    }

    #[test]
    fn parses_rows() {
        let opp = parse_opp_line(TABLE.lines().next().unwrap()).unwrap();
        assert_eq!(opp.index, 0);
        assert_eq!(opp.freq, 1_750_000);
        assert_eq!(opp.power, 2505);
        assert!(parse_opp_line("garbage").is_none());
    }

    #[test]
    fn ceiling_limits_index() {
        // 97% of 1_750_000 is 1_697_500, so the highest row below it is
        // index 2 at 1_650_000.
        assert_eq!(pick_index(&opps(), GpuCeiling::Percent(97), 30), Some(2));
        // Half the top frequency lands on 800000.
        assert_eq!(pick_index(&opps(), GpuCeiling::Percent(50), 30), Some(9));
    }

    #[test]
    fn mhz_ceiling_selects_the_exact_step() {
        // Every OPP step the UI offers must resolve to itself.
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1750), 30), Some(0));
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1700), 30), Some(1));
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1650), 30), Some(2));
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1500), 30), Some(3));
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1003), 30), Some(7));
        // A value above the table top keeps the top OPP.
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(3000), 30), Some(0));
    }

    #[test]
    fn parses_old_and_new_ceiling_files() {
        assert_eq!(parse_ceiling("1650\n"), GpuCeiling::Mhz(1650));
        assert_eq!(parse_ceiling("1003"), GpuCeiling::Mhz(1003));
        // 5.6.x wrote percentages; keep reading them.
        assert_eq!(parse_ceiling("80"), GpuCeiling::Percent(80));
        assert_eq!(parse_ceiling("100"), GpuCeiling::Percent(100));
        assert_eq!(parse_ceiling("80%"), GpuCeiling::Percent(80));
        assert_eq!(parse_ceiling("garbage"), GpuCeiling::Percent(100));
        assert_eq!(parse_ceiling("0"), GpuCeiling::Percent(100));
    }

    #[test]
    fn temperature_and_power_derate() {
        // Cool: the full ceiling is allowed, including the 2505 mW top OPP.
        assert_eq!(pick_index(&opps(), GpuCeiling::Percent(100), 30), Some(0));
        // 60C derates to 95% and a 2200 mW budget.
        assert_eq!(pick_index(&opps(), GpuCeiling::Percent(100), 60), Some(2));
        // 70C multiplies the ceiling by 72%: 1_260_000, so the highest OPP
        // below that is index 6 at 1_100_000.
        assert_eq!(pick_index(&opps(), GpuCeiling::Percent(100), 70), Some(6));
        // A 1650 MHz ceiling also derates from its own value.
        assert_eq!(pick_index(&opps(), GpuCeiling::Mhz(1650), 60), Some(3));
        assert_eq!(temp_multiplier(85), 50);
        assert_eq!(power_budget_mw(85), 1300);
        assert_eq!(temp_multiplier(40), 100);
    }

    #[test]
    fn parses_fixed_index_node() {
        assert_eq!(
            parse_fixed_index("[GPUFREQ-DEBUG] fix OPP index: 2\n"),
            Some(2)
        );
        assert_eq!(
            parse_fixed_index("[GPUFREQ-DEBUG] fixed OPP index is disabled\n"),
            None
        );
        assert_eq!(parse_fixed_index("garbage"), None);
    }

    #[test]
    fn empty_table_is_safe() {
        assert_eq!(pick_index(&[], GpuCeiling::Percent(100), 55), None);
    }
}
