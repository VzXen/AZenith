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

//! Short-lived game launch boost.
//!
//! The Performance profile already pins maximum clocks, but options such as
//! Sustained Gaming, a GPU ceiling, or Dynamic GPU Cap intentionally lower that
//! ceiling. The first seconds of a session are bursty (asset streaming, shader
//! compilation), so this module lifts those ceilings for a configurable window
//! and then lets the normal profile take over again.
//!
//! A second, independent toggle performs a one-shot memory compaction and I/O
//! queue burst at the same moment. Both halves only act in Auto Mode while a
//! game is running in the Performance profile, so a manual choice is never
//! overridden.

use crate::core::{DaemonContext, ProfileMode};
use crate::log_info;
use crate::shell::systemv;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn profilesettings(args: &str) {
    let _ = systemv(&format!("sys.azenith-profilesettings {args}"));
}

/// Start the boost for a newly detected game session. Called right after the
/// Performance profile was applied, so the caller has already verified that a
/// game is running and that Auto Mode owns the profile.
pub fn maybe_start(ctx: &mut DaemonContext) {
    if ctx.config.disable_tweak {
        return;
    }
    if !ctx.config.auto_mode || crate::profile::is_manual_mode(ctx) {
        return;
    }
    if ctx.profile.cur_mode != ProfileMode::PerformanceProfile {
        return;
    }
    let Some(game) = ctx.game.gamestart.clone() else {
        return;
    };
    if ctx.boost.last_game.as_deref() == Some(game.as_str()) {
        return;
    }

    let clock = ctx.config.launch_boost;
    let memio = ctx.config.launch_mem_io;
    // Remember the session even when both toggles are off so a later config
    // reload mid-game does not start a boost that was not wanted at launch.
    ctx.boost.last_game = Some(game.clone());
    if !clock && !memio {
        return;
    }

    let seconds = ctx.config.launch_boost_duration.clamp(5, 120) as u64;
    ctx.boost.active = true;
    ctx.boost.deadline_ms = now_ms() + seconds.saturating_mul(1_000);
    ctx.boost.game = Some(game.clone());

    if clock {
        profilesettings("LaunchBoost on");
        ctx.boost.clock_active = true;
    }
    if memio {
        profilesettings("LaunchMemIo on");
        ctx.boost.memio_active = true;
    }

    log_info!(
        "boost",
        "launch boost started game={} seconds={} clock={} memio={}",
        game,
        seconds,
        clock,
        memio
    );
}

fn end(ctx: &mut DaemonContext, reason: &str) {
    stop_clock(ctx);
    if ctx.boost.memio_active {
        profilesettings("LaunchMemIo off");
        ctx.boost.memio_active = false;
    }
    ctx.boost.active = false;
    ctx.boost.game = None;
    ctx.boost.deadline_ms = 0;
    log_info!("boost", "launch boost ended reason={}", reason);
}

/// Restore the clock ceiling the active session should have. `LaunchBoost off`
/// re-applies the global Performance caps; the per-game GPU ceiling (if one is
/// configured) then has to win again, exactly like a normal profile apply.
fn stop_clock(ctx: &mut DaemonContext) {
    if !ctx.boost.clock_active {
        return;
    }
    profilesettings("LaunchBoost off");
    ctx.boost.clock_active = false;
    if ctx.profile.cur_mode == ProfileMode::PerformanceProfile && ctx.game.gamestart.is_some() {
        crate::profile::apply_per_app_hardware(ctx);
    }
}

/// End the window early when the session, profile, mode or guard makes the
/// boost invalid, or when the configured duration elapsed.
pub fn tick(ctx: &mut DaemonContext) {
    // A closed session must not block a later relaunch of the same game.
    if ctx.game.gamestart.is_none() {
        ctx.boost.last_game = None;
    }
    if !ctx.boost.active {
        return;
    }

    // A toggle switched off mid-window only cancels its own half instead of
    // waiting for the deadline.
    if ctx.boost.clock_active && !ctx.config.launch_boost {
        stop_clock(ctx);
        log_info!("boost", "clock boost cancelled by config");
    }
    if ctx.boost.memio_active && !ctx.config.launch_mem_io {
        profilesettings("LaunchMemIo off");
        ctx.boost.memio_active = false;
        log_info!("boost", "memory/I/O boost cancelled by config");
    }
    if !ctx.boost.clock_active && !ctx.boost.memio_active {
        end(ctx, "disabled");
        return;
    }

    let now = now_ms();
    let manual = crate::profile::is_manual_mode(ctx);
    let expired = now >= ctx.boost.deadline_ms;
    let game_gone = ctx.game.gamestart.is_none();
    let mode_off = manual || !ctx.config.auto_mode;
    let profile_left = ctx.profile.cur_mode != ProfileMode::PerformanceProfile;
    let tweak_off = ctx.config.disable_tweak;

    if !(expired || game_gone || mode_off || profile_left || ctx.guard.tripped || tweak_off) {
        return;
    }

    let reason = if expired {
        "expired"
    } else if game_gone {
        "game_ended"
    } else if ctx.guard.tripped {
        "guard"
    } else if mode_off {
        "mode_changed"
    } else if tweak_off {
        "tweaks_disabled"
    } else {
        "profile_changed"
    };
    end(ctx, reason);
}

/// Poll timeout hint so the loop wakes when the boost window expires instead
/// of sleeping through it. The daemon already caps idle polls at 5 s, so the
/// result never exceeds that.
pub fn poll_timeout_ms(ctx: &DaemonContext) -> Option<i32> {
    if !ctx.boost.active {
        return None;
    }
    let now = now_ms();
    if now >= ctx.boost.deadline_ms {
        return Some(0);
    }
    Some((ctx.boost.deadline_ms - now).min(5_000) as i32)
}
