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

//! Profile application.

use crate::sysprop::{get_into, set};
use crate::fileops;
use crate::config::refresh_rate::{apply_dynamic_refresh_rate, get_current_refresh_rate};
use crate::core::{
    DaemonContext, GameConfig, ProfileMode,
    SystemStateCache, GAME_INFO, GAME_INFO_APP, DAEMON_STATE_FILE, PROFILE_MODE, PROFILE_MODE_APP,
};
use crate::{IS_DEFAULT, IS_FALSE, IS_TRUE};
use crate::config::state::save_daemon_state;
use crate::io::write2file;
use crate::log_info;
use crate::monitor::get_visible_package;
use crate::preload::GamePreload;
use crate::proc::uidof;
use crate::shell::systemv;
use crate::util::{notify, toast};

use std::ffi::CString;
use std::fs;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::thread;

// ---------------------------------------------------------------------------
// Function pointers (mirroring utility.c)
// ---------------------------------------------------------------------------
static GET_SCREENSTATE: std::sync::OnceLock<Box<dyn Fn(&SystemStateCache) -> bool + Send + Sync>> = std::sync::OnceLock::new();
static GET_LOW_POWER_STATE: std::sync::OnceLock<Box<dyn Fn(&SystemStateCache) -> bool + Send + Sync>> = std::sync::OnceLock::new();

pub fn init_screenstate_fn() {
    let _ = GET_SCREENSTATE.set(Box::new(get_screenstate_normal));
    let _ = GET_LOW_POWER_STATE.set(Box::new(get_low_power_state_normal));
}

pub fn get_screenstate(cache: &SystemStateCache) -> bool {
    GET_SCREENSTATE.get().map(|f| f(cache)).unwrap_or(true)
}

pub fn get_low_power_state(cache: &SystemStateCache) -> bool {
    GET_LOW_POWER_STATE.get().map(|f| f(cache)).unwrap_or(false)
}

fn get_screenstate_normal(cache: &SystemStateCache) -> bool {
    cache.screen_awake != 0
}

fn get_low_power_state_normal(cache: &SystemStateCache) -> bool {
    cache.battery_saver != 0
}

// ---------------------------------------------------------------------------
// profile_mode_name
// ---------------------------------------------------------------------------
pub fn profile_mode_name(mode: ProfileMode) -> &'static str {
    mode.name()
}

// ---------------------------------------------------------------------------
// run_profiler (takes ctx for gamestart/pids access)
// ---------------------------------------------------------------------------
pub fn run_profiler(profile: i32, _ctx: &DaemonContext) {
    crate::module::is_kanged();

    let _ = write2file(PROFILE_MODE, false, false, &format!("{profile}\n"));
    let _ = write2file(PROFILE_MODE_APP, false, false, &format!("{profile}\n"));

    let _ = systemv(&format!("sys.azenith-profilesettings {profile}"));
}

// ---------------------------------------------------------------------------
// update_game_info (writes gameinfo independent of profile / manual mode)
// ---------------------------------------------------------------------------
pub fn update_game_info(ctx: &DaemonContext) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as libc::time_t;
    let time_str = unsafe {
        let mut tm = std::mem::zeroed::<libc::tm>();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            String::from("00:00:00")
        } else {
            let mut buf = [0u8; 16];
            let fmt = CString::new("%H:%M:%S").unwrap();
            libc::strftime(
                buf.as_mut_ptr(),
                buf.len(),
                fmt.as_ptr(),
                &mut tm as *mut libc::tm,
            );
            std::ffi::CStr::from_ptr(buf.as_ptr())
                .to_string_lossy()
                .into_owned()
        }
    };

    let gamestart = ctx.game.gamestart.as_deref().unwrap_or("");
    let main_pid = if ctx.game.game_pid_count > 0 { ctx.game.game_pids[0] } else { 0 };
    let uid = uidof(main_pid);

    if !gamestart.is_empty() {
        let _ = write2file(GAME_INFO, false, false, &format!("{} {} {}\nTime: {}\n", gamestart, main_pid, uid, time_str));
        let _ = write2file(GAME_INFO_APP, false, false, &format!("{} {} {}\nTime: {}\n", gamestart, main_pid, uid, time_str));
    } else {
        let _ = write2file(GAME_INFO, false, false, &format!("NULL 0 0\nTime: {}\n", time_str));
        let _ = write2file(GAME_INFO_APP, false, false, &format!("NULL 0 0\nTime: {}\n", time_str));
    }
}

// ---------------------------------------------------------------------------
// is_manual_mode (mirrors C profiles.c: AIenabled "0" = manual, "1" = auto)
// ---------------------------------------------------------------------------
pub fn is_manual_mode(ctx: &DaemonContext) -> bool {
    ctx.prev_ai_state_str() == "0"
}

// ---------------------------------------------------------------------------
// apply_per_app_hardware
// ---------------------------------------------------------------------------
/// Applies per-game hardware overrides that must run *after* the global
/// profile (GPU ceiling and FPSGO). The profiler reads its own config for the
/// global values, so `default` means "re-apply the global ceiling".
pub fn apply_per_app_hardware(ctx: &DaemonContext) {
    if !IS_DEFAULT!(ctx.opts_gpu_cap()) {
        let _ = systemv(&format!(
            "sys.azenith-profilesettings SetGpuCap {}",
            ctx.opts_gpu_cap()
        ));
    }
    if !IS_DEFAULT!(ctx.opts_fpsgo()) {
        let _ = systemv(&format!(
            "sys.azenith-profilesettings SetFpsgo {}",
            ctx.opts_fpsgo()
        ));
    }
}

// ---------------------------------------------------------------------------
// show_sidepanel (mirrors C profiles.c)
// ---------------------------------------------------------------------------
/// Broadcasts a dedicated intent so ZenithReceiver can show the sidepanel
/// overlay for the detected game, without applying a profile or posting a
/// notification.
pub fn show_sidepanel(app_label: &str) {
    let safe_label = crate::util::escape_shell_string(app_label);
    let _ = systemv(&format!(
        "su -c \"am broadcast -a zx.azenith.ACTION_SHOW_SIDEPANEL -n zx.azenith/.receiver.ZenithReceiver --es sidepanel_pkg '{safe_label}' >/dev/null 2>&1\""
    ));
    log_info!("sidepanel", "broadcast action=show app={}", app_label);
}

// ---------------------------------------------------------------------------
// restore_saved_renderer (mirrors C profiles.c)
// ---------------------------------------------------------------------------
/// Restores the renderer saved before a per-game override was applied.
pub fn restore_saved_renderer(ctx: &mut DaemonContext) {
    if ctx.saved_renderer_str().is_empty() {
        return;
    }

    let mut current_now = [0u8; 92];
    let _ = get_into("debug.hwui.renderer", &mut current_now);
    let current_now = unsafe {
        std::ffi::CStr::from_ptr(current_now.as_ptr()).to_string_lossy().into_owned()
    };
    let current_now = if current_now.is_empty() { "default".to_string() } else { current_now };

    if current_now != ctx.saved_renderer_str() {
        log_info!("render", "renderer restored value={}", ctx.saved_renderer_str());
        if ctx.saved_renderer_str() == "default" {
            systemv("sys.azenith-profilesettings setrender default");
            ctx.config.renderer = "default".to_string();
            let _ = archconfig::update(|c| c.renderer = "default".to_string());
        } else {
            systemv(&format!("sys.azenith-profilesettings setrender {}", ctx.saved_renderer_str()));
            let restored = ctx.saved_sys_renderer_str().to_string();
            ctx.config.renderer = restored.clone();
            let _ = archconfig::update(|c| c.renderer = restored);
        }
    }
    ctx.profile.saved_renderer = [0; 92];
    ctx.profile.saved_sys_renderer = [0; 92];
}

// ---------------------------------------------------------------------------
// apply_per_app_overrides
// ---------------------------------------------------------------------------
/// Applies per-app game options: lite mode, DND on gaming, per-game refresh
/// rate and game preload. These are game-specific overrides rather than the
/// profile itself, so they run in BOTH auto and manual mode - per-app options
/// must not be gated by manual mode. Renderer/resolution/PID priority are
/// applied separately in the game block.
pub fn apply_per_app_overrides(ctx: &mut DaemonContext) {
    // lite mode - must be set before run_profiler() because the profile
    // settings binary reads this prop while applying a profile.
    if IS_TRUE!(ctx.opts_perf_lite_mode()) {
        set("sys.azenith.litemode", "1");
    } else if IS_FALSE!(ctx.opts_perf_lite_mode()) {
        set("sys.azenith.litemode", "0");
    } else {
        set("sys.azenith.litemode", if ctx.config.cpu_limit { "1" } else { "0" });
    }

    // DND on gaming
    if ctx.display.saved_zen_mode < 0 {
        ctx.display.saved_zen_mode = ctx.current_system_cache.zen_mode;
    }

    if IS_TRUE!(ctx.opts_dnd_on_gaming()) {
        if ctx.display.saved_zen_mode == 0 {
            systemv("sys.azenith-profilesettings enableDND");
        }
        ctx.dnd_enabled = true;
    } else if !IS_FALSE!(ctx.opts_dnd_on_gaming()) {
        if ctx.config.dnd {
            if ctx.display.saved_zen_mode == 0 {
                systemv("sys.azenith-profilesettings enableDND");
            }
            ctx.dnd_enabled = true;
        }
    }

    // per-game refresh rate
    if !IS_DEFAULT!(ctx.opts_refresh_rate()) {
        let rr: i32 = ctx.opts_refresh_rate().parse().unwrap_or(0);
        if ctx.display.saved_refresh_rate < 0 {
            ctx.display.saved_refresh_rate = get_current_refresh_rate();
        }
        apply_dynamic_refresh_rate(rr);
    }

    // game preload
    let is_preload_active = if !IS_FALSE!(ctx.opts_game_preload()) {
        ctx.config.app_preload
    } else {
        false
    };

    if IS_TRUE!(ctx.opts_game_preload()) || is_preload_active {
        let app_name = ctx.game.active_app_name.as_deref().unwrap_or(ctx.game.gamestart.as_deref().unwrap_or("unknown"));
        notify("Stellarium Preload", &format!("Preloading initiated for: {app_name}"), true, 10000, None);

        let package = ctx.game.gamestart.as_deref().unwrap_or("");
        let mut p_args = PreloadArgs::default();
        let bytes = package.as_bytes();
        let n = bytes.len().min(p_args.package.len() - 1);
        p_args.package[..n].copy_from_slice(&bytes[..n]);
        p_args.package[n] = 0;

        let pkg_for_thread = c_string_from_fixed(&p_args.package);
        thread::spawn(move || {
            GamePreload(pkg_for_thread.to_str().unwrap_or(""));
        });
    }

    // In manual mode no profile is applied, so per-game GPU/FPSGO overrides
    // must be written here. Auto mode applies them after run_profiler(1).
    if is_manual_mode(ctx) {
        apply_per_app_hardware(ctx);
    }
}

// ---------------------------------------------------------------------------
// restore_per_app_overrides
// ---------------------------------------------------------------------------
/// Restores per-app overrides once a game session ends in manual mode (auto
/// mode restores them through apply_balanced_profile / apply_eco_profile).
/// Idempotent: every piece of saved state is cleared as it is restored, so
/// repeated calls are no-ops.
pub fn restore_per_app_overrides(ctx: &mut DaemonContext) {
    let had_refresh = ctx.display.saved_refresh_rate > 0;
    let had_dnd = ctx.dnd_enabled;
    let had_renderer = !ctx.saved_renderer_str().is_empty();

    if had_refresh {
        apply_dynamic_refresh_rate(ctx.display.saved_refresh_rate);
        ctx.display.saved_refresh_rate = -1;
    }

    if had_dnd {
        if ctx.display.saved_zen_mode == 0 {
            systemv("sys.azenith-profilesettings disableDND");
        }
        ctx.dnd_enabled = false;
    }
    ctx.display.saved_zen_mode = -1;

    restore_saved_renderer(ctx);

    // Clear per-game GPU/FPSGO overrides back to the global values.
    let _ = systemv("sys.azenith-profilesettings SetGpuCap default");
    let _ = systemv("sys.azenith-profilesettings SetFpsgo default");

    if had_refresh || had_dnd || had_renderer {
        fileops::remove_file_best_effort(DAEMON_STATE_FILE);
    }
}

// ---------------------------------------------------------------------------
// apply_performance_profile_inner
// ---------------------------------------------------------------------------
pub fn apply_performance_profile_inner(ctx: &mut DaemonContext) {
    toast("Applying Performance Profile");

    let prev_mode = ctx.profile.cur_mode;
    ctx.profile.cur_mode = ProfileMode::PerformanceProfile;
    ctx.need_profile_checkup = false;

    let app_name = ctx.game.active_app_name.as_deref().unwrap_or(ctx.game.gamestart.as_deref().unwrap_or("unknown"));
    let pkg = ctx.game.gamestart.as_deref().unwrap_or("unknown");
    notify("Performance Profile", &format!("Running at {app_name}"), false, 0, None);
    log_info!("profile", "profile changed from={} to=performance app={} pkg={}",
        profile_mode_name(prev_mode), app_name, pkg);

    apply_per_app_overrides(ctx);

    let start = std::time::Instant::now();
    run_profiler(1, ctx);
    let elapsed = start.elapsed().as_secs_f64();
    log_info!("profile", "profile applied name=performance elapsed={:.4}s", elapsed);

    // Per-game GPU ceiling / FPSGO override must win over the global profile.
    apply_per_app_hardware(ctx);

    // Experimental UE4 thread placement, only after the game is running.
    apply_ue4_affinity(ctx);

    save_daemon_state(ctx);
}

// ---------------------------------------------------------------------------
// apply_guard_profile
// ---------------------------------------------------------------------------
/// Balanced transition used by the automatic thermal/battery guard.
///
/// Deliberately not `apply_balanced_profile()`: that restores the saved
/// renderer, refresh rate and DND before a game ends. The guard only wants to
/// lower clocks mid-session, so per-game overrides stay in place and the normal
/// session cleanup still owns their restoration.
pub fn apply_guard_profile(ctx: &mut DaemonContext, reason: &str) {
    if ctx.profile.cur_mode == ProfileMode::BalancedProfile {
        return;
    }

    toast("Thermal guard: applying Balanced profile");

    let prev_mode = ctx.profile.cur_mode;
    ctx.profile.cur_mode = ProfileMode::BalancedProfile;
    ctx.need_profile_checkup = false;

    notify("Performance Guard", reason, false, 0, None);
    log_info!(
        "guard",
        "profile changed from={} to=balanced reason={}",
        profile_mode_name(prev_mode),
        reason
    );

    let start = std::time::Instant::now();
    run_profiler(2, ctx);
    log_info!(
        "guard",
        "profile applied name=balanced elapsed={:.4}s",
        start.elapsed().as_secs_f64()
    );

    save_daemon_state(ctx);
}

// ---------------------------------------------------------------------------
// apply_eco_profile
// ---------------------------------------------------------------------------
pub fn apply_eco_profile(ctx: &mut DaemonContext) {
    if ctx.profile.cur_mode == ProfileMode::EcoMode {
        return;
    }

    toast("Applying Eco Mode");

    let prev_mode = ctx.profile.cur_mode;
    ctx.profile.cur_mode = ProfileMode::EcoMode;
    ctx.need_profile_checkup = false;

    notify("ECO Mode", "System is now at Endurance state", false, 0, None);
    log_info!("profile", "profile changed from={} to=eco reason=low_power", profile_mode_name(prev_mode));

    if ctx.display.saved_refresh_rate > 0 {
        apply_dynamic_refresh_rate(ctx.display.saved_refresh_rate);
        ctx.display.saved_refresh_rate = -1;
    }

    if ctx.dnd_enabled {
        if ctx.display.saved_zen_mode == 0 {
            systemv("sys.azenith-profilesettings disableDND");
        }
        ctx.dnd_enabled = false;
    }
    ctx.display.saved_zen_mode = -1;

    restore_saved_renderer(ctx);

    let start = std::time::Instant::now();
    run_profiler(3, ctx);
    let elapsed = start.elapsed().as_secs_f64();
    log_info!("profile", "profile applied name=eco elapsed={:.4}s", elapsed);

    fileops::remove_file_best_effort(DAEMON_STATE_FILE);
}

// ---------------------------------------------------------------------------
// apply_balanced_profile
// ---------------------------------------------------------------------------
pub fn apply_balanced_profile(ctx: &mut DaemonContext) {
    if ctx.is_initialize_complete && ctx.profile.cur_mode == ProfileMode::BalancedProfile {
        return;
    }

    toast("Applying Balanced Profile");

    let prev_mode = ctx.profile.cur_mode;
    ctx.profile.cur_mode = ProfileMode::BalancedProfile;
    ctx.need_profile_checkup = false;

    notify("Balanced Profile", "System is now at Optimal state", false, 0, None);
    log_info!("profile", "profile changed from={} to=balanced reason={}",
        profile_mode_name(prev_mode),
        if ctx.is_initialize_complete { "idle" } else { "startup" }
    );

    if ctx.display.saved_refresh_rate > 0 {
        apply_dynamic_refresh_rate(ctx.display.saved_refresh_rate);
        ctx.display.saved_refresh_rate = -1;
    }

    if ctx.dnd_enabled {
        if ctx.display.saved_zen_mode == 0 {
            systemv("sys.azenith-profilesettings disableDND");
        }
        ctx.dnd_enabled = false;
    }
    ctx.display.saved_zen_mode = -1;

    restore_saved_renderer(ctx);

    let start = std::time::Instant::now();
    run_profiler(2, ctx);
    let elapsed = start.elapsed().as_secs_f64();
    log_info!("profile", "profile applied name=balanced elapsed={:.4}s", elapsed);

    if !ctx.is_initialize_complete {
        notify("Daemon Info", "Stellarium is running successfully", false, 60000, None);
        ctx.is_initialize_complete = true;
    }

    fileops::remove_file_best_effort(DAEMON_STATE_FILE);
}

// ---------------------------------------------------------------------------
// load_game_config_for_pkg
// ---------------------------------------------------------------------------
pub fn load_game_config_for_pkg(pkg: &str, options: &mut GameConfig) -> bool {
    let _mutex = crate::core::CACHE_MUTEX.get().unwrap().lock().unwrap();
    if let Some(cache_lock) = crate::core::G_GAME_CACHE.get() {
        let cache_vec = cache_lock.read().unwrap();
        for entry in cache_vec.iter() {
            if entry.field_as_str(&entry.package) == pkg {
                *options = entry.clone();
                return true;
            }
        }
    }

    GameConfig::set_field(&mut options.package, pkg);
    GameConfig::set_field(&mut options.perf_lite_mode, "default");
    GameConfig::set_field(&mut options.dnd_on_gaming, "default");
    GameConfig::set_field(&mut options.app_priority, "default");
    GameConfig::set_field(&mut options.game_preload, "default");
    GameConfig::set_field(&mut options.refresh_rate, "default");
    GameConfig::set_field(&mut options.renderer, "default");
    GameConfig::set_field(&mut options.resolution_downscale, "default");
    GameConfig::set_field(&mut options.resolution_fps, "default");
    GameConfig::set_field(&mut options.bypass_charging, "default");
    GameConfig::set_field(&mut options.gpu_cap, "default");
    GameConfig::set_field(&mut options.fpsgo, "default");
    false
}

// ---------------------------------------------------------------------------
// apply_prelaunch_game
// ---------------------------------------------------------------------------
/// Pre-applies per-app configuration (renderer, resolution downscale, refresh
/// rate, lite mode, DND, preload, bypass charging, and Performance Profile in
/// Auto Mode) BEFORE GameSpace launches the game activity (`am start`).
///
/// Because renderer and resolution downscale are applied before the game process
/// starts, `ctx.render.has_applied_renderer` is marked `true` immediately so the
/// daemon skips killing/restarting the app on launch.
pub fn apply_prelaunch_game(ctx: &mut DaemonContext, pkg: &str) {
    let pkg = pkg.trim();
    if pkg.is_empty() {
        return;
    }

    if ctx.game.gamestart.as_deref() != Some(pkg) {
        if let Some(old_gs) = ctx.game.gamestart.clone() {
            if ctx.render.resolution_applied {
                crate::config::resolution::restore_resolution_target(ctx, &old_gs);
            }
        }
    }

    let in_applist = load_game_config_for_pkg(pkg, &mut ctx.opts);
    ctx.game.gamestart = Some(pkg.to_string());
    ctx.game.prelaunched_pkg = Some(pkg.to_string());
    ctx.game.active_app_name = Some(pkg.to_string());
    ctx.game.game_pids = [0; crate::core::MAX_GAME_PIDS];
    ctx.game.game_pid_count = 0;
    ctx.pid_retries = 0;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    ctx.game.prelaunch_until_ms = now_ms + 12_000;

    // 1. Apply per-app renderer & resolution downscale BEFORE the process spawns
    //    so Android starts the activity with the target HWUI backend and game mode
    //    directly without needing `restart_target_app_inner`.
    if !IS_DEFAULT!(ctx.opts_renderer()) {
        let renderer = ctx.opts_renderer().to_string();
        let changed = crate::config::rendering::apply_smart_renderer(
            &renderer,
            &mut ctx.profile.saved_renderer,
            &mut ctx.profile.saved_sys_renderer,
        );
        if changed {
            ctx.config.renderer = renderer;
        }
    }

    if !IS_DEFAULT!(ctx.opts_resolution_downscale()) {
        let downscale = ctx.opts_resolution_downscale().to_string();
        let fps = ctx.opts_resolution_fps().to_string();
        let _ = crate::config::resolution::apply_resolution_target(
            ctx,
            pkg,
            &downscale,
            &fps,
        );
    }
    ctx.render.has_applied_renderer = true;

    // 2. Apply per-app overrides in BOTH Auto Mode and Manual Mode.
    let manual = is_manual_mode(ctx);
    if !manual {
        apply_performance_profile_inner(ctx);
    } else {
        apply_per_app_overrides(ctx);
        save_daemon_state(ctx);
        ctx.render.manual_sidepanel_shown = true;
    }

    // 3. Apply dynamic bypass charging, auto cut-off & update gameinfo.
    crate::bypass::handle_dynamic_bypass(ctx);
    crate::bypass::handle_auto_cutoff(ctx);
    update_game_info(ctx);
    ctx.need_profile_checkup = false;

    log_info!(
        "prelaunch",
        "prelaunch applied pkg={} in_applist={} manual_mode={} skip_restart=true",
        pkg,
        in_applist,
        manual
    );
}

// ---------------------------------------------------------------------------
// get_gamestart
// ---------------------------------------------------------------------------
pub fn get_gamestart_with_prelaunch(
    options: &mut GameConfig,
    cache: &SystemStateCache,
    prelaunched_pkg: Option<&str>,
) -> Option<String> {
    if let Some(pkg) = get_gamestart(options, cache) {
        return Some(pkg);
    }
    if let Some(pre_pkg) = prelaunched_pkg {
        if let Some(vis_pkg) = get_visible_package(cache) {
            if vis_pkg == pre_pkg {
                load_game_config_for_pkg(pre_pkg, options);
                return Some(vis_pkg);
            }
        }
    }
    None
}

pub fn get_gamestart(options: &mut GameConfig, cache: &SystemStateCache) -> Option<String> {
    let pkg = match get_visible_package(cache) {
        Some(p) => p,
        None => {
            // Debug: log why visible package is None (only if focused is non-empty)
            let focused = cache.focused_app_str();
            let screen_ok = get_screenstate(cache);
            if !focused.is_empty() {
                crate::log_debug!("profile", "game check: focused={} screen_ok={} but get_visible_package returned None", focused, screen_ok);
            }
            return None;
        }
    };

    let _mutex = crate::core::CACHE_MUTEX.get().unwrap().lock().unwrap();

    let cache_lock = match crate::core::G_GAME_CACHE.get() {
        Some(v) => v,
        None => return None,
    };
    let cache_vec = cache_lock.read().unwrap();
    if cache_vec.is_empty() {
        return None;
    }

    let mut match_found = false;
    let mut perf_lite_mode = String::new();
    let mut dnd_on_gaming = String::new();
    let mut app_priority = String::new();
    let mut game_preload = String::new();
    let mut refresh_rate = String::new();
    let mut renderer = String::new();
    let mut resolution_downscale = String::new();
    let mut resolution_fps = String::new();
    let mut bypass_charging = String::new();
    let mut gpu_cap = String::new();
    let mut fpsgo = String::new();

    for entry in cache_vec.iter() {
        let entry_pkg = entry.field_as_str(&entry.package);
        if entry_pkg == pkg {
            match_found = true;
            perf_lite_mode = entry.field_as_str(&entry.perf_lite_mode).to_string();
            dnd_on_gaming = entry.field_as_str(&entry.dnd_on_gaming).to_string();
            app_priority = entry.field_as_str(&entry.app_priority).to_string();
            game_preload = entry.field_as_str(&entry.game_preload).to_string();
            refresh_rate = entry.field_as_str(&entry.refresh_rate).to_string();
            renderer = entry.field_as_str(&entry.renderer).to_string();
            resolution_downscale = entry.field_as_str(&entry.resolution_downscale).to_string();
            resolution_fps = entry.field_as_str(&entry.resolution_fps).to_string();
            bypass_charging = entry.field_as_str(&entry.bypass_charging).to_string();
            gpu_cap = entry.field_as_str(&entry.gpu_cap).to_string();
            fpsgo = entry.field_as_str(&entry.fpsgo).to_string();
            break;
        }
    }

    if match_found {
        GameConfig::set_field(&mut options.perf_lite_mode, &perf_lite_mode);
        GameConfig::set_field(&mut options.dnd_on_gaming, &dnd_on_gaming);
        GameConfig::set_field(&mut options.app_priority, &app_priority);
        GameConfig::set_field(&mut options.game_preload, &game_preload);
        GameConfig::set_field(&mut options.refresh_rate, &refresh_rate);
        GameConfig::set_field(&mut options.renderer, &renderer);
        GameConfig::set_field(&mut options.resolution_downscale, &resolution_downscale);
        GameConfig::set_field(&mut options.resolution_fps, &resolution_fps);
        GameConfig::set_field(&mut options.bypass_charging, &bypass_charging);
        GameConfig::set_field(&mut options.gpu_cap, &gpu_cap);
        GameConfig::set_field(&mut options.fpsgo, &fpsgo);
    }

    if !match_found {
        crate::log_debug!("profile", "game check: pkg={} not in gamelist (count={})", pkg, cache_vec.len());
        return None;
    }

    Some(pkg)
}

// ---------------------------------------------------------------------------
// UE4 thread affinity (experimental, off by default)
// ---------------------------------------------------------------------------
/// Known Unreal Engine render/game thread names. Only these are moved; worker
/// and task-graph threads keep the scheduler's own placement.
const UE4_THREAD_NAMES: [&str; 6] =
    ["renderthread", "rhithread", "gamethread", "unitymain", "unitygfx", "vulkan"];

/// The daemon loop runs roughly once per second; re-pin every few seconds so
/// threads created after game start (and affinity resets from the vendor
/// scheduler) are picked up. Only active while a game runs in the Performance
/// profile.
const UE4_REPIN_INTERVAL_MS: u64 = 2500;
static LAST_UE4_PIN_MS: AtomicU64 = AtomicU64::new(0);
static LAST_UE4_PINNED: AtomicUsize = AtomicUsize::new(usize::MAX);
static LAST_UE4_PID: AtomicI32 = AtomicI32::new(0);

/// Android cpuset that allows every CPU. Moving a thread here first is needed
/// when the game lives in `background`/`foreground`, whose `cpus` is usually
/// limited to the little cores; without it the kernel rejects affinity to the
/// big cluster with EINVAL.
const TOP_APP_TASKS: &str = "/dev/cpuset/top-app/tasks";

/// Parse a cpuset list such as `0-5,7` into individual CPU numbers.
fn parse_cpu_list(raw: &str) -> Vec<usize> {
    let mut cpus = Vec::new();
    for part in raw.trim().split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.split_once('-') {
            Some((start, end)) => {
                if let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) {
                    cpus.extend(start..=end);
                }
            }
            None => {
                if let Ok(cpu) = part.parse::<usize>() {
                    cpus.push(cpu);
                }
            }
        }
    }
    cpus
}

/// Collect the online CPUs with the highest capacity, plus a mask for them.
fn big_core_cpus() -> Option<(Vec<usize>, libc::cpu_set_t)> {
    let mut best_capacity = 0u64;
    let mut capacities: Vec<(usize, u64)> = Vec::new();

    for cpu in 0..32usize {
        let online_path = format!("/sys/devices/system/cpu/cpu{cpu}/online");
        if let Ok(online) = fs::read_to_string(&online_path) {
            if online.trim() == "0" {
                continue;
            }
        }
        let path = format!("/sys/devices/system/cpu/cpu{cpu}/cpu_capacity");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(capacity) = raw.trim().parse::<u64>() else {
            continue;
        };
        if capacity > best_capacity {
            best_capacity = capacity;
        }
        capacities.push((cpu, capacity));
    }

    if best_capacity == 0 || capacities.len() < 2 {
        return None;
    }
    // A homogeneous SoC has nothing to pin to.
    if capacities.iter().all(|(_, capacity)| *capacity == best_capacity) {
        return None;
    }

    let cpus: Vec<usize> = capacities
        .iter()
        .filter(|(_, capacity)| *capacity == best_capacity)
        .map(|(cpu, _)| *cpu)
        .filter(|cpu| *cpu < libc::CPU_SETSIZE as usize)
        .collect();
    if cpus.is_empty() {
        return None;
    }

    let mut set = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
    for cpu in &cpus {
        unsafe { libc::CPU_SET(*cpu, &mut set) };
    }
    Some((cpus, set))
}

fn set_affinity(tid: i32, set: &libc::cpu_set_t) -> bool {
    unsafe {
        libc::sched_setaffinity(
            tid,
            std::mem::size_of::<libc::cpu_set_t>(),
            set as *const libc::cpu_set_t,
        ) == 0
    }
}

fn move_to_top_app(tid: i32) -> bool {
    fs::write(TOP_APP_TASKS, format!("{tid}\n")).is_ok()
}

fn pin_ue4_threads(pid: i32, set: &libc::cpu_set_t) -> usize {
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return 0;
    };
    let mut pinned = 0;

    for task in tasks.flatten() {
        let Ok(tid) = task.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/task/{tid}/comm")) else {
            continue;
        };
        let comm = comm.trim().to_ascii_lowercase();
        if !UE4_THREAD_NAMES.iter().any(|name| comm.contains(name)) {
            continue;
        }
        // Games usually run in the background/foreground cpuset, which only
        // contains the little cores. Move the thread to top-app and retry
        // before giving up, otherwise the big-core mask is rejected.
        let ok = set_affinity(tid, set) || (move_to_top_app(tid) && set_affinity(tid, set));
        if ok {
            pinned += 1;
        }
    }

    pinned
}

/// Move UE4 render/game threads to the big cluster. Experimental and opt-in;
/// existing threads keep the affinity until the game process exits.
pub fn apply_ue4_affinity(ctx: &DaemonContext) {
    if !ctx.config.ue4_affinity {
        return;
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if now.saturating_sub(LAST_UE4_PIN_MS.load(Ordering::Relaxed)) < UE4_REPIN_INTERVAL_MS {
        return;
    }
    LAST_UE4_PIN_MS.store(now, Ordering::Relaxed);

    let Some((_cpus, mask)) = big_core_cpus() else {
        crate::log_debug!("profile", "ue4 affinity skipped: no heterogeneous CPU cluster found");
        return;
    };

    let mut total = 0;
    let mut first_pid = 0;
    for i in 0..ctx.game.game_pid_count {
        let pid = ctx.game.game_pids[i as usize];
        if pid <= 0 {
            continue;
        }
        let pinned = pin_ue4_threads(pid, &mask);
        if pinned > 0 {
            if first_pid == 0 {
                first_pid = pid;
            }
            total += pinned;
            crate::log_debug!("profile", "ue4 affinity pid={} threads={}", pid, pinned);
        }
    }

    if total > 0 {
        let previous = LAST_UE4_PINNED.swap(total, Ordering::Relaxed);
        let previous_pid = LAST_UE4_PID.swap(first_pid, Ordering::Relaxed);
        if previous != total || previous_pid != first_pid {
            crate::log_info!(
                "profile",
                "ue4 affinity active pid={} threads={}",
                first_pid,
                total
            );
        }
    }
}

// ---------------------------------------------------------------------------
// PreloadArgs
// ---------------------------------------------------------------------------
#[derive(Clone)]
pub struct PreloadArgs {
    pub package: [u8; 256],
}

impl Default for PreloadArgs {
    fn default() -> Self {
        Self { package: [0; 256] }
    }
}

fn c_string_from_fixed(arr: &[u8]) -> CString {
    let len = arr.iter().position(|&b| b == 0).unwrap_or(arr.len());
    CString::new(&arr[..len]).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::parse_cpu_list;

    #[test]
    fn parse_cpu_list_handles_ranges_and_singles() {
        assert_eq!(parse_cpu_list("0-5"), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(parse_cpu_list("0-2,5,7-8"), vec![0, 1, 2, 5, 7, 8]);
        assert_eq!(parse_cpu_list("0-7\n"), (0..=7).collect::<Vec<_>>());
        assert!(parse_cpu_list("").is_empty());
        assert!(parse_cpu_list("x-y").is_empty());
    }
}
