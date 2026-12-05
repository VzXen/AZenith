//
// Copyright (C) 2026-2027 Zexshia
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//

mod android_ffi;
mod utils;
mod chipsets;
mod profiles;
mod prefs;
mod utility;

use std::env;
use std::path::Path;
use std::process::Command;
use utils::*;
use profiles::*;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() > 1 {
        match args[1].as_str() {
            "0" | "initialize" => initialize(),
            "1" | "performance_profile" => performance_profile(),
            "2" | "balanced_profile" => balanced_profile(),
            "3" | "eco_mode" => eco_mode(),
            "applyfreqbalance" => applyfreqbalance(),
            "applyfreqgame" => applyfreqgame(),
            "applysfimage" => prefs::apply_sf_image(args.get(2).map(|s| s.as_str())),
            "applytouchrate" => prefs::apply_touch_rate(args.get(2).map(|s| s.as_str())),
            // Merged from binpreferenced. Same caller verification applies.
            "apply" | "prefs" | "preferenced" => {
                prefs::prefsettings();
                let _ = Command::new("sync").status();
            }
            // Merged from binutils.
            "setsgov" => if args.len() > 2 { utility::setsgov(&args[2]) },
            "setsIO" => if args.len() > 2 { utility::sets_io(&args[2]) },
            "setsMaliGov" => if args.len() > 2 { utility::sets_mali_gov(&args[2]) },
            "setthermalcore" => if args.len() > 2 { utility::setthermalcore(&args[2]) },
            "checkmalipath" => utility::check_mali_path(),
            "FSTrim" => utility::fstrim(),
            "FSTrimNow" => utility::fstrim_now(),
            "ClearBg" => utils::apps::clear_background_apps(),
            "SetKsm" => if args.len() > 2 { utility::set_ksm(&args[2]) },
            "SetGedAniso" => if args.len() > 2 { utility::set_ged_aniso(&args[2]) },
            "SetGpuCap" => if args.len() > 2 { chipsets::mediatek::mediatek_apply_gpu_cap(&args[2]) },
            "SetSustainedGaming" => if args.len() > 2 { chipsets::mediatek::mediatek_apply_sustained(&args[2]) },
            "SetDynamicGpuCap" => if args.len() > 2 { chipsets::mediatek::mediatek_apply_dynamic_gpu_cap(&args[2]) },
            "SetFpsgo" => if args.len() > 2 { utility::set_fpsgo(&args[2]) },
            "SetGamingMemory" => if args.len() > 2 { utility::set_gaming_memory(&args[2]) },
            "SetGamingIo" => if args.len() > 2 { utility::set_gaming_io(&args[2]) },
            "LaunchBoost" => if args.len() > 2 { utility::launch_boost(&args[2]) },
            "LaunchMemIo" => if args.len() > 2 { utility::launch_mem_io(&args[2]) },
            "enableDND" => utility::enable_dnd(),
            "disableDND" => utility::disable_dnd(),
            "setrefreshrates" => if args.len() > 2 { utility::setrefreshrates(&args[2]) },
            "restartservice" => utility::restartservice(),
            "setrender" => if args.len() > 2 { utility::setrender(&args[2]) },
            "vulkanprobe" => {
                let supported = utils::vulkan::refresh_probe();
                println!("{}", if supported { 1 } else { 0 });
            }
            _ => {
                if Path::new(&args[1]).exists() || args[1].contains('.') {
                    let _ = Command::new(&args[1])
                        .args(&args[2..])
                        .status();
                }
            }
        }
    }
}