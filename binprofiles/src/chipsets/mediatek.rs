//! MediaTek-specific tweaks.
//!
//! All three profiles deliberately share the same step order:
//!
//! 1. `apply_ppm_policy_status`
//! 2. FPSGO
//! 3. GED KPI
//! 4. DRAM boost
//! 5. `cpufreq` cci/power mode
//! 6. `apply_gpu_opp_limit`
//! 7. EAS (`/sys/devices/system/cpu/eas/enable`) — MediaTek is the only SoC
//!    where forcing this node is safe, so it is owned here instead of in
//!    `profiles::common`. Every other chipset leaves EAS alone.
//! 8. `apply_gpu_power_limited`
//! 9. syslimiter + battery OC protect
//! 10. EARA thermal
//! 11. `apply_dvfsrc`
//! 12. `apply_mali_power_policy`

use crate::utils::*;
use std::fs;
use std::path::Path;

/// PPM policies that act as frequency limiters and must be disabled in Performance
/// (adopted from Uperf's `disable_kernel_boost`: keep only `HARD_USER_LIMIT` active).
const PPM_LIMIT_POLICIES: [&str; 9] = [
    "PTPOD",
    "UT",
    "FORCE_LIMIT",
    "PWR_THRO",
    "THERMAL",
    "DLPT",
    "USER_LIMIT",
    "LCM_OFF",
    "SYS_BOOST",
];

/// PPM policies re-enabled when returning to Balanced / Powersave.
const PPM_DEFAULT_POLICIES: [&str; 6] = [
    "FORCE_LIMIT",
    "PWR_THRO",
    "THERMAL",
    "DLPT",
    "HARD_USER_LIMIT",
    "USER_LIMIT",
];

/// Knobs that ignore GPU power/thermal limits.
const GPU_POWER_LIMITED_KNOBS: [&str; 5] = [
    "ignore_batt_oc",
    "ignore_batt_percent",
    "ignore_low_batt",
    "ignore_thermal_protect",
    "ignore_pbm_limited",
];

const DVFSRC_DEVFREQ: &str = "/sys/class/devfreq/mtk-dvfsrc-devfreq";

/// DRAM (dvfsrc devfreq): `true` = pin to max (performance), `false` = full range (balanced/eco).
fn apply_dram_freq(pin_max: bool) {
    if pin_max {
        devfreq_max_perf(DVFSRC_DEVFREQ);
    } else {
        devfreq_unlock(DVFSRC_DEVFREQ);
    }
}

/// `1` = limits enforced (balanced/eco), `0` = limits lifted (performance).
fn apply_ppm_policy_status(limit: &str) {
    unhide_val("/proc/ppm/policy_status");
    if !Path::new("/proc/ppm/policy_status").exists() {
        return;
    }

    write_lock("1", "/proc/ppm/enabled");
    let content = fs::read_to_string("/proc/ppm/policy_status").unwrap_or_default();

    if limit == "0" {
        let mut cmds = Vec::new();
        for line in content.lines() {
            let Some(idx_str) = line.split('[').nth(1).and_then(|s| s.split(']').next()) else {
                continue;
            };
            if line.contains("HARD_USER_LIMIT") {
                cmds.push(format!("{} 1", idx_str));
            } else if PPM_LIMIT_POLICIES.iter().any(|policy| line.contains(policy)) {
                cmds.push(format!("{} 0", idx_str));
            }
        }
        hide_write_multi(&cmds, "/proc/ppm/policy_status");
    } else {
        for line in content.lines() {
            let Some(idx_str) = line.split('[').nth(1).and_then(|s| s.split(']').next()) else {
                continue;
            };
            if PPM_DEFAULT_POLICIES.iter().any(|policy| line.contains(policy)) {
                write_unlock(&format!("{} 1", idx_str), "/proc/ppm/policy_status");
            }
        }
    }
}

/// First run of ASCII digits in `s`, parsed as `i32`.
fn first_int(s: &str) -> Option<i32> {
    let mut digits = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse::<i32>().ok()
}

/// Every run of ASCII digits in `s`, in order.
fn all_ints(s: &str) -> Vec<i32> {
    let mut out = Vec::new();
    let mut digits = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            if let Ok(v) = digits.parse::<i32>() {
                out.push(v);
            }
            digits.clear();
        }
    }
    if !digits.is_empty() {
        if let Ok(v) = digits.parse::<i32>() {
            out.push(v);
        }
    }
    out
}

/// Parse one line of a MediaTek `gpufreqv2` OPP table into `(real_index, kHz)`.
///
/// Kernels print the table in several shapes, for example `[00] freq: 1000000,
/// volt: 85000`, `[ 0*] freq = 1100000`, `OPP0: freq=950000`, or a plain
/// `0 1000000 85000`. Only rows where both the index and a plausible frequency
/// can be recovered are accepted, so an unknown layout is left untouched.
fn parse_gpufreqv2_opp(line: &str) -> Option<(i32, u64)> {
    let lower = line.to_ascii_lowercase();

    let bracket_idx = line
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .and_then(|(inside, _)| first_int(inside));
    let opp_idx = bracket_idx.or_else(|| {
        lower
            .split_once("opp")
            .and_then(|(_, rest)| first_int(rest))
    });
    let freq = lower
        .find("freq")
        .and_then(|pos| first_int(&lower[pos + 4..]));

    if let (Some(idx), Some(freq)) = (opp_idx, freq) {
        if (0..=255).contains(&idx) && freq > 10_000 {
            return Some((idx, freq as u64));
        }
    }

    // Fallback for whitespace/comma rows such as `0 1000000 85000`.
    let nums = all_ints(line);
    if nums.len() >= 2 && (0..=255).contains(&nums[0]) && nums[1] > 10_000 {
        return Some((nums[0], nums[1] as u64));
    }

    None
}

/// Real OPP index -> frequency (kHz) pairs from the first readable
/// `gpufreqv2` table, sorted ascending by frequency.
fn gpufreqv2_opps() -> Vec<(i32, u64)> {
    const TABLES: [&str; 3] = [
        "/proc/gpufreqv2/gpu_working_opp_table",
        "/proc/gpufreqv2/gpu_signed_opp_table",
        "/proc/gpufreqv2/stack_working_opp_table",
    ];

    for table in TABLES {
        let Ok(content) = fs::read_to_string(table) else {
            continue;
        };
        let mut entries: Vec<(i32, u64)> = content
            .lines()
            .filter_map(parse_gpufreqv2_opp)
            .collect();
        if !entries.is_empty() {
            entries.sort_by_key(|(_, freq)| *freq);
            entries.dedup_by_key(|(idx, _)| *idx);
            return entries;
        }
    }

    Vec::new()
}

/// Percentage from `gpu_cap`, clamped to a safe 50-100 range.
fn gpu_cap_percent() -> Option<u64> {
    let pct = cfg()
        .gpu_cap
        .trim()
        .trim_end_matches('%')
        .parse::<u64>()
        .ok()?;
    (50..=100).contains(&pct).then_some(pct)
}

/// Highest OPP at or below `pct`% of the top frequency, using the real OPP
/// index the kernel expects. `None` when the table is unavailable/invalid.
fn gpufreqv2_cap_index(pct: u64) -> Option<i32> {
    let opps = gpufreqv2_opps();
    let top = opps.last().map(|(_, freq)| *freq)?;
    let limit = top.saturating_mul(pct) / 100;
    opps.iter()
        .rev()
        .find(|(_, freq)| *freq <= limit)
        .or_else(|| opps.first())
        .map(|(idx, _)| *idx)
}

/// Frequency from the legacy `gpufreq_opp_dump` table at or below `pct`%.
fn gpufreq_legacy_cap_freq(pct: u64) -> Option<u64> {
    let content = fs::read_to_string("/proc/gpufreq/gpufreq_opp_dump").ok()?;
    let mut freqs: Vec<u64> = content
        .lines()
        .filter_map(|line| {
            let pos = line.find("freq = ")?;
            first_int(&line[pos + 7..]).map(|v| v as u64)
        })
        .collect();
    freqs.sort_unstable();
    let top = *freqs.last()?;
    let limit = top.saturating_mul(pct) / 100;
    freqs.into_iter().rev().find(|freq| *freq <= limit)
}

/// GPU OPP: `/proc/gpufreq` (legacy) or `/proc/gpufreqv2` (newer).
/// `max_freq` `None` means the `gpufreq_opp_freq` node is intentionally skipped.
/// `cap_pct` optionally lowers the ceiling; when it cannot be resolved the
/// existing target is kept instead of writing a guessed value.
fn apply_gpu_opp_limit(max_freq: Option<u64>, fix_index: &str, cap_pct: Option<u64>) {
    if Path::new("/proc/gpufreq").exists() {
        let target = match cap_pct {
            Some(pct) => gpufreq_legacy_cap_freq(pct).or_else(|| max_freq.map(|f| f * pct / 100)),
            None => max_freq,
        };
        if let Some(freq) = target {
            write_lock(&freq.to_string(), "/proc/gpufreq/gpufreq_opp_freq");
        }
    } else if Path::new("/proc/gpufreqv2").exists() {
        let target_index = match cap_pct {
            Some(pct) => gpufreqv2_cap_index(pct)
                .map(|idx| idx.to_string())
                .unwrap_or_else(|| fix_index.to_string()),
            None => fix_index.to_string(),
        };
        write_lock(&target_index, "/proc/gpufreqv2/fix_target_opp_index");
    }
}

/// `1` = ignore limits (performance), `0` = respect limits (balanced/eco).
fn apply_gpu_power_limited(value: &str) {
    if !Path::new("/proc/gpufreq/gpufreq_power_limited").exists() {
        return;
    }

    for knob in GPU_POWER_LIMITED_KNOBS {
        write_lock(&format!("{} {}", knob, value), "/proc/gpufreq/gpufreq_power_limited");
    }
}

/// dvfsrc (Vcore + DDR): `force_opp` for the hard-limit node, `req_opp` for the
/// DDR request, `governor` for both dvfsrc devfreq nodes.
fn apply_dvfsrc(force_opp: &str, req_opp: &str, governor: &str) {
    write_lock(force_opp, "/sys/kernel/helio-dvfsrc/dvfsrc_force_vcore_dvfs_opp");
    write_lock(governor, "/sys/class/devfreq/mtk-dvfsrc-devfreq/governor");

    if let Ok(paths) = glob::glob("/sys/devices/platform/*.dvfsrc") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_lock(req_opp, &format!("{}/helio-dvfsrc/dvfsrc_req_ddr_opp", p_str));
            }
        }
    }

    if let Ok(paths) = glob::glob("/sys/devices/platform/soc/*.dvfsrc") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_lock(
                    governor,
                    &format!("{}/mtk-dvfsrc-devfreq/devfreq/mtk-dvfsrc-devfreq/governor", p_str),
                );
            }
        }
    }
}

/// Only the first GPU that is found gets touched.
fn apply_mali_power_policy(policy: &str) {
    if let Ok(mut paths) = glob::glob("/sys/devices/platform/*.mali") {
        if let Some(Ok(path)) = paths.next() {
            write_lock(policy, &format!("{}/power_policy", path.display()));
        }
    }
}

pub fn mediatek_balance() {
    apply_ppm_policy_status("1");
    write_lock("2", "/sys/kernel/fpsgo/common/force_onoff");
    write_lock("1", "/sys/module/sspm_v3/holders/ged/parameters/is_GED_KPI_enabled");
    write_lock("0", "/sys/devices/platform/boot_dramboost/dramboost/dramboost");
    write_lock("0", "/proc/cpufreq/cpufreq_cci_mode");
    write_lock("1", "/proc/cpufreq/cpufreq_power_mode");
    apply_gpu_opp_limit(Some(0), "-1", None);
    write_lock("1", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("0");
    
    write_lock("stop 0", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_lock("1", "/sys/kernel/eara_thermal/enable");
    write_unlock("1", "/sys/kernel/fpsgo/fbt/thrm_enable");
    write_unlock("65", "/sys/kernel/fpsgo/fbt/thrm_temp_th");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu");
    for path in glob::glob("/sys/class/thermal/thermal_zone*/mode").into_iter().flatten().flatten() {
        if let Some(p_str) = path.to_str() {
            write_unlock("enabled", p_str);
        }
    }
    write_lock("1", "/sys/module/mtk_core_ctl/parameters/policy_enable");
    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpu*/core_ctl/enable") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_unlock("1", p_str);
            }
        }
    }
    apply_dvfsrc("255", "-1", "userspace");
    apply_dram_freq(false);
    apply_mali_power_policy("coarse_demand");
}

pub fn mediatek_performance() {
    apply_ppm_policy_status("0");

    // FPSGO is only turned off when the user disables it via `use_fpsgo`.
    if !cfg().use_fpsgo {
        write_lock("0", "/sys/kernel/fpsgo/common/force_onoff");
    }
    if let Ok(paths) = glob::glob("/sys/kernel/fpsgo/fbt/limit_*") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_lock("9999000", p_str);
            }
        }
    }

    write_lock("0", "/sys/module/sspm_v3/holders/ged/parameters/is_GED_KPI_enabled");
    write_lock("1", "/sys/devices/platform/boot_dramboost/dramboost/dramboost");
    write_lock("1", "/proc/cpufreq/cpufreq_cci_mode");
    write_lock("3", "/proc/cpufreq/cpufreq_power_mode");
    apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", gpu_cap_percent());
    write_lock("0", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("1");
    
    write_lock("stop 1", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_lock("0", "/sys/kernel/eara_thermal/enable");
    write_lock("0", "/sys/kernel/fpsgo/fbt/thrm_enable");
    write_lock("300000", "/sys/kernel/fpsgo/fbt/thrm_temp_th");
    write_lock("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu");
    write_lock("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu");
    write_lock("0", "/proc/ppm/cobra_limit_to_budget");
    write_lock("0", "/proc/ppm/cobra_budget_to_limit");
    write_lock("disable", "/proc/gpufreqv2/aging_mode");
    write_lock("0", "/sys/kernel/ged/hal/fastdvfs_mode");
    for path in glob::glob("/sys/class/thermal/thermal_zone*/mode").into_iter().flatten().flatten() {
        if let Some(p_str) = path.to_str() {
            write_unlock("disabled", p_str);
        }
    }
    write_lock("1", "/proc/perfmgr/syslimiter/syslimiter_force_disable");
    write_lock("0", "/sys/module/mtk_core_ctl/parameters/policy_enable");
    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpu*/core_ctl/enable") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_lock("0", p_str);
            }
        }
    }
    apply_dvfsrc("0", "0", "performance");
    apply_dram_freq(true);
    apply_mali_power_policy("always_on");

    // Re-apply and lock PPM hard_userlimit + cpufreq scaling_min/max after
    // PPM_POLICY_THERMAL/FORCE_LIMIT/USER_LIMIT are disabled so all clusters
    // stay pinned at cpuinfo_max_freq.
    setgamefreqppm();
    setgov("performance");
}

pub fn mediatek_powersave() {
    apply_ppm_policy_status("1");
    write_lock("2", "/sys/kernel/fpsgo/common/force_onoff");
    write_lock("1", "/sys/module/sspm_v3/holders/ged/parameters/is_GED_KPI_enabled");
    write_lock("0", "/sys/devices/platform/boot_dramboost/dramboost/dramboost");
    write_lock("0", "/proc/cpufreq/cpufreq_cci_mode");
    write_lock("1", "/proc/cpufreq/cpufreq_power_mode");
    apply_gpu_opp_limit(Some(0), "-1", None);
    write_lock("1", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("0");
    
    write_lock("stop 0", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_lock("1", "/sys/kernel/eara_thermal/enable");
    write_unlock("1", "/sys/kernel/fpsgo/fbt/thrm_enable");
    write_unlock("65", "/sys/kernel/fpsgo/fbt/thrm_temp_th");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu");
    for path in glob::glob("/sys/class/thermal/thermal_zone*/mode").into_iter().flatten().flatten() {
        if let Some(p_str) = path.to_str() {
            write_unlock("enabled", p_str);
        }
    }
    write_lock("1", "/sys/module/mtk_core_ctl/parameters/policy_enable");
    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpu*/core_ctl/enable") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_unlock("1", p_str);
            }
        }
    }
    apply_dvfsrc("255", "-1", "powersave");
    apply_dram_freq(false);
    apply_mali_power_policy("coarse_demand");
}

/// Apply a new GPU cap value immediately.
///
/// The UI passes `"Disabled"` or a percentage such as `"80"`; anything
/// unparseable is treated as disabled. Only the Performance profile pins the
/// GPU, so Balanced/Powersave are intentionally left untouched and keep their
/// dynamic scaling.
pub fn mediatek_apply_gpu_cap(value: &str) {
    if get_curprofile() != "1" {
        return;
    }
    let cap = value
        .trim()
        .trim_end_matches('%')
        .parse::<u64>()
        .ok()
        .filter(|pct| (50..=100).contains(pct));
    apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", cap);
}

#[cfg(test)]
mod tests {
    use super::parse_gpufreqv2_opp;

    #[test]
    fn parses_gpufreqv2_rows() {
        assert_eq!(
            parse_gpufreqv2_opp("[00*] freq: 1120000, volt: 92500, vsram: 95000"),
            Some((0, 1_120_000))
        );
        assert_eq!(
            parse_gpufreqv2_opp("[01] freq: 1000000, volt: 85000"),
            Some((1, 1_000_000))
        );
        assert_eq!(
            parse_gpufreqv2_opp("[ 2*] freq = 850000"),
            Some((2, 850_000))
        );
        assert_eq!(
            parse_gpufreqv2_opp("OPP3: freq=650000 volt=75000"),
            Some((3, 650_000))
        );
        assert_eq!(parse_gpufreqv2_opp("4 400000 70000"), Some((4, 400_000)));
        assert_eq!(parse_gpufreqv2_opp("freq: 1000000"), None);
        assert_eq!(parse_gpufreqv2_opp("garbage"), None);
    }
}
