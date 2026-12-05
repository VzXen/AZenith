// Copyright (C) 2026-2027 Zexshia
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Automatic performance guard.
//!
//! Auto mode pins a running game to the Performance profile. On a hot or
//! nearly-empty battery that is the worst time to keep every core and the GPU
//! at maximum, so this module samples the SoC sensors and drops the game to
//! Balanced when the configured limits are crossed. Once the device cools
//! down (with hysteresis, so it does not flap) the normal game block restores
//! Performance.
//!
//! The guard only reads sensors and changes the profile; it never touches the
//! thermal nodes itself, so it is safe alongside `external_thermal` and
//! ThermalCore.

use crate::core::{DaemonContext, ProfileMode};
use crate::log_info;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// How often the sensors are read. The daemon loop can wake on every inotify
/// event, and thermal zones do not change fast enough to justify more.
const SAMPLE_INTERVAL_MS: u64 = 5_000;
/// Release a few degrees below the trip point so the profile does not bounce.
const HYSTERESIS_C: i32 = 3;
/// Battery release margin in percent.
const HYSTERESIS_BATTERY: i32 = 5;
/// Do not re-trip immediately after a release; gives the profile time to settle.
const RETRIP_COOLDOWN_MS: u64 = 15_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardAction {
    None,
    /// The guard just tripped; the caller should apply Balanced.
    Trip(&'static str),
    /// The guard released; the caller should let Performance be restored.
    Release,
    /// The guarded game ended while tripped; per-game overrides must be
    /// restored even though the profile is already Balanced.
    SessionEnded,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn read_i64(path: &Path) -> Option<i64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
}

/// Normalize the units kernels use for thermal zones: milli-°C, deci-°C or
/// plain °C. Values outside a plausible device range are discarded.
fn normalize_temp(raw: i64) -> Option<i32> {
    if raw <= 0 {
        return None;
    }
    let celsius = if raw > 2_000 {
        raw / 1_000
    } else if raw > 200 {
        raw / 10
    } else {
        raw
    };
    if (10..=120).contains(&celsius) {
        Some(celsius as i32)
    } else {
        None
    }
}

/// Hottest CPU/SoC/GPU zone. Deliberately excludes charger, camera and other
/// unrelated zones that can report bogus values, and ignores negative readings
/// from disconnected sensors.
fn read_soc_temp_c() -> Option<i32> {
    let base = Path::new("/sys/class/thermal");
    let entries = fs::read_dir(base).ok()?;
    let mut best: Option<i32> = None;
    let mut fallback: Option<i32> = None;

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let Ok(kind) = fs::read_to_string(entry.path().join("type")) else {
            continue;
        };
        let kind = kind.trim().to_lowercase();
        let Some(raw) = read_i64(&entry.path().join("temp")) else {
            continue;
        };
        let Some(celsius) = normalize_temp(raw) else {
            continue;
        };

        let targeted = kind.contains("cpu")
            || kind.contains("soc")
            || kind.contains("gpu")
            || kind.contains("tjmax");
        if targeted {
            best = Some(best.map_or(celsius, |current| current.max(celsius)));
        } else if kind.contains("ap_ntc") {
            fallback = Some(fallback.map_or(celsius, |current| current.max(celsius)));
        }
    }

    best.or(fallback)
}

fn read_battery(ctx: &DaemonContext) -> (i32, bool) {
    let capacity = read_i64(Path::new("/sys/class/power_supply/battery/capacity"))
        .map(|v| v as i32)
        .filter(|v| (0..=100).contains(v))
        .unwrap_or(ctx.current_system_cache.battery_level);

    let status = fs::read_to_string("/sys/class/power_supply/battery/status").unwrap_or_default();
    let status = status.trim().to_lowercase();
    let charging = if status.is_empty() {
        ctx.current_system_cache.is_charging != 0
    } else {
        status.starts_with("charging") || status.starts_with("full")
    };

    (capacity, charging)
}

/// Sample the sensors and decide whether the guard should act.
pub fn evaluate(ctx: &mut DaemonContext) -> GuardAction {
    let now = now_ms();
    let manual = ctx.prev_ai_state_str() == "0";
    let in_game = ctx.game.gamestart.is_some();

    // A new/resumed game session must not inherit a previous session's hold:
    // let the normal game block apply its per-app options once, then the next
    // sensor sample can trip again if the device is still hot.
    let current_game = ctx.game.gamestart.clone();
    if ctx.guard.last_game != current_game {
        let was_tripped = ctx.guard.tripped;
        ctx.guard.last_game = current_game.clone();
        if was_tripped {
            ctx.guard.tripped = false;
            ctx.guard.last_release_ms = 0;
            return match current_game {
                Some(_) if !manual => GuardAction::Release,
                None if !manual => GuardAction::SessionEnded,
                _ => GuardAction::None,
            };
        }
    }

    if !in_game {
        if ctx.guard.tripped {
            ctx.guard.tripped = false;
            ctx.guard.last_release_ms = now;
            // The guard kept the per-game renderer/refresh/DND in place while
            // it held Balanced; with the session gone, restore them now.
            if !manual {
                return GuardAction::SessionEnded;
            }
        }
        return GuardAction::None;
    }

    let enabled = ctx.config.thermal_guard && ctx.config.auto_mode && !manual;
    if !enabled {
        if ctx.guard.tripped {
            ctx.guard.tripped = false;
            ctx.guard.last_release_ms = now;
            // Guard turned off mid-game: let the game block reapply Performance.
            if !manual {
                return GuardAction::Release;
            }
        }
        return GuardAction::None;
    }

    if now.saturating_sub(ctx.guard.last_sample_ms) < SAMPLE_INTERVAL_MS {
        return GuardAction::None;
    }
    ctx.guard.last_sample_ms = now;

    let temp = read_soc_temp_c();
    let (battery, charging) = read_battery(ctx);
    ctx.guard.last_temp_c = temp.unwrap_or(-1);
    ctx.guard.last_battery = battery;
    ctx.guard.last_charging = charging;

    let temp_limit = ctx.config.thermal_guard_temp.clamp(30, 90);
    let battery_limit = ctx.config.thermal_guard_battery.clamp(1, 60);
    let temp_trip = temp.map(|t| t >= temp_limit).unwrap_or(false);
    let battery_trip = battery >= 0 && !charging && battery <= battery_limit;

    if !ctx.guard.tripped {
        // Only modulate an active Performance profile; anything else is
        // already cheaper than what the guard would apply.
        if ctx.profile.cur_mode != ProfileMode::PerformanceProfile {
            return GuardAction::None;
        }
        if ctx.guard.last_release_ms > 0
            && now.saturating_sub(ctx.guard.last_release_ms) < RETRIP_COOLDOWN_MS
        {
            return GuardAction::None;
        }

        if temp_trip {
            ctx.guard.tripped = true;
            return GuardAction::Trip(if battery_trip {
                "temperature and battery limits reached"
            } else {
                "temperature limit reached"
            });
        }
        if battery_trip {
            ctx.guard.tripped = true;
            return GuardAction::Trip("battery limit reached");
        }
    } else {
        // An unreadable temperature must not keep the game pinned to Balanced
        // forever; the battery rule still has its own hysteresis.
        let temp_safe = temp.map(|t| t <= temp_limit - HYSTERESIS_C).unwrap_or(true);
        let battery_safe =
            battery < 0 || charging || battery > battery_limit + HYSTERESIS_BATTERY;

        if temp_safe && battery_safe {
            ctx.guard.tripped = false;
            ctx.guard.last_release_ms = now;
            log_info!(
                "guard",
                "limits cleared temp={} battery={} charging={}",
                ctx.guard.last_temp_c,
                battery,
                charging
            );
            return GuardAction::Release;
        }
    }

    GuardAction::None
}
