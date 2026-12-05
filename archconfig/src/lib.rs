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

//! Shared JSON configuration for AZenith daemons and CLI utilities.

use serde::{Deserialize, Serialize};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

pub const CONFIG_DIR: &str = "/data/adb/.config/AZenith";
pub const CONFIG_PATH: &str = "/data/adb/.config/AZenith/config.json";
pub const CONFIG_LOCK_PATH: &str = "/data/adb/.config/AZenith/.config.lock";
pub const APP_API_DIR: &str = "/data/data/zx.azenith/API";
pub const APP_CONFIG_MIRROR_PATH: &str = "/data/data/zx.azenith/API/config.json";

static TMP_SEQ: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AZenithConfig {
    // Schema version
    pub version: u32,

    // System
    pub soc_type: Option<u8>,
    pub debug_mode: bool,
    pub disable_tweak: bool,

    // Daemon
    pub auto_mode: bool,
    pub drop_foreground: bool,
    pub profile_notifications: bool,
    pub show_toast: bool,
    pub force_sidepanel: bool,

    // CPU
    pub cpu_limit: bool,
    pub freq_offset: String,

    // CPU Governors
    pub default_cpu_gov: String,
    pub custom_default_cpu_gov: String,
    pub custom_powersave_cpu_gov: String,
    pub custom_performance_cpu_gov: String,

    // I/O Schedulers
    pub default_io: String,
    pub custom_default_io: String,
    pub custom_powersave_io: String,
    pub custom_performance_io: String,

    // Mali GPU Governors
    pub default_mali_gov: String,
    pub custom_default_mali_gov: String,
    pub custom_powersave_mali_gov: String,
    pub custom_performance_mali_gov: String,

    // Display & GPU
    pub renderer: String,
    pub scheme_config: String,
    pub sfl: bool,
    pub mali_sched: bool,
    /// MediaTek GPU clock ceiling for the Performance profile: "Disabled"
    /// or a percentage string such as "80".
    pub gpu_cap: String,
    /// Another module (for example LickingT) owns the thermal nodes. When
    /// true, Stellarium never writes thermal-zone, EARA, battery-OC or GPU
    /// power-limit nodes; it only reads temperatures.
    pub external_thermal: bool,
    /// Cap CPU/GPU clocks for a sustainable game session instead of pinning
    /// every core and the GPU at their maximum.
    pub sustained_gaming: bool,
    /// Let ThermalCore adjust the GPU OPP from GPU temperature and a nominal
    /// power budget. binprofiles then only publishes the ceiling and
    /// ThermalCore is the single writer of the fixed OPP index during a game.
    pub dynamic_gpu_cap: bool,
    /// Experimental: pin known UE4 render/game threads to the big CPU cluster.
    pub ue4_affinity: bool,
    /// Drop a running game from the Performance profile to Balanced when the
    /// SoC gets too hot or the battery gets too low, then restore Performance
    /// after the device cools / the battery recovers.
    pub thermal_guard: bool,
    /// SoC temperature (°C) that trips the thermal guard.
    pub thermal_guard_temp: i32,
    /// Battery level (%) that trips the guard while discharging.
    pub thermal_guard_battery: i32,
    /// Lift sustained-gaming / GPU-cap ceilings for the first seconds of a game
    /// so asset streaming and shader compilation run at full speed.
    pub launch_boost: bool,
    /// How long the launch boost stays active, in seconds.
    pub launch_boost_duration: i32,
    /// One-shot memory compaction and storage queue burst when a game starts.
    pub launch_mem_io: bool,

    // Features
    pub app_preload: bool,
    pub preload_budget: String,
    pub clear_bg: bool,
    /// Kernel Samepage Merging (memory page deduplication).
    pub ksm: bool,
    /// Game memory preset: zram-friendly swappiness and a free-page reserve.
    pub gaming_memory: bool,
    /// Game I/O preset: larger read-ahead and queue depth for asset streaming.
    pub gaming_io: bool,
    pub app_priority: bool,
    pub dnd: bool,
    pub fstrim: bool,
    pub thermalcore: bool,

    // Preferences
    pub schedtunes: bool,
    pub walttunes: bool,
    pub justintime: bool,
    pub disable_trace: bool,
    pub kill_logd: bool,
    pub disable_thermal: bool,
    pub use_fpsgo: bool,
    pub fpsged: bool,
    /// MediaTek GED GPU tuner: disable anisotropic filtering.
    pub ged_aniso: bool,
    /// SurfaceFlinger composition/render pipeline tuning. Distinct from
    /// `sfl`, which owns the phase-offset (latency) properties.
    pub sf_image: bool,
    /// Transsion high touch polling rate setting. Applied through
    /// `settings put system high_touch_polling_rate_enable`.
    pub touch_rate: bool,

    // Bypass Charging
    // Keep the short-lived Standby Charge names readable so a config.json
    // written by a Standby Charge build keeps its toggle and node path.
    #[serde(alias = "standby_chg")]
    pub bypass_chg: bool,
    #[serde(alias = "standby_path")]
    pub bypass_path: String,
    pub bypass_chg_threshold: i32,
    /// When false, bypass engages as soon as the charger is connected instead
    /// of waiting for the battery to reach `bypass_chg_threshold`.
    pub bypass_chg_threshold_enabled: bool,
    /// Stop charging once the battery reaches `auto_cutoff_threshold` while
    /// plugged in outside gaming. Independent from bypass charging.
    pub auto_cutoff_charging: bool,
    /// Battery level (%) where auto cut-off stops charging. Charging resumes
    /// when the level drops below this value.
    pub auto_cutoff_threshold: i32,
}

impl Default for AZenithConfig {
    fn default() -> Self {
        Self {
            // Schema version
            version: 1,

            // System
            soc_type: None,
            debug_mode: false,
            disable_tweak: false,

            // Daemon
            auto_mode: true,
            drop_foreground: false,
            profile_notifications: true,
            show_toast: false,
            force_sidepanel: false,

            // CPU
            cpu_limit: false,
            freq_offset: "Disabled".to_string(),

            // CPU Governors
            default_cpu_gov: String::new(),
            custom_default_cpu_gov: String::new(),
            custom_powersave_cpu_gov: String::new(),
            custom_performance_cpu_gov: String::new(),

            // I/O Schedulers
            default_io: String::new(),
            custom_default_io: String::new(),
            custom_powersave_io: String::new(),
            custom_performance_io: String::new(),

            // Mali GPU Governors
            default_mali_gov: String::new(),
            custom_default_mali_gov: String::new(),
            custom_powersave_mali_gov: String::new(),
            custom_performance_mali_gov: String::new(),

            // Display & GPU
            renderer: "default".to_string(),
            scheme_config: "1000 1000 1000 1000".to_string(),
            sfl: false,
            mali_sched: false,
            gpu_cap: "Disabled".to_string(),
            external_thermal: false,
            sustained_gaming: false,
            dynamic_gpu_cap: false,
            ue4_affinity: false,
            thermal_guard: true,
            thermal_guard_temp: 45,
            thermal_guard_battery: 15,
            launch_boost: true,
            launch_boost_duration: 25,
            launch_mem_io: true,

            // Features
            app_preload: false,
            preload_budget: "500M".to_string(),
            clear_bg: false,
            ksm: false,
            gaming_memory: false,
            gaming_io: false,
            app_priority: true,
            dnd: false,
            fstrim: false,
            thermalcore: false,

            // Preferences
            schedtunes: false,
            walttunes: false,
            justintime: false,
            disable_trace: false,
            kill_logd: false,
            disable_thermal: false,
            use_fpsgo: false,
            fpsged: false,
            ged_aniso: false,
            sf_image: false,
            touch_rate: false,

            // Bypass Charging
            bypass_chg: false,
            bypass_path: "NEED_SETUP".to_string(),
            bypass_chg_threshold: 20,
            bypass_chg_threshold_enabled: true,
            auto_cutoff_charging: false,
            auto_cutoff_threshold: 80,
        }
    }
}

/// Parse flexible boolean strings ("1", "true", "0", "false", etc.).
pub fn parse_bool_flexible(val: &str) -> Option<bool> {
    match val.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Maps a stored renderer name onto the pipelines that Android 14+ HWUI
/// actually implements.
///
/// HWUI only reads `debug.hwui.renderer`, and only the exact value `skiavk`
/// selects Vulkan; every other value is SkiaGL. Older builds also wrote
/// `vulkan`, `skiavkthreaded`, `skiaglthreaded`, `opengl` and
/// `openglthreaded`, so those are folded onto the two real pipelines here.
/// `skiavk` is only kept when the ROM enables the Vulkan HWUI path itself:
/// forcing it elsewhere can abort every app when the GPU driver exposes a
/// single graphics queue. An empty result means "leave the platform default".
pub fn normalize_renderer(requested: &str, vulkan_enabled: bool) -> &'static str {
    match requested.trim().to_ascii_lowercase().as_str() {
        "" | "default" => "",
        "skiavk" | "vulkan" | "skiavkthreaded" => {
            if vulkan_enabled {
                "skiavk"
            } else {
                "skiagl"
            }
        }
        _ => "skiagl",
    }
}

impl AZenithConfig {
    /// Get a field value by its JSON key name as a String.
    pub fn get_key(&self, key: &str) -> Result<String, String> {
        match key {
            "version" => Ok(self.version.to_string()),
            "soc_type" => Ok(self
                .soc_type
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".to_string())),
            "debug_mode" => Ok(self.debug_mode.to_string()),
            "disable_tweak" => Ok(self.disable_tweak.to_string()),
            "auto_mode" => Ok(self.auto_mode.to_string()),
            "drop_foreground" => Ok(self.drop_foreground.to_string()),
            "profile_notifications" => Ok(self.profile_notifications.to_string()),
            "show_toast" => Ok(self.show_toast.to_string()),
            "force_sidepanel" => Ok(self.force_sidepanel.to_string()),
            "cpu_limit" => Ok(self.cpu_limit.to_string()),
            "freq_offset" => Ok(self.freq_offset.clone()),
            "default_cpu_gov" => Ok(self.default_cpu_gov.clone()),
            "custom_default_cpu_gov" => Ok(self.custom_default_cpu_gov.clone()),
            "custom_powersave_cpu_gov" => Ok(self.custom_powersave_cpu_gov.clone()),
            "custom_performance_cpu_gov" => Ok(self.custom_performance_cpu_gov.clone()),
            "default_io" => Ok(self.default_io.clone()),
            "custom_default_io" => Ok(self.custom_default_io.clone()),
            "custom_powersave_io" => Ok(self.custom_powersave_io.clone()),
            "custom_performance_io" => Ok(self.custom_performance_io.clone()),
            "default_mali_gov" => Ok(self.default_mali_gov.clone()),
            "custom_default_mali_gov" => Ok(self.custom_default_mali_gov.clone()),
            "custom_powersave_mali_gov" => Ok(self.custom_powersave_mali_gov.clone()),
            "custom_performance_mali_gov" => Ok(self.custom_performance_mali_gov.clone()),
            "renderer" => Ok(self.renderer.clone()),
            "scheme_config" => Ok(self.scheme_config.clone()),
            "sfl" => Ok(self.sfl.to_string()),
            "mali_sched" => Ok(self.mali_sched.to_string()),
            "gpu_cap" => Ok(self.gpu_cap.clone()),
            "external_thermal" => Ok(self.external_thermal.to_string()),
            "sustained_gaming" => Ok(self.sustained_gaming.to_string()),
            "dynamic_gpu_cap" => Ok(self.dynamic_gpu_cap.to_string()),
            "ue4_affinity" => Ok(self.ue4_affinity.to_string()),
            "thermal_guard" => Ok(self.thermal_guard.to_string()),
            "thermal_guard_temp" => Ok(self.thermal_guard_temp.to_string()),
            "thermal_guard_battery" => Ok(self.thermal_guard_battery.to_string()),
            "launch_boost" => Ok(self.launch_boost.to_string()),
            "launch_boost_duration" => Ok(self.launch_boost_duration.to_string()),
            "launch_mem_io" => Ok(self.launch_mem_io.to_string()),
            "app_preload" => Ok(self.app_preload.to_string()),
            "preload_budget" => Ok(self.preload_budget.clone()),
            "clear_bg" => Ok(self.clear_bg.to_string()),
            "ksm" => Ok(self.ksm.to_string()),
            "gaming_memory" => Ok(self.gaming_memory.to_string()),
            "gaming_io" => Ok(self.gaming_io.to_string()),
            "app_priority" => Ok(self.app_priority.to_string()),
            "dnd" => Ok(self.dnd.to_string()),
            "fstrim" => Ok(self.fstrim.to_string()),
            "thermalcore" => Ok(self.thermalcore.to_string()),
            "schedtunes" => Ok(self.schedtunes.to_string()),
            "walttunes" => Ok(self.walttunes.to_string()),
            "justintime" => Ok(self.justintime.to_string()),
            "disable_trace" => Ok(self.disable_trace.to_string()),
            "kill_logd" => Ok(self.kill_logd.to_string()),
            "disable_thermal" => Ok(self.disable_thermal.to_string()),
            "use_fpsgo" => Ok(self.use_fpsgo.to_string()),
            "fpsged" => Ok(self.fpsged.to_string()),
            "ged_aniso" => Ok(self.ged_aniso.to_string()),
            "sf_image" => Ok(self.sf_image.to_string()),
            "touch_rate" => Ok(self.touch_rate.to_string()),
            "bypass_chg" => Ok(self.bypass_chg.to_string()),
            "bypass_path" => Ok(self.bypass_path.clone()),
            "bypass_chg_threshold" => Ok(self.bypass_chg_threshold.to_string()),
            "bypass_chg_threshold_enabled" => Ok(self.bypass_chg_threshold_enabled.to_string()),
            "auto_cutoff_charging" => Ok(self.auto_cutoff_charging.to_string()),
            "auto_cutoff_threshold" => Ok(self.auto_cutoff_threshold.to_string()),
            _ => Err(format!("unknown config key: {key}")),
        }
    }

    /// Set a field value by its JSON key name from a string representation.
    pub fn set_key(&mut self, key: &str, val: &str) -> Result<(), String> {
        let parse_b = |k: &str, v: &str| -> Result<bool, String> {
            parse_bool_flexible(v).ok_or_else(|| format!("invalid bool for {k}: {v}"))
        };

        match key {
            "version" => {
                self.version = val
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid u32 for version: {val}"))?;
            }
            "soc_type" => {
                let trimmed = val.trim();
                if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") || trimmed.eq_ignore_ascii_case("none") {
                    self.soc_type = None;
                } else {
                    self.soc_type = Some(
                        trimmed
                            .parse::<u8>()
                            .map_err(|_| format!("invalid u8 for soc_type: {val}"))?,
                    );
                }
            }
            "debug_mode" => self.debug_mode = parse_b(key, val)?,
            "disable_tweak" => self.disable_tweak = parse_b(key, val)?,
            "auto_mode" => self.auto_mode = parse_b(key, val)?,
            "drop_foreground" => self.drop_foreground = parse_b(key, val)?,
            "profile_notifications" => self.profile_notifications = parse_b(key, val)?,
            "show_toast" => self.show_toast = parse_b(key, val)?,
            "force_sidepanel" => self.force_sidepanel = parse_b(key, val)?,
            "cpu_limit" => self.cpu_limit = parse_b(key, val)?,
            "freq_offset" => self.freq_offset = val.to_string(),
            "default_cpu_gov" => self.default_cpu_gov = val.to_string(),
            "custom_default_cpu_gov" => self.custom_default_cpu_gov = val.to_string(),
            "custom_powersave_cpu_gov" => self.custom_powersave_cpu_gov = val.to_string(),
            "custom_performance_cpu_gov" => self.custom_performance_cpu_gov = val.to_string(),
            "default_io" => self.default_io = val.to_string(),
            "custom_default_io" => self.custom_default_io = val.to_string(),
            "custom_powersave_io" => self.custom_powersave_io = val.to_string(),
            "custom_performance_io" => self.custom_performance_io = val.to_string(),
            "default_mali_gov" => self.default_mali_gov = val.to_string(),
            "custom_default_mali_gov" => self.custom_default_mali_gov = val.to_string(),
            "custom_powersave_mali_gov" => self.custom_powersave_mali_gov = val.to_string(),
            "custom_performance_mali_gov" => self.custom_performance_mali_gov = val.to_string(),
            "renderer" => self.renderer = val.to_string(),
            "scheme_config" => self.scheme_config = val.to_string(),
            "sfl" => self.sfl = parse_b(key, val)?,
            "mali_sched" => self.mali_sched = parse_b(key, val)?,
            "gpu_cap" => self.gpu_cap = val.to_string(),
            "external_thermal" => self.external_thermal = parse_b(key, val)?,
            "sustained_gaming" => self.sustained_gaming = parse_b(key, val)?,
            "dynamic_gpu_cap" => self.dynamic_gpu_cap = parse_b(key, val)?,
            "ue4_affinity" => self.ue4_affinity = parse_b(key, val)?,
            "thermal_guard" => self.thermal_guard = parse_b(key, val)?,
            "thermal_guard_temp" => {
                self.thermal_guard_temp = val
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid i32 for thermal_guard_temp: {val}"))?
                    .clamp(30, 90);
            }
            "thermal_guard_battery" => {
                self.thermal_guard_battery = val
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid i32 for thermal_guard_battery: {val}"))?
                    .clamp(1, 60);
            }
            "launch_boost" => self.launch_boost = parse_b(key, val)?,
            "launch_boost_duration" => {
                self.launch_boost_duration = val
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid i32 for launch_boost_duration: {val}"))?
                    .clamp(5, 120);
            }
            "launch_mem_io" => self.launch_mem_io = parse_b(key, val)?,
            "app_preload" => self.app_preload = parse_b(key, val)?,
            "preload_budget" => self.preload_budget = val.to_string(),
            "clear_bg" => self.clear_bg = parse_b(key, val)?,
            "ksm" => self.ksm = parse_b(key, val)?,
            "gaming_memory" => self.gaming_memory = parse_b(key, val)?,
            "gaming_io" => self.gaming_io = parse_b(key, val)?,
            "app_priority" => self.app_priority = parse_b(key, val)?,
            "dnd" => self.dnd = parse_b(key, val)?,
            "fstrim" => self.fstrim = parse_b(key, val)?,
            "thermalcore" => self.thermalcore = parse_b(key, val)?,
            "schedtunes" => self.schedtunes = parse_b(key, val)?,
            "walttunes" => self.walttunes = parse_b(key, val)?,
            "justintime" => self.justintime = parse_b(key, val)?,
            "disable_trace" => self.disable_trace = parse_b(key, val)?,
            "kill_logd" => self.kill_logd = parse_b(key, val)?,
            "disable_thermal" => self.disable_thermal = parse_b(key, val)?,
            "use_fpsgo" => self.use_fpsgo = parse_b(key, val)?,
            "fpsged" => self.fpsged = parse_b(key, val)?,
            "ged_aniso" => self.ged_aniso = parse_b(key, val)?,
            "sf_image" => self.sf_image = parse_b(key, val)?,
            "touch_rate" => self.touch_rate = parse_b(key, val)?,
            "bypass_chg" => self.bypass_chg = parse_b(key, val)?,
            "bypass_path" => self.bypass_path = val.to_string(),
            "bypass_chg_threshold" => {
                self.bypass_chg_threshold = val
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid i32 for bypass_chg_threshold: {val}"))?;
            }
            "bypass_chg_threshold_enabled" => {
                self.bypass_chg_threshold_enabled = parse_b(key, val)?;
            }
            "auto_cutoff_charging" => self.auto_cutoff_charging = parse_b(key, val)?,
            "auto_cutoff_threshold" => {
                self.auto_cutoff_threshold = val
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid i32 for auto_cutoff_threshold: {val}"))?;
            }
            _ => return Err(format!("unknown config key: {key}")),
        }
        Ok(())
    }

    /// Apply a legacy `persist.sys.azenith*` property into this config.
    /// Returns `true` if the property matched a known configuration key.
    pub fn apply_legacy_prop(&mut self, prop_name: &str, raw_val: &str) -> bool {
        let val = raw_val.trim();
        if val.is_empty() {
            return false;
        }
        match prop_name {
            "persist.sys.azenith.soctype" | "persist.sys.azenithdebug.soctype" => {
                if let Ok(v) = val.parse::<u8>() {
                    self.soc_type = Some(v);
                    return true;
                }
                false
            }
            "persist.sys.azenith.debugmode" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.debug_mode = b;
                    return true;
                }
                false
            }
            "persist.sys.azenith.disabletweak" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.disable_tweak = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.AIenabled" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.auto_mode = b;
                    return true;
                }
                false
            }
            "persist.sys.azenith.dropforeground" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.drop_foreground = b;
                    return true;
                }
                false
            }
            "persist.sys.azenith.profilenotifications" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.profile_notifications = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.showtoast" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.show_toast = b;
                    return true;
                }
                false
            }
            "persist.sys.azenith.force_sidepanel" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.force_sidepanel = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.cpulimit" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.cpu_limit = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.freqoffset" => {
                self.freq_offset = val.to_string();
                true
            }
            "persist.sys.azenith.default_cpu_gov" => {
                self.default_cpu_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_default_cpu_gov" => {
                self.custom_default_cpu_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_powersave_cpu_gov" => {
                self.custom_powersave_cpu_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_performance_cpu_gov" => {
                self.custom_performance_cpu_gov = val.to_string();
                true
            }
            "persist.sys.azenith.default_balanced_IO" => {
                self.default_io = val.to_string();
                true
            }
            "persist.sys.azenith.custom_default_balanced_IO" => {
                self.custom_default_io = val.to_string();
                true
            }
            "persist.sys.azenith.custom_powersave_IO" => {
                self.custom_powersave_io = val.to_string();
                true
            }
            "persist.sys.azenith.custom_performance_IO" => {
                self.custom_performance_io = val.to_string();
                true
            }
            "persist.sys.azenith.default_maligpu_gov" => {
                self.default_mali_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_default_maligpu_gov" => {
                self.custom_default_mali_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_powersave_maligpu_gov" => {
                self.custom_powersave_mali_gov = val.to_string();
                true
            }
            "persist.sys.azenith.custom_performance_maligpu_gov" => {
                self.custom_performance_mali_gov = val.to_string();
                true
            }
            "persist.sys.azenithconf.renderer" => {
                self.renderer = val.to_string();
                true
            }
            "persist.sys.azenithconf.schemeconfig" => {
                self.scheme_config = val.to_string();
                true
            }
            "persist.sys.azenithconf.SFL" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.sfl = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.malisched" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.mali_sched = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.gpucap" => {
                self.gpu_cap = val.to_string();
                true
            }
            "persist.sys.azenithconf.externalthermal" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.external_thermal = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.sustainedgaming" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.sustained_gaming = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.dynamicgpucap" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.dynamic_gpu_cap = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.ue4affinity" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.ue4_affinity = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.APreload" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.app_preload = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.preloadbudget" => {
                self.preload_budget = val.to_string();
                true
            }
            "persist.sys.azenithconf.clearbg" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.clear_bg = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.ksm" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.ksm = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.gamingmemory" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.gaming_memory = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.gamingio" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.gaming_io = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.iosched" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.app_priority = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.dnd" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.dnd = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.fstrim" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.fstrim = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.thermalcore" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.thermalcore = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.schedtunes" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.schedtunes = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.walttunes" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.walttunes = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.justintime" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.justintime = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.disabletrace" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.disable_trace = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.logd" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.kill_logd = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.DThermal" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.disable_thermal = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.usefpsgo" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.use_fpsgo = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.fpsged" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.fpsged = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.gedaniso" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.ged_aniso = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.sfimage" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.sf_image = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.touchrate" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.touch_rate = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.bypasschg" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.bypass_chg = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.bypasspath" => {
                self.bypass_path = val.to_string();
                true
            }
            "persist.sys.azenithconf.bypasschgthreshold" => {
                if let Ok(v) = val.parse::<i32>() {
                    self.bypass_chg_threshold = v;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.bypasschgthresholdenabled" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.bypass_chg_threshold_enabled = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.autocutoff" => {
                if let Some(b) = parse_bool_flexible(val) {
                    self.auto_cutoff_charging = b;
                    return true;
                }
                false
            }
            "persist.sys.azenithconf.autocutoffthreshold" => {
                if let Ok(v) = val.parse::<i32>() {
                    self.auto_cutoff_threshold = v;
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

struct FlockGuard {
    file: File,
}

impl FlockGuard {
    fn acquire(lock_path: &Path) -> io::Result<Self> {
        if let Some(parent) = lock_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { file })
    }
}

impl Drop for FlockGuard {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

fn chmod_c(path: &Path, mode: u32) {
    if let Some(s) = path.to_str() {
        if let Ok(c) = CString::new(s) {
            unsafe {
                libc::chmod(c.as_ptr(), mode as libc::mode_t);
            }
        }
    }
}

/// Write `bytes` atomically to `dest` via a temp file in the same directory,
/// `fsync`, chmod `0644`, and `rename`.
pub fn write_atomic_in_dir(dest: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "dest has no parent"))?;
    fs::create_dir_all(parent)?;

    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));

    let mut tmp_file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp_path)?;

    if let Err(e) = tmp_file.write_all(bytes).and_then(|_| tmp_file.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    drop(tmp_file);

    chmod_c(&tmp_path, mode);

    if let Err(e) = fs::rename(&tmp_path, dest) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    chmod_c(dest, mode);
    Ok(())
}

/// Best-effort mirror to `/data/data/zx.azenith/API/config.json`:
/// - Atomic write (tmp in same folder + fsync + rename)
/// - `chmod 0644` (and `0777` on `/data/data/zx.azenith/API` like `API/current_profile`)
/// - `chown` and SELinux `security.selinux` context inheritance from `/data/data/zx.azenith`
pub fn mirror_to_app_api(mirror_path: &Path, bytes: &[u8]) {
    let Some(api_dir) = mirror_path.parent() else {
        return;
    };
    let Some(app_data_dir) = api_dir.parent() else {
        return;
    };

    // Only mirror if the manager app data directory exists (or if we can create API dir inside it)
    let app_meta = fs::metadata(app_data_dir).ok();
    let _ = fs::create_dir_all(api_dir);
    chmod_c(api_dir, 0o777);

    if write_atomic_in_dir(mirror_path, bytes, 0o644).is_err() {
        return;
    }

    // Inherit uid/gid and SELinux label from `/data/data/zx.azenith` when available
    // so the unprivileged manager process can read `API/config.json` under strict SELinux.
    if let Some(meta) = app_meta {
        let uid = meta.uid();
        let gid = meta.gid();
        if let Some(s) = mirror_path.to_str() {
            if let Ok(c) = CString::new(s) {
                unsafe {
                    libc::chown(c.as_ptr(), uid, gid);
                }
            }
        }
        copy_selinux_context(app_data_dir, api_dir);
        copy_selinux_context(app_data_dir, mirror_path);
    }
    chmod_c(mirror_path, 0o644);
}

fn copy_selinux_context(src: &Path, dst: &Path) {
    let (Some(src_s), Some(dst_s)) = (src.to_str(), dst.to_str()) else {
        return;
    };
    let (Ok(c_src), Ok(c_dst), Ok(c_attr)) = (
        CString::new(src_s),
        CString::new(dst_s),
        CString::new("security.selinux"),
    ) else {
        return;
    };

    let mut buf = [0u8; 256];
    let len = unsafe {
        libc::getxattr(
            c_src.as_ptr(),
            c_attr.as_ptr(),
            buf.as_mut_ptr() as *mut libc::c_void,
            buf.len(),
        )
    };
    if len > 0 {
        unsafe {
            libc::setxattr(
                c_dst.as_ptr(),
                c_attr.as_ptr(),
                buf.as_ptr() as *const libc::c_void,
                len as usize,
                0,
            );
        }
    }
}

/// Load `AZenithConfig` from `CONFIG_PATH`. Returns `AZenithConfig::default()` if the file
/// does not exist or cannot be parsed.
pub fn load() -> AZenithConfig {
    load_from(Path::new(CONFIG_PATH))
}

/// Load `AZenithConfig` from a specific path, falling back to `Default` on error.
pub fn load_from(path: &Path) -> AZenithConfig {
    try_load_from(path).unwrap_or_default()
}

/// Attempt to load and parse `AZenithConfig` from a specific path.
pub fn try_load_from(path: &Path) -> io::Result<AZenithConfig> {
    let content = fs::read_to_string(path)?;
    serde_json::from_str::<AZenithConfig>(&content)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Atomically update `CONFIG_PATH` under `.config.lock` (flock), and mirror to
/// `/data/data/zx.azenith/API/config.json`.
pub fn update<F>(mutator: F) -> io::Result<AZenithConfig>
where
    F: FnOnce(&mut AZenithConfig),
{
    update_at(
        Path::new(CONFIG_PATH),
        Path::new(CONFIG_LOCK_PATH),
        Some(Path::new(APP_CONFIG_MIRROR_PATH)),
        mutator,
    )
}

/// Atomically save a complete `AZenithConfig` to `CONFIG_PATH` under `.config.lock`
/// and mirror to `/data/data/zx.azenith/API/config.json`.
pub fn save(cfg: &AZenithConfig) -> io::Result<()> {
    let cloned = cfg.clone();
    update(|c| *c = cloned).map(|_| ())
}

/// Sync the current `CONFIG_PATH` to `/data/data/zx.azenith/API/config.json` (used by `--setup-access`).
pub fn sync_mirror() {
    if let Ok(bytes) = fs::read(CONFIG_PATH) {
        mirror_to_app_api(Path::new(APP_CONFIG_MIRROR_PATH), &bytes);
    }
}

/// Testable implementation of `update` with explicit paths.
pub fn update_at<F>(
    config_path: &Path,
    lock_path: &Path,
    mirror_path: Option<&Path>,
    mutator: F,
) -> io::Result<AZenithConfig>
where
    F: FnOnce(&mut AZenithConfig),
{
    let _guard = FlockGuard::acquire(lock_path)?;

    let mut cfg = try_load_from(config_path).unwrap_or_default();
    mutator(&mut cfg);

    let mut json = serde_json::to_string_pretty(&cfg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    json.push('\n');

    write_atomic_in_dir(config_path, json.as_bytes(), 0o644)?;

    if let Some(mirror) = mirror_path {
        mirror_to_app_api(mirror, json.as_bytes());
    }

    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_order_and_defaults_serialize_cleanly() {
        let cfg = AZenithConfig::default();
        let json = serde_json::to_string_pretty(&cfg).unwrap();

        // Check that key order matches struct definition order
        let idx_version = json.find("\"version\"").unwrap();
        let idx_soc = json.find("\"soc_type\"").unwrap();
        let idx_auto = json.find("\"auto_mode\"").unwrap();
        let idx_cpu_limit = json.find("\"cpu_limit\"").unwrap();
        let idx_def_cpu = json.find("\"default_cpu_gov\"").unwrap();
        let idx_def_io = json.find("\"default_io\"").unwrap();
        let idx_def_mali = json.find("\"default_mali_gov\"").unwrap();
        let idx_renderer = json.find("\"renderer\"").unwrap();
        let idx_preload = json.find("\"app_preload\"").unwrap();
        let idx_sched = json.find("\"schedtunes\"").unwrap();
        let idx_bypass = json.find("\"bypass_chg\"").unwrap();
        let idx_thresh = json.find("\"bypass_chg_threshold\"").unwrap();
        let idx_thresh_enabled = json.find("\"bypass_chg_threshold_enabled\"").unwrap();

        assert!(idx_version < idx_soc);
        assert!(idx_soc < idx_auto);
        assert!(idx_auto < idx_cpu_limit);
        assert!(idx_cpu_limit < idx_def_cpu);
        assert!(idx_def_cpu < idx_def_io);
        assert!(idx_def_io < idx_def_mali);
        assert!(idx_def_mali < idx_renderer);
        assert!(idx_renderer < idx_preload);
        assert!(idx_preload < idx_sched);
        assert!(idx_sched < idx_bypass);
        assert!(idx_bypass < idx_thresh);
        assert!(idx_thresh < idx_thresh_enabled);
    }

    #[test]
    fn atomic_update_and_mirror_work() {
        let dir = std::env::temp_dir().join(format!("azenith_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg_path = dir.join("config.json");
        let lock_path = dir.join(".config.lock");
        let mirror_dir = dir.join("app_data").join("API");
        let mirror_path = mirror_dir.join("config.json");

        let updated = update_at(&cfg_path, &lock_path, Some(&mirror_path), |c| {
            c.soc_type = Some(2);
            c.freq_offset = "80".to_string();
            c.bypass_chg_threshold = 35;
        })
        .unwrap();

        assert_eq!(updated.soc_type, Some(2));
        assert_eq!(updated.freq_offset, "80");
        assert_eq!(updated.bypass_chg_threshold, 35);

        let loaded = try_load_from(&cfg_path).unwrap();
        assert_eq!(loaded, updated);

        let mirrored = try_load_from(&mirror_path).unwrap();
        assert_eq!(mirrored, updated);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn standby_charge_keys_load_as_bypass_charge() {
        let json = r#"{
            "standby_chg": true,
            "standby_path": "/sys/class/power_supply/battery/input_suspend"
        }"#;

        let cfg: AZenithConfig = serde_json::from_str(json).unwrap();
        assert!(cfg.bypass_chg);
        assert_eq!(cfg.bypass_path, "/sys/class/power_supply/battery/input_suspend");
        assert_eq!(cfg.bypass_chg_threshold, 20);
        assert!(cfg.bypass_chg_threshold_enabled);
    }

    #[test]
    fn bypass_threshold_enabled_round_trips_and_maps_props() {
        // Missing key in an older config.json must fall back to the old
        // behaviour (threshold in use).
        let legacy: AZenithConfig = serde_json::from_str(r#"{"bypass_chg_threshold": 30}"#).unwrap();
        assert!(legacy.bypass_chg_threshold_enabled);

        let mut cfg = AZenithConfig::default();
        assert!(cfg.bypass_chg_threshold_enabled);

        cfg.set_key("bypass_chg_threshold_enabled", "false").unwrap();
        assert!(!cfg.bypass_chg_threshold_enabled);
        assert_eq!(
            cfg.get_key("bypass_chg_threshold_enabled").unwrap(),
            "false"
        );

        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: AZenithConfig = serde_json::from_str(&json).unwrap();
        assert!(!parsed.bypass_chg_threshold_enabled);

        let mut prop_cfg = AZenithConfig::default();
        assert!(prop_cfg.apply_legacy_prop(
            "persist.sys.azenithconf.bypasschgthresholdenabled",
            "0"
        ));
        assert!(!prop_cfg.bypass_chg_threshold_enabled);
        assert!(prop_cfg.apply_legacy_prop(
            "persist.sys.azenithconf.bypasschgthresholdenabled",
            "1"
        ));
        assert!(prop_cfg.bypass_chg_threshold_enabled);
    }

    #[test]
    fn mediatek_new_keys_round_trip_and_map_props() {
        let mut cfg = AZenithConfig::default();
        assert_eq!(cfg.gpu_cap, "Disabled");
        assert!(!cfg.ksm);
        assert!(!cfg.ged_aniso);

        cfg.set_key("gpu_cap", "80").unwrap();
        cfg.set_key("ksm", "true").unwrap();
        cfg.set_key("ged_aniso", "1").unwrap();
        cfg.set_key("external_thermal", "true").unwrap();
        cfg.set_key("sustained_gaming", "1").unwrap();
        cfg.set_key("dynamic_gpu_cap", "1").unwrap();
        cfg.set_key("ue4_affinity", "1").unwrap();
        cfg.set_key("gaming_memory", "on").unwrap();
        cfg.set_key("gaming_io", "yes").unwrap();
        assert_eq!(cfg.get_key("gpu_cap").unwrap(), "80");
        assert_eq!(cfg.get_key("ksm").unwrap(), "true");
        assert_eq!(cfg.get_key("ged_aniso").unwrap(), "true");
        assert_eq!(cfg.get_key("external_thermal").unwrap(), "true");
        assert_eq!(cfg.get_key("sustained_gaming").unwrap(), "true");
        assert_eq!(cfg.get_key("dynamic_gpu_cap").unwrap(), "true");
        assert_eq!(cfg.get_key("ue4_affinity").unwrap(), "true");
        assert_eq!(cfg.get_key("gaming_memory").unwrap(), "true");
        assert_eq!(cfg.get_key("gaming_io").unwrap(), "true");

        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: AZenithConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.gpu_cap, "80");
        assert!(parsed.ksm);
        assert!(parsed.ged_aniso);
        assert!(parsed.external_thermal);
        assert!(parsed.sustained_gaming);
        assert!(parsed.dynamic_gpu_cap);
        assert!(parsed.ue4_affinity);
        assert!(parsed.gaming_memory);
        assert!(parsed.gaming_io);

        let mut prop_cfg = AZenithConfig::default();
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.gpucap", "70"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.ksm", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.gedaniso", "on"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.externalthermal", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.sustainedgaming", "on"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.dynamicgpucap", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.ue4affinity", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.gamingmemory", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.gamingio", "1"));
        assert_eq!(prop_cfg.gpu_cap, "70");
        assert!(prop_cfg.ksm);
        assert!(prop_cfg.ged_aniso);
        assert!(prop_cfg.external_thermal);
        assert!(prop_cfg.sustained_gaming);
        assert!(prop_cfg.dynamic_gpu_cap);
        assert!(prop_cfg.ue4_affinity);
        assert!(prop_cfg.gaming_memory);
        assert!(prop_cfg.gaming_io);

        // Older configs that predate these keys keep safe defaults.
        let legacy: AZenithConfig = serde_json::from_str(r#"{"fpsged": true}"#).unwrap();
        assert_eq!(legacy.gpu_cap, "Disabled");
        assert!(!legacy.ksm);
        assert!(!legacy.ged_aniso);
        assert!(!legacy.external_thermal);
        assert!(!legacy.sustained_gaming);
        assert!(!legacy.dynamic_gpu_cap);
        assert!(!legacy.ue4_affinity);
        assert!(!legacy.gaming_memory);
        assert!(!legacy.gaming_io);
    }

    #[test]
    fn auto_cutoff_and_display_prefs_round_trip() {
        let mut cfg = AZenithConfig::default();
        assert!(!cfg.auto_cutoff_charging);
        assert_eq!(cfg.auto_cutoff_threshold, 80);
        assert!(!cfg.sf_image);
        assert!(!cfg.touch_rate);

        cfg.set_key("auto_cutoff_charging", "1").unwrap();
        cfg.set_key("auto_cutoff_threshold", "95").unwrap();
        cfg.set_key("sf_image", "true").unwrap();
        cfg.set_key("touch_rate", "on").unwrap();

        assert_eq!(cfg.get_key("auto_cutoff_charging").unwrap(), "true");
        assert_eq!(cfg.get_key("auto_cutoff_threshold").unwrap(), "95");
        assert_eq!(cfg.get_key("sf_image").unwrap(), "true");
        assert_eq!(cfg.get_key("touch_rate").unwrap(), "true");

        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: AZenithConfig = serde_json::from_str(&json).unwrap();
        assert!(parsed.auto_cutoff_charging);
        assert_eq!(parsed.auto_cutoff_threshold, 95);
        assert!(parsed.sf_image);
        assert!(parsed.touch_rate);

        let mut prop_cfg = AZenithConfig::default();
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.autocutoff", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.autocutoffthreshold", "90"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.sfimage", "1"));
        assert!(prop_cfg.apply_legacy_prop("persist.sys.azenithconf.touchrate", "1"));
        assert!(prop_cfg.auto_cutoff_charging);
        assert_eq!(prop_cfg.auto_cutoff_threshold, 90);
        assert!(prop_cfg.sf_image);
        assert!(prop_cfg.touch_rate);

        // Older configs keep the feature off and a sensible threshold.
        let legacy: AZenithConfig = serde_json::from_str(r#"{"bypass_chg": true}"#).unwrap();
        assert!(!legacy.auto_cutoff_charging);
        assert_eq!(legacy.auto_cutoff_threshold, 80);
        assert!(!legacy.sf_image);
        assert!(!legacy.touch_rate);
    }

    #[test]
    fn launch_boost_keys_round_trip_and_clamp() {
        let mut cfg = AZenithConfig::default();
        assert!(cfg.launch_boost);
        assert_eq!(cfg.launch_boost_duration, 25);
        assert!(cfg.launch_mem_io);

        cfg.set_key("launch_boost", "0").unwrap();
        cfg.set_key("launch_boost_duration", "200").unwrap();
        cfg.set_key("launch_mem_io", "false").unwrap();

        assert!(!cfg.launch_boost);
        assert_eq!(cfg.launch_boost_duration, 120);
        assert!(!cfg.launch_mem_io);
        assert_eq!(cfg.get_key("launch_boost").unwrap(), "false");
        assert_eq!(cfg.get_key("launch_boost_duration").unwrap(), "120");
        assert_eq!(cfg.get_key("launch_mem_io").unwrap(), "false");

        // A config written before these keys existed keeps the defaults.
        let legacy: AZenithConfig =
            serde_json::from_str(r#"{"thermal_guard": true}"#).unwrap();
        assert!(legacy.launch_boost);
        assert_eq!(legacy.launch_boost_duration, 25);
        assert!(legacy.launch_mem_io);
    }

    #[test]
    fn normalize_renderer_keeps_only_real_pipelines() {
        assert_eq!(normalize_renderer("default", false), "");
        assert_eq!(normalize_renderer("", true), "");
        assert_eq!(normalize_renderer("skiavk", true), "skiavk");
        assert_eq!(normalize_renderer("vulkan", true), "skiavk");
        assert_eq!(normalize_renderer("skiavkthreaded", true), "skiavk");
        assert_eq!(normalize_renderer("skiavk", false), "skiagl");
        assert_eq!(normalize_renderer("vulkan", false), "skiagl");
        assert_eq!(normalize_renderer("openglthreaded", true), "skiagl");
        assert_eq!(normalize_renderer("skiaglthreaded", true), "skiagl");
    }
}
