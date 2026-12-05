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

/// Requested GPU ceiling. New values are MHz so the UI can select an exact OPP
/// step; 50-100 are still accepted as percentages for configs written before
/// 5.7.0 and for the sustained-gaming floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuCap {
    Mhz(u64),
    Percent(u64),
}

fn parse_gpu_cap(raw: &str) -> Option<GpuCap> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.eq_ignore_ascii_case("disabled")
        || raw.eq_ignore_ascii_case("default")
    {
        return None;
    }
    let is_pct = raw.ends_with('%');
    let raw = raw.trim_end_matches('%').trim();
    let raw = raw
        .strip_suffix("MHz")
        .or_else(|| raw.strip_suffix("mhz"))
        .unwrap_or(raw)
        .trim();
    let value = raw.parse::<u64>().ok()?;
    if is_pct || (50..=100).contains(&value) {
        Some(GpuCap::Percent(value.clamp(50, 100)))
    } else if value > 100 {
        Some(GpuCap::Mhz(value))
    } else {
        None
    }
}

/// Apply the sustained-gaming floor on top of a requested ceiling.
///
/// The static/per-game cap is a ceiling; sustained gaming may only lower it.
/// 80% GPU is enough to keep Mali-G57 MC2 from cooking itself over long UE4
/// sessions while still leaving headroom for frame-time spikes.
fn effective_gpu_cap(base: Option<GpuCap>) -> Option<GpuCap> {
    if !cfg().sustained_gaming {
        return base;
    }
    Some(match base {
        Some(GpuCap::Mhz(mhz)) => GpuCap::Mhz(mhz.saturating_mul(80) / 100),
        Some(GpuCap::Percent(pct)) => GpuCap::Percent(pct.min(80)),
        None => GpuCap::Percent(80),
    })
}

/// Global ceiling for the Performance profile, after the sustained floor.
fn performance_gpu_cap() -> Option<GpuCap> {
    effective_gpu_cap(parse_gpu_cap(&cfg().gpu_cap))
}

/// Highest OPP index at or below the requested ceiling. MHz values match an
/// exact table step; percentages are resolved against the real table top.
fn cap_index_for(opps: &[(i32, u64)], cap: GpuCap) -> Option<i32> {
    let top = opps.iter().map(|(_, freq)| *freq).max()?;
    let limit = match cap {
        GpuCap::Mhz(mhz) => mhz.saturating_mul(1000),
        GpuCap::Percent(pct) => top.saturating_mul(pct.clamp(50, 100)) / 100,
    };
    opps.iter()
        .rev()
        .find(|(_, freq)| *freq <= limit)
        .or_else(|| opps.first())
        .map(|(idx, _)| *idx)
}

/// Highest OPP at or below the requested ceiling, using the real OPP index the
/// kernel expects. `None` when the table is unavailable/invalid.
fn gpufreqv2_cap_index(cap: GpuCap) -> Option<i32> {
    cap_index_for(&gpufreqv2_opps(), cap)
}

/// Frequency at or below the requested ceiling.
fn legacy_cap_freq(freqs: &[u64], cap: GpuCap) -> Option<u64> {
    let top = *freqs.iter().max()?;
    let limit = match cap {
        GpuCap::Mhz(mhz) => mhz.saturating_mul(1000),
        GpuCap::Percent(pct) => top.saturating_mul(pct.clamp(50, 100)) / 100,
    };
    freqs.iter().rev().find(|freq| **freq <= limit).copied()
}

/// Frequency from the legacy `gpufreq_opp_dump` table at or below the ceiling.
fn gpufreq_legacy_cap_freq(cap: GpuCap) -> Option<u64> {
    let content = fs::read_to_string("/proc/gpufreq/gpufreq_opp_dump").ok()?;
    let mut freqs: Vec<u64> = content
        .lines()
        .filter_map(|line| {
            let pos = line.find("freq = ")?;
            first_int(&line[pos + 7..]).map(|v| v as u64)
        })
        .collect();
    freqs.sort_unstable();
    legacy_cap_freq(&freqs, cap)
}

/// GPU OPP: `/proc/gpufreq` (legacy) or `/proc/gpufreqv2` (newer).
/// `max_freq` `None` means the `gpufreq_opp_freq` node is intentionally skipped.
/// `cap` optionally lowers the ceiling; when it cannot be resolved the existing
/// target is kept instead of writing a guessed value.
fn apply_gpu_opp_limit(max_freq: Option<u64>, fix_index: &str, cap: Option<GpuCap>) {
    if Path::new("/proc/gpufreq").exists() {
        let target = match cap {
            Some(cap) => gpufreq_legacy_cap_freq(cap).or_else(|| {
                max_freq.map(|freq| match cap {
                    GpuCap::Mhz(mhz) => mhz.saturating_mul(1000).min(freq),
                    GpuCap::Percent(pct) => freq.saturating_mul(pct) / 100,
                })
            }),
            None => max_freq,
        };
        if let Some(freq) = target {
            write_lock(&freq.to_string(), "/proc/gpufreq/gpufreq_opp_freq");
        }
    } else if Path::new("/proc/gpufreqv2").exists() {
        let target_index = match cap {
            Some(cap) => gpufreqv2_cap_index(cap)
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
        publish_gpu_ceiling(performance_gpu_cap());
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

/// Top GPU frequency from the real OPP table, in MHz.
fn gpu_table_top_mhz() -> Option<u64> {
    gpufreqv2_opps().last().map(|(_, freq)| freq / 1000)
}

/// Publish the effective GPU ceiling in MHz for ThermalCore.
///
/// MHz is used so a selected OPP step is honored exactly; legacy percentage
/// caps are converted against the real table top. The file is optional: a
/// missing or invalid value means "no cap", so a stale toggle can never keep
/// the GPU pinned low. It lives in the root-only config directory rather than
/// the app-writable `API` folder.
fn publish_gpu_ceiling(cap: Option<GpuCap>) {
    let top = gpu_table_top_mhz();
    // Prefer an absolute MHz value. When the table cannot be read, fall back to
    // the legacy percentage form so we never leave a stale ceiling behind.
    let value = match cap {
        Some(GpuCap::Mhz(mhz)) => mhz.to_string(),
        Some(GpuCap::Percent(pct)) => top
            .map(|top| (top.saturating_mul(pct) / 100).to_string())
            .unwrap_or_else(|| pct.to_string()),
        None => top.map(|top| top.to_string()).unwrap_or_else(|| "100".to_string()),
    };
    if let Some(parent) = Path::new(GPU_CEILING_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::write(GPU_CEILING_PATH, format!("{value}\n")) {
        Ok(()) => {
            let _ = fs::set_permissions(GPU_CEILING_PATH, fs::Permissions::from_mode(0o644));
            log_debug("gpu", &format!("published dynamic ceiling={value}"));
        }
        Err(e) => log_warn("gpu", &format!("failed to publish dynamic ceiling: {e}")),
    }
}

/// Apply a new GPU cap value immediately.
///
/// The UI passes `"Disabled"`, an exact clock such as `"1650"`, or a legacy
/// percentage such as `"80"`; anything unparseable is treated as disabled.
/// Only the Performance profile pins the GPU, so Balanced/Powersave are
/// intentionally left untouched and keep their dynamic scaling.
pub fn mediatek_apply_gpu_cap(value: &str) {
    if get_curprofile() != "1" {
        return;
    }
    let raw = value.trim();
    if raw.eq_ignore_ascii_case("default") {
        let cap = performance_gpu_cap();
        if dynamic_gpu_owner() {
            publish_gpu_ceiling(cap);
        } else {
            apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", cap);
        }
        return;
    }
    let effective = effective_gpu_cap(parse_gpu_cap(raw));
    if dynamic_gpu_owner() {
        publish_gpu_ceiling(effective);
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
                publish_gpu_ceiling(performance_gpu_cap());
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

/// Lift (or re-apply) the GPU ceiling for the game launch boost.
///
/// The boost starts after the Performance profile is active, so this only runs
/// for a running game. With Dynamic GPU Cap enabled the ceiling file is raised
/// to the real table top and ThermalCore may drive the highest OPP; otherwise the
/// fixed OPP index is pinned to maximum. Disabling goes through the normal
/// `default` path so the user's GPU cap and sustained setting win again.
pub fn mediatek_launch_gpu_boost(enable: bool) {
    if get_curprofile() != "1" {
        return;
    }
    if enable {
        if dynamic_gpu_owner() {
            publish_gpu_ceiling(None);
        } else {
            apply_gpu_opp_limit(get_mtk_gpu_max_freq(), "0", None);
        }
    } else {
        mediatek_apply_gpu_cap("default");
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cap_index_for, legacy_cap_freq, parse_gpufreqv2_opp, parse_gpu_cap, GpuCap,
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
    fn parses_mhz_and_legacy_percent() {
        assert_eq!(parse_gpu_cap("1650"), Some(GpuCap::Mhz(1650)));
        assert_eq!(parse_gpu_cap("1750MHz"), Some(GpuCap::Mhz(1750)));
        assert_eq!(parse_gpu_cap("1003"), Some(GpuCap::Mhz(1003)));
        // 5.6.x values stay valid.
        assert_eq!(parse_gpu_cap("80"), Some(GpuCap::Percent(80)));
        assert_eq!(parse_gpu_cap("80%"), Some(GpuCap::Percent(80)));
        assert_eq!(parse_gpu_cap("Disabled"), None);
        assert_eq!(parse_gpu_cap("default"), None);
        assert_eq!(parse_gpu_cap("0"), None);
    }

    #[test]
    fn mhz_ceiling_selects_the_exact_opp() {
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(1750)), Some(0));
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(1700)), Some(1));
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(1650)), Some(2));
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(1500)), Some(3));
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(1450)), Some(4));
        // 80% of the 1750 top is 1400.
        assert_eq!(cap_index_for(&OPPS, GpuCap::Percent(80)), Some(4));
        // A ceiling above the top keeps the top OPP.
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(3000)), Some(0));
        // A ceiling below every row falls back to the lowest step.
        assert_eq!(cap_index_for(&OPPS, GpuCap::Mhz(100)), Some(5));
    }

    #[test]
    fn legacy_table_respects_mhz_and_percent() {
        let freqs = [
            1_003_000u64,
            1_300_000,
            1_400_000,
            1_500_000,
            1_650_000,
            1_700_000,
            1_750_000,
        ];
        assert_eq!(legacy_cap_freq(&freqs, GpuCap::Mhz(1650)), Some(1_650_000));
        assert_eq!(legacy_cap_freq(&freqs, GpuCap::Mhz(1003)), Some(1_003_000));
        assert_eq!(
            legacy_cap_freq(&freqs, GpuCap::Percent(80)),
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
