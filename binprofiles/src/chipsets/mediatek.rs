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
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Shared coordination file for Dynamic GPU Cap.
///
/// While the toggle is on, binprofiles never writes the GPU OPP index during a
/// game. It only publishes the effective ceiling here and ThermalCore becomes
/// the single writer of `/proc/gpufreqv2/fix_target_opp_index`.
pub const GPU_CEILING_PATH: &str = "/data/adb/.config/AZenith/gpu_cap_ceiling";

/// Some Helio G99 (MT6789) units are unstable at the two highest GPU OPPs.
/// On that SoC the cap math treats 1650 MHz as the table top, so even a
/// "Disabled" static cap or a 100% dynamic ceiling cannot select 1700/1750 MHz
/// in the Performance profile. Other MediaTek SoCs keep their real table.
const MT6789_MAX_GPU_FREQ_KHZ: u64 = 1_650_000;
const DEVICE_COMPATIBLE: &str = "/proc/device-tree/compatible";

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
    // An external thermal controller (e.g. LickingT) owns PPM policy state.
    // Writing it here would fight that module, so leave it untouched.
    if cfg().external_thermal {
        return;
    }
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
    effective_gpu_cap((50..=100).contains(&pct).then_some(pct))
}

/// Apply the sustained-gaming floor on top of a requested ceiling.
///
/// The static/per-game cap is a ceiling; sustained gaming may only lower it.
/// 80% GPU is enough to keep Mali-G57 MC2 from cooking itself over long UE4
/// sessions while still leaving headroom for frame-time spikes.
fn effective_gpu_cap(base: Option<u64>) -> Option<u64> {
    if cfg().sustained_gaming {
        Some(base.unwrap_or(100).min(80))
    } else {
        base
    }
}

/// Add the SoC hard ceiling even when no static cap is selected. On MT6789 a
/// missing cap becomes 100%, which resolves to the 1650 MHz OPP because the
/// table top is clamped there. On other SoCs `None` is kept so "Disabled"
/// still leaves the OPP node unconstrained.
fn with_soc_ceiling(cap: Option<u64>) -> Option<u64> {
    cap.or_else(|| mt6789_hard_max_freq().map(|_| 100))
}

/// Ceiling for the Performance profile.
fn performance_gpu_cap() -> Option<u64> {
    with_soc_ceiling(gpu_cap_percent())
}

/// SoC-specific hard ceiling for the OPP table. `None` means keep the table top.
fn mt6789_hard_max_freq() -> Option<u64> {
    let compatible = fs::read_to_string(DEVICE_COMPATIBLE).ok()?;
    compatible
        .to_ascii_lowercase()
        .contains("mt6789")
        .then_some(MT6789_MAX_GPU_FREQ_KHZ)
}

/// Highest OPP index at or below `pct`% of the highest usable frequency.
/// `hard_max` excludes OPPs above an SoC-specific limit and moves the 100%
/// reference down to the highest remaining step.
fn cap_index_for(opps: &[(i32, u64)], pct: u64, hard_max: Option<u64>) -> Option<i32> {
    let usable: Vec<(i32, u64)> = opps
        .iter()
        .copied()
        .filter(|(_, freq)| hard_max.map_or(true, |max| *freq <= max))
        .collect();
    let top = usable.iter().map(|(_, freq)| *freq).max()?;
    let limit = top.saturating_mul(pct) / 100;
    usable
        .iter()
        .rev()
        .find(|(_, freq)| *freq <= limit)
        .or_else(|| usable.first())
        .map(|(idx, _)| *idx)
}

/// Highest OPP at or below `pct`% of the top frequency, using the real OPP
/// index the kernel expects. `None` when the table is unavailable/invalid.
fn gpufreqv2_cap_index(pct: u64) -> Option<i32> {
    cap_index_for(&gpufreqv2_opps(), pct, mt6789_hard_max_freq())
}

/// Frequency at or below `pct`% of the highest usable entry.
fn legacy_cap_freq(freqs: &[u64], pct: u64, hard_max: Option<u64>) -> Option<u64> {
    let usable: Vec<u64> = freqs
        .iter()
        .copied()
        .filter(|freq| hard_max.map_or(true, |max| *freq <= max))
        .collect();
    let top = *usable.iter().max()?;
    let limit = top.saturating_mul(pct) / 100;
    usable.into_iter().rev().find(|freq| *freq <= limit)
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
    legacy_cap_freq(&freqs, pct, mt6789_hard_max_freq())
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
    // LickingT and similar modules own this node while external thermal control
    // is enabled. Two writers here is exactly what causes thermal oscillation.
    if cfg().external_thermal {
        return;
    }
    if !Path::new("/proc/gpufreq/gpufreq_power_limited").exists() {
        return;
    }

    for knob in GPU_POWER_LIMITED_KNOBS {
        write_lock(&format!("{} {}", knob, value), "/proc/gpufreq/gpufreq_power_limited");
    }
}

/// Thermal-zone / EARA / battery-OC writes are skipped entirely when another
/// module owns thermal policy. This is the single-writer guard for 5.6.5.
fn write_thermal(value: &str, path: &str) {
    if !cfg().external_thermal {
        write_lock(value, path);
    }
}

fn write_thermal_unlock(value: &str, path: &str) {
    if !cfg().external_thermal {
        write_unlock(value, path);
    }
}

/// `cpufreq_power_mode` is written by external thermal modules (LickingT sets it
/// to 0 in game mode). Keep the single-writer rule here too.
fn write_power_mode(value: &str) {
    if !cfg().external_thermal {
        write_lock(value, "/proc/cpufreq/cpufreq_power_mode");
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
    write_power_mode("1");
    apply_gpu_opp_limit(Some(0), "-1", None);
    write_lock("1", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("0");
    
    write_thermal("stop 0", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_thermal("1", "/sys/kernel/eara_thermal/enable");
    write_unlock("1", "/sys/kernel/fpsgo/fbt/thrm_enable");
    write_unlock("65", "/sys/kernel/fpsgo/fbt/thrm_temp_th");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu");
    for path in glob::glob("/sys/class/thermal/thermal_zone*/mode").into_iter().flatten().flatten() {
        if let Some(p_str) = path.to_str() {
            write_thermal_unlock("enabled", p_str);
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
    write_power_mode("3");
    if dynamic_gpu_owner() {
        // ThermalCore owns the OPP index while the dynamic toggle is on; only
        // publish the ceiling it must respect.
        publish_gpu_ceiling(gpu_cap_percent().unwrap_or(100));
    } else {
        apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", performance_gpu_cap());
    }
    write_lock("0", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("1");
    
    write_thermal("stop 1", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_thermal("0", "/sys/kernel/eara_thermal/enable");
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
            write_thermal_unlock("disabled", p_str);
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
    // stay pinned at cpuinfo_max_freq. Sustained gaming then lowers the
    // ceiling to ~90% instead of pinning every core at the absolute max.
    setgamefreqppm();
    setgov("performance");
    if cfg().sustained_gaming {
        apply_sustained_cpu_cap(90);
    }
}

pub fn mediatek_powersave() {
    apply_ppm_policy_status("1");
    write_lock("2", "/sys/kernel/fpsgo/common/force_onoff");
    write_lock("1", "/sys/module/sspm_v3/holders/ged/parameters/is_GED_KPI_enabled");
    write_lock("0", "/sys/devices/platform/boot_dramboost/dramboost/dramboost");
    write_lock("0", "/proc/cpufreq/cpufreq_cci_mode");
    write_power_mode("1");
    apply_gpu_opp_limit(Some(0), "-1", None);
    write_lock("1", "/sys/devices/system/cpu/eas/enable");
    apply_gpu_power_limited("0");
    
    write_thermal("stop 0", "/proc/mtk_batoc_throttling/battery_oc_protect_stop");
    write_thermal("1", "/sys/kernel/eara_thermal/enable");
    write_unlock("1", "/sys/kernel/fpsgo/fbt/thrm_enable");
    write_unlock("65", "/sys/kernel/fpsgo/fbt/thrm_temp_th");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu");
    write_unlock("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu");
    for path in glob::glob("/sys/class/thermal/thermal_zone*/mode").into_iter().flatten().flatten() {
        if let Some(p_str) = path.to_str() {
            write_thermal_unlock("enabled", p_str);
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

/// True when this kernel has a `gpufreqv2` table that ThermalCore can drive.
fn gpu_opp_supported() -> bool {
    Path::new("/proc/gpufreqv2/gpu_working_opp_table").exists()
}

/// True when ThermalCore should own the GPU OPP index. The ThermalCore toggle
/// must also be on; otherwise the service is not running and nobody would apply
/// the ceiling.
fn dynamic_gpu_owner() -> bool {
    cfg().dynamic_gpu_cap && cfg().thermalcore && gpu_opp_supported()
}

/// Publish the effective GPU ceiling (50-100%) for ThermalCore.
///
/// The file is optional: a missing or invalid value means "no cap", so a stale
/// toggle can never keep the GPU pinned low. It lives in the root-only config
/// directory rather than the app-writable `API` folder.
fn publish_gpu_ceiling(pct: u64) {
    let pct = pct.clamp(50, 100);
    if let Some(parent) = Path::new(GPU_CEILING_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::write(GPU_CEILING_PATH, format!("{pct}\n")) {
        Ok(()) => {
            let _ = fs::set_permissions(GPU_CEILING_PATH, fs::Permissions::from_mode(0o644));
            log_debug("gpu", &format!("published dynamic ceiling={pct}"));
        }
        Err(e) => log_warn("gpu", &format!("failed to publish dynamic ceiling: {e}")),
    }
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
    let raw = value.trim();
    if raw.eq_ignore_ascii_case("default") {
        let ceiling = gpu_cap_percent().unwrap_or(100);
        if dynamic_gpu_owner() {
            publish_gpu_ceiling(ceiling);
        } else {
            apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", performance_gpu_cap());
        }
        return;
    }
    let cap = raw
        .trim_end_matches('%')
        .parse::<u64>()
        .ok()
        .filter(|pct| (50..=100).contains(pct));
    let effective = with_soc_ceiling(effective_gpu_cap(cap));
    if dynamic_gpu_owner() {
        publish_gpu_ceiling(effective.unwrap_or(100));
    } else {
        apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", effective);
    }
}

/// Apply the Dynamic GPU Cap toggle immediately.
///
/// Enabling hands the OPP index to ThermalCore and publishes the current
/// ceiling. Disabling removes the coordination file and restores the static
/// cap right away so the GPU cannot stay at a ThermalCore-chosen index.
pub fn mediatek_apply_dynamic_gpu_cap(value: &str) {
    let enable = matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    );
    if enable {
        // The value passed by the UI is authoritative. Do not re-read the
        // toggle here: the config write and this call are separate async
        // commands, so the file may still hold the old value.
        if cfg().thermalcore && gpu_opp_supported() {
            if get_curprofile() == "1" {
                publish_gpu_ceiling(gpu_cap_percent().unwrap_or(100));
            }
        } else {
            // No ThermalCore or no gpufreqv2 table: keep the static cap so the
            // toggle cannot silently disable GPU limiting.
            restore_static_gpu_cap();
        }
        return;
    }
    let _ = fs::remove_file(GPU_CEILING_PATH);
    restore_static_gpu_cap();
}

/// Re-apply the static GPU cap in the Performance profile, bypassing the
/// dynamic-owner check. Used when the dynamic toggle is turned off; the config
/// write and this call race, so the config value must not be trusted here.
fn restore_static_gpu_cap() {
    if get_curprofile() != "1" {
        return;
    }
    apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", performance_gpu_cap());
}

/// Apply the Sustained Gaming toggle immediately when the Performance profile
/// is active. In other profiles the change takes effect on the next game.
pub fn mediatek_apply_sustained(value: &str) {
    if get_curprofile() != "1" {
        return;
    }
    let enable = matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    );
    if enable {
        crate::utils::freq::apply_sustained_cpu_cap(90);
    } else {
        setgamefreqppm();
    }
    mediatek_apply_gpu_cap("default");
}

#[cfg(test)]
mod tests {
    use super::{
        cap_index_for, legacy_cap_freq, parse_gpufreqv2_opp, MT6789_MAX_GPU_FREQ_KHZ,
    };

    // Ascending, matching `gpufreqv2_opps()`.
    const OPPS: [(i32, u64); 6] = [
        (5, 1_300_000),
        (4, 1_400_000),
        (3, 1_500_000),
        (2, 1_650_000),
        (1, 1_700_000),
        (0, 1_750_000),
    ];

    #[test]
    fn soc_hard_max_moves_the_ceiling_reference() {
        // Without the clamp, 100% selects the real top OPP.
        assert_eq!(cap_index_for(&OPPS, 100, None), Some(0));
        // MT6789: 1750/1700 are not selectable, so 100% is 1650 MHz.
        assert_eq!(
            cap_index_for(&OPPS, 100, Some(MT6789_MAX_GPU_FREQ_KHZ)),
            Some(2)
        );
        // 90% of 1650 is 1485 MHz, so the highest row below it is 1400.
        assert_eq!(
            cap_index_for(&OPPS, 90, Some(MT6789_MAX_GPU_FREQ_KHZ)),
            Some(4)
        );
        // A limit above the real top changes nothing.
        assert_eq!(cap_index_for(&OPPS, 100, Some(2_000_000)), Some(0));
        // A limit below every row is refused instead of guessing.
        assert_eq!(cap_index_for(&OPPS, 100, Some(100_000)), None);
    }

    #[test]
    fn legacy_table_respects_the_soc_hard_max() {
        let freqs = [1_400_000u64, 1_500_000, 1_650_000, 1_700_000, 1_750_000];
        assert_eq!(legacy_cap_freq(&freqs, 100, None), Some(1_750_000));
        assert_eq!(
            legacy_cap_freq(&freqs, 100, Some(MT6789_MAX_GPU_FREQ_KHZ)),
            Some(1_650_000)
        );
        assert_eq!(
            legacy_cap_freq(&freqs, 90, Some(MT6789_MAX_GPU_FREQ_KHZ)),
            Some(1_400_000)
        );
    }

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
