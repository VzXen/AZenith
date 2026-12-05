## Stellarium 5.7.1
### • Changelog
- The renderer menu now lists only the pipelines Android 14+ HWUI really implements: Default, Skia GL, and Skia Vulkan when the ROM enables Vulkan HWUI. The old Vulkan, OpenGL ES and threaded entries were silently falling back to Skia GL because HWUI only reads `debug.hwui.renderer` and only the exact value `skiavk` selects Vulkan
- Vulkan is hidden on ROMs that leave `ro.hwui.use_vulkan` off; forcing `skiavk` there aborts every app in `VulkanManager::initialize` when the GPU driver exposes a single graphics queue (reproduced on Mali/MT6789)
- The Current Render Engine tile now reports the pipeline that is actually running, folds legacy config values onto it, and stops writing the `debug.renderengine.backend`/`render_thread`/`skia.threaded_mode` properties that HWUI no longer reads
- Vulkan HWUI is now probed against the driver at boot (`sys.azenith-profilesettings vulkanprobe`): the menu only offers Skia Vulkan when `libvulkan` can give HWUI two queues from the first graphics family and exposes the swapchain/external-semaphore extensions, instead of trusting `ro.hwui.use_vulkan` alone
- Added a Quick Settings tile that cycles the panel's supported refresh rates and shows the rate Android currently reports
- The in-game floating monitor can now show the active refresh rate alongside FPS, CPU/GPU load, temperature, ping, battery and profile
- Added a Device Capabilities dashboard that reports the SoC, GPU, HWUI pipeline, Vulkan support, refresh modes, GPU OPP table, CPU governor, ThermalCore state, active profile and root status
- Added a Thermal & Battery Guard: in Auto Mode, a running game drops from Performance to Balanced above the configured SoC temperature or below the configured battery level, then returns to Performance after it cools down or charging starts. The same thresholds and the live SoC temperature are shown in Device Capabilities
- Added Game Launch Boost: for a configurable 10–60 seconds after a game starts, Sustained Gaming and GPU-cap ceilings are lifted so assets and shaders load faster; the normal caps return automatically. A separate Launch Memory &amp; I/O Boost compacts memory and raises the storage read-ahead queue once at session start, then restores the normal game I/O preset. Both are Auto Mode only and are configured in Preferences
- GPU Power Cap and per-game GPU Cap now read the OPP table one file at a time and no longer fall back to a hardcoded Helio G99 clock list; on devices without `/proc/gpufreq/gpufreq_opp_dump` the menu previously showed those fixed numbers because the last `cat` failed
- Added Auto Cut-Off Charging to the Bypass Charging screen as a separate feature: pick any level from 50% to 100%, charging stops there and resumes automatically once the battery drops below it
- Auto Cut-Off only works while charging outside a game and outside the Performance profile; it uses `/proc/mtk_battery_cmd/en_power_path` and releases the node on unplug, toggle-off, daemon stop, module disable and uninstall
- Added the SurfaceFlinger Image Pipeline toggle: composition and render-presentation tuning that is separate from SF Latency and the color scheme
- Added the High Touch Polling Rate toggle: flips the ROM's `high_touch_polling_rate_enable` setting live and on boot, and stays hidden-but-safe on ROMs without that row
- SurfaceFlinger tuning does not raise in-game FPS because games render their own frames; it only lowers present latency and composition overhead


## Stellarium 5.7.0
### • Changelog
- GPU Power Cap and per-game GPU Cap now select an exact clock in MHz instead of a percentage, and the list is read from the real kernel OPP table (Helio G99: 1750, 1700, 1650, 1500, 1400, 1300, 1100, 1003)
- The 5.6.9 MT6789 1650 MHz hard cap is gone, so 1700 and 1750 MHz are selectable again; the value you pick is authoritative
- ThermalCore reads the ceiling as MHz and still accepts old percentage files, so existing configs keep working without a reset
- Dynamic GPU Cap still lowers from temperature and power; it now respects the exact selected clock as its ceiling
- The Heavy UE4 preset now sets a 1400 MHz GPU cap instead of 80%


## Stellarium 5.6.9
### • Changelog
- On Helio G99 (MT6789), 1650 MHz is now the GPU table top: both the static and dynamic cap skip 1700 and 1750 MHz, so a 100% ceiling means 1650 MHz
- The Performance profile pins the 1650 MHz OPP even when GPU Power Cap is Disabled, so gaming cannot fall back to the higher steps
- Dynamic GPU Cap still derates from temperature and power below 1650 MHz; other MediaTek SoCs keep their real OPP table
- Balanced and Powersave still release the OPP node, so normal UI use is unchanged


## Stellarium 5.6.8
### • Changelog
- UE4 Thread Affinity is now re-applied every few seconds while a game runs, so threads that UE4 creates after startup (`GameThread`, `RHIThread`, `RenderThread 1`) are pinned as well
- The first pass at game start pinned only 2 threads on Helio G99; the periodic pass catches the rest without blocking the profile
- Dynamic GPU Cap is unchanged: on a cool GPU with a 100% ceiling it now holds the top 1750 MHz OPP, and derates as the GPU heats up


## Stellarium 5.6.7
### • Changelog
- Fixed UE4 Thread Affinity on ROMs where games run in the `background`/`foreground` cpuset that only allows the little cores: matching render and game threads are moved to the `top-app` cpuset before being pinned to the big cluster
- Verified on Helio G99 with Wuthering Waves: `RenderThread`, `GameThread`, `RHIThread`, and `RenderThread 1` stay on CPU 6-7 after the move
- Raised the Dynamic GPU Cap cool-temperature power budget to 2600 mW so a 100% ceiling can use the top 1750 MHz OPP instead of stopping at 1700 MHz
- Both features remain off by default and only act in the Performance profile


## Stellarium 5.6.6
### • Changelog
- Added Dynamic GPU Cap for MediaTek `gpufreqv2` kernels: ThermalCore lowers the GPU OPP from the GPU temperature and the OPP table's nominal power budget, while the static or per-game GPU cap stays the hard ceiling
- The cap lowers immediately when the GPU heats up and only rises after three seconds of headroom, so it does not oscillate around a threshold
- While Dynamic GPU Cap is on, the profiles only publish the ceiling and ThermalCore is the single writer of `/proc/gpufreqv2/fix_target_opp_index`. Turning it off restores the static cap immediately
- Dynamic GPU Cap requires ThermalCore and the Performance profile, is off by default, and falls back to the static cap when the `gpufreqv2` table is missing
- Added an experimental UE4 Thread Affinity toggle (off by default): known render and game threads are pinned to the big CPU cluster when a game starts, while worker threads keep normal scheduling
- External Thermal Controller mode still works: ThermalCore keeps reading temperatures but continues to own only the GPU OPP, which LickingT does not write


## Stellarium 5.6.5
### • Changelog
- Added External Thermal Controller mode: when another module (for example LickingT) owns thermal policy, Stellarium still reads temperatures but never writes thermal zones, EARA, battery-OC, PPM policy, `cpufreq_power_mode`, or GPU power limits
- Added Sustained Gaming: caps CPU at 90% and GPU at 80% for long UE4 sessions instead of pinning maximum. The static/per-game GPU cap stays the ceiling, and Sustained Gaming can only lower it
- Added Game Memory Preset: zram-friendly swappiness, a 32 MB free-page reserve, and KSM paused while the game runs; the original values and KSM state are restored when the game exits
- Added Game I/O Preset: 128 KB read-ahead and queue depth 128 while gaming, restored to the active profile's values afterwards
- Added per-game GPU cap and per-game FPSGO overrides in both the normal and GameSpace app settings. `Default` follows the global value, and only one component writes each node
- Added a one-tap Heavy UE4 preset: about 720p, a 45 fps target, 80% GPU cap, FPSGO on, DND and bypass charging
- Every new sysfs write is opt-in, guarded by node existence, and reversible. ThermalCore also stops writing cooling devices while External Thermal Controller mode is active


## Stellarium 5.6.4
### • Changelog
- Added a MediaTek GPU power cap for the Performance profile (90/80/70/60/50% of the top OPP), using the real `gpufreqv2` OPP index so the Mali-G57 on Helio G99 stays cooler and draws less power
- Added a MediaTek GED "Disable anisotropic filtering" toggle for higher GPU fill rate in games (reversible, guarded by node existence)
- Added an opt-in Kernel Samepage Merging (KSM) toggle to deduplicate memory pages on RAM-constrained devices
- All three options are off/unchanged by default, do nothing when the kernel node is missing, and can be reverted from the same screen
- The GPU cap applies immediately when the Performance profile is active and on the next profile switch otherwise


## Stellarium 5.6.3
### • Changelog
- Memory Cleaner, App Priority Control, Filesystem Trim, JIT Compilation, Disable Tracing, and Disable System Logging are now visible without the hidden Full Mode gate
- The per-app App Priority override is now visible in both the normal and GameSpace app settings
- Added "Clear background apps now" to run the memory cleaner on demand
- Added "Trim filesystem now" to run fstrim on demand without waiting for the next boot
- DND while gaming behaviour is unchanged
- Existing saved settings are respected; no migration needed


## Stellarium 5.6.2
### • Changelog
- Added an on/off toggle for the Bypass Charge charging threshold
- When the toggle is off, bypass charging starts as soon as the charger is connected instead of waiting for the threshold
- Added quick 20/30/40/50 presets under the threshold slider
- The threshold toggle is also available inside the GameSpace bypass settings
- Existing configs keep the old behaviour: the threshold stays enabled by default


## Stellarium 5.6.1
### • Changelog
- Fixed the daemon integrity check that rejected the Stellarium module name ("Trying to rename me?")
- The check now accepts both Stellarium and the legacy AZenith火 name, and the ArchHaven author prefix
- KernelSU description now reports Stellarium as alive instead of AZenith


## Stellarium 5.6.0
### • Changelog
- Restored Bypass Charge with the charging-threshold slider
- Restored `bypass_chg`, `bypass_path`, and `bypass_chg_threshold` configuration keys
- Existing Standby Charge config values are still read when upgrading
- Removed the stale `bypasschgconfig` inotify watch and legacy handlers
- Renamed the app display to Stellarium and credited the fork to VzXen
- Removed the Support Us card from the home screen


## Stellarium 5.3
### • Changelog
- Fixed an issue where daemon use 100% of cpu usage
- Fixed an issue where Profile failed to rotate in many A16 Roms
- Rewrite Preferenced settings to rust
- Added new Bypass charging path 
- Small Optimization in backend flow


## Stellarium 5.2
### • Changelog
- Minor UI Improvement: Implemented a scrollable page and simplified design
- Fixed a blank icons on notifications
- Fixed an issue where profiler failed to apply in some devices
- Fixed a false positive issue in bypass charge diagnostic
- Added Presets on Color Scheme settings
- Added options to disable the persistence profile notifications
- Added options to disable all tweaks
- Added options to enable profile timeout
- Added Per-App resolution Downscale for game apps
- Added global renderer options
- Added support for KSU Emulated soft reboot
- Removed many outdated and unused tweak settings
- Removed Refreshrate settings in both per-app and global settings
- Tweaks Optimization: Removed some related pbm tweaks and cpu/perf tweak with some adjustments
- Optimized Daemon Flow...


## Stellarium 5.1
### • Changelog
- Fixed an issue where app Force Closed issue in Miui and HyperOS Roms
- Fixed an issue where MediaTek Settings / Snapdragon Settings Labeled as unavailable in some Roms
- Fixed an issue where profile got stuck between powersave and balanced profiles
- Fixed an issue where module installation got stuck while installing manager apps
- Update the FSTrim script
- Optimizing Daemon Flows
- feat(i18n): expand localization from 17 to 84 languages with revised translations
- Add 67 new language localizations (af, am, as, az, be, bg, bn, bs,
  ca, cs, da, el, en-rAU, en-rCA, en-rGB, en-rIN, es-rUS, et, eu, fa,
  fi, fr-rCA, gl, gu, hr, hu, hy, iw, ka, kk, km, kn, ko, ky, lo, lt,
  lv, mk, ml, mn, mr, ms, my, nb, ne, nl, or, pa, pt-rBR, pt-rPT, ro,
  si, sk, sl, sq, sr, b+sr+Latn, sv, sw, ta, te, th, uk, ur, uz, zh-rHK,
  zh-rTW, zu) by @YIDYIF
- Revise all existing translations (ar, de, es, fr, hi, in, it, ja, ko,
  pl, pt, ru, tl, tr, vi, zh-rCN) by @YIDYIF


## Stellarium 5.0.4
### • Changelog
- Fixed an Anti-Bootloop issue on KSU Metamodule mode
- Refactored AZenith Service to a **Fully Event-Driven** 
- Removed the refresh rates mapping data (everything related to refresh rates are maintained by manager now)
- Try Fix an issue where Java Daemon always crashed in Miui Roms
- Lower the minimum supported Android to **Android 10 (SDK 29)**


## Stellarium 5.0
### • Changelog
- **Major UI Overhaul**: Implemented a significant redesign of the user interface for a cleaner and more modern experience.
- Added a new Setup Screen/Onboarding wizard for first-time installations.
- Added a shortcut button in the top-right corner to quickly access Reboot options.
- Added options to Backup and Export configurations.
- Enhanced the "Save Log" feature with options to either share/send or save the log files directly.
- Added a feature to explicitly select available Bypass Charging paths on the user's device.
- Added a **Quick Settings (QS) Tile** shortcut to easily switch profiles while in Manual Mode.
- Added a new toggle option to enable or disable **FPSGO** in the Performance Profile.
- Added an option to change the **Custom Governor** specifically for the Performance Profile.
- Added an option to change the **Mali GPU Governor** (for MediaTek devices).
- Added a new toggle option allowing users to enable or disable the homescreen banner.
- Added a new "ExpressiveBlur" option.
- Added a new "Spec2025" option.
- Removed the option to manually select renderers directly from the Tweak Page.
- Added translations for Arabic, German, Spanish, French, Hindi, Indonesian, Italian, Japanese, Korean, Polish, Portuguese, Russian, Tagalog, Turkish, Vietnamese, and Chinese.

**Backend & Performance:**
- **Compatibility Update**: Raised the minimum supported Android version to **Android 11 (SDK 30)**.
- Fully migrated the **Tweak script** and **Utility script** to **Rust** for maximum execution speed and safety.
- Integrated a new **Java Companion (System Monitor)** directly into the AZenith App.
- Refactored AZenith Service to a **semi Event-Driven** architecture for faster response times and improved efficiency.
- Added a simple **Antibootloop** protection mechanism to prevent system hangs on startup.
- Added file-based configuration saving for **Refresh Rate mapping**, fixing a widespread bug where devices incorrectly applied refresh rate values.
- Added new system optimizations including **TCP tweaks, Schedstat, IO tweaks, and Virtual Memory (VM) tuning**.
- Fixed an issue where **DND (Do Not Disturb) Mode** would automatically turn off upon exiting a game, even if it was manually enabled beforehand.
- Fixed erratic behavior in the **Renderer engine** where it occasionally failed to apply selected renderers or fallback to correct default values.
- Fixed an issue where some devices unexpectedly locked to the lowest frequency continuously.
- Fixed a bug where **MediaTek** devices failed to lock to maximum frequencies in Performance Mode.


## Stellarium 4.5
### • Changelog - CI 1213-57ff2ab
- Fix initiate logic on Limit Freq slider 
- Added flag to restore normal frequencies when limit freq is Disabled

### • Changelog - CI 1210-b24daOd
- Migrate manager from WebUI to Manager APP
- Improved Bypass Charging logic, and added Compatibility Checks, Go to **Tweak Settings > Bypass Charging > Compatibility Check.**
- Added Per-Apps Tweak Settings
- Fix a bug where **JIT Compiler** causing screen freeze at Startup
- Refactoring Disable Thermal Script
- Added more nodes for Bypass Charge
- Improved Daemon flow and fixes some Bugs
- Added 10s wait after screen off in **Performance Profile**
- Adjusted Polling Interval to 1s
- Revert Daemon state use properties, and use .lock file instead


## Stellarium 4.3
### • Changelog - CI 1070-b60aaa9
- Fix data in Device Recognition Files

### • Changelog - CI 1061-1cd43a4
- Implement native parsing for dumpsys and dropped grep and awk filter
- Improve App Process detection by switching from /proc/{}/cmdline to dumpsys activity activities for more accurate PID detections
- Reduced Daemon loops from 5s all condition to 2s and 700ms in-game
- Adjusted Performance Profiles in Lite mode to minimize lag in game scenario
- Fully rewrite the game preload logic... preloaded all apk files with budget 500MB
- Fixed an issue where the profiler settings did not trigger the Profile changes
- Update WebUI with a cleaner, and modern layout
- Added support for Monet(Material You) Dynamic Color via Webuix/KSU API
- Reworked Applist settings
- Added Save and Load Config/Presets, Supported in: 
   • KernelSU 2.1.1 
   • KernelSU Next CI/Upcoming Updates
   • KowSU
- Added Custom Banner (same compatibility as load config)
- Update Chipset Name recognition databases with 900+ Entries
- Added Device Name recognition databases with 3000+ Entries
- Saved applist now doesn't replace the old one after updating azenith
- Refactor uninstaller script


## Stellarium 4.2
### • Changelog
- Added ID, KR, JA, JV, and ZN translation in the WebUI
- Added gpu mali 'power_policy' for MediaTek
- Fix an issue where I/O Scheduler setting didn't show up in some device
- Added AI ThermalCore Service by: @rianixia
- Improve I/O Sched Parser in Initialization
- Improve Game Preload Logic, fixed ram overload if user were in game for too long
- Fixed an issue where performance profile always reapplies if Game Preload is active
- Some refining in the WebUI, make the cleaner looks
- Fully fixed random reboot in WebUI
- Improving log message for better readability.
- Fix Game Preload toggle won't checked


## Stellarium 4.0
### • Changelog
- Underscale settings now using option based on percentage
- Added light theme on webui(follow system)
- Readded Manual/Idle Mode with new logic
- Expose the Profiler Interface in the daemon | access by running "sys.azenith-profiler 1|2|3"
- Drop "dumpsys" detection to reduce overhead
- Fix CPUfreq limiter to correctly apply the selected frequency
- Reduce loop interval from 15sec to 5sec (45sec if Preload is active)
- Improve logging message for more detailed Information 
- Fixed random reboot on WebUI
- Reduced load time when opening WebUI
- Some redesign in the WebUI with new banner, avatar, layout etc...
- Minor optimization in daemon flow...


## Stellarium 3.8
### • Changelog
- Added I/O Scheduler settings
- Fix an issue where webui causing a random reboot
- Update sf settings based on carlotta render tweak
- Remove button to change profile in Idle mode
- Fix an issue where game preload keep reapplying performance profile while running
- Some optimization in background flow...


## Stellarium 3.6
### • Changelog
- Re Added Lite mode
- Add Resolution Changer / Underscale
- Color Scheme a.k.a Color boost now applied on boot
- Migrate restover azenith config into persistence properties
- Remove force target opp index
- Remove custom game governor(performance by default)
- Limit cpu frequency now applied in both balanced and powersaves profiles
- Fixed an anomaly where GamePreload left zombie processes
- Frequency now applied periodically to keep its value
- Other improvements in backend services


## Stellarium 3.4
### • Changelog 
- Major changes in backend flow
- Replace file-based saving value with persistence.prop.
- Add an option to enable or disable Toast notification(enabled by default).
- switch cat with getprop to increase efficiency.
- Resolved issue where cpufreq locked at max in Powersave mode.
- Implement android logcat (system logging) in daemon and sh script, check using "logcat | grep -i azenith"
- Add Disable tracing option.
- Add JIT(Just In Time) Option.
- Updated uninstaller.sh to correctly remove symlinks from /ksu/bin and /ap/bin.
- Daemon state is now stored in system prop, check using "getprop | grep azenith"
- Improving logging messages for better readability
- Restructuring codes...


## Stellarium 3.3
### • Changelog
- Fix CPU Governor Permission and Cpu Frequency anomalies
- Fix Webui Governor Settings (missing permissions)
- Remove Scheduler settings
- Remove all vm settings
- Remove tcp settings
- Remove Swappines settings
- Improving flow mechanism
- Added tweak script for exynos, tensor, and unisoc
- Reducing module size
- Improving soc recognition logic
- Improve ksu exec logic


## Stellarium 3.1
### • Changelog
- Add searchbar for gamelist edit in WebUi
- Update mediatek disable thermal
- Refactoring codes...


## Stellarium 3.0
### • Changelog
- Compile with ndk-build to support MultiArch
- Rebrand to universal performance module
- Fix missing function call in script
- Add module banner for KernelSU Next
- Use symlink for ksu/apatch
- Fix cpu recognition not detecting some specific chipset
- Add verify sha256
- Fix missing custom governor file in installation


## Stellarium 2.8
### • Changelog
- Update : Initial Support for Snapdragon
- Change : FSTrim is not set on boot now
- Update : Added an Option to Change Performance Governor
- Update : Added Lock Mode / Disable AI, Run Performance and Powersave Profile through the WebUI
- Change : Fix An issue where WebUI is lag on some devices
- Update : Disable Vsync now supports 60hz/90hz/120hz
- Change : Refactoring script and other improvement on flow and Logic


## Stellarium 2.6
### • Changelog
- Change : Change the logic of the slider in webUi and optimize it for low end devices
- Change : Compress webui and convert it gif to Webp
- Change : Restructure the webui script to make it lighter
- Change : increase the interval for Real time monitoring


## Stellarium 2.5
### • Changelog
- Update : Added color scheme settings based on Zirelia 1.0
- Change : Removed Lite Mode
- Change : Migrate to C Daemon based on Encore 4.5 (Thanks to Rem01Project for OpenSource EncoreDaemon)
- Fix : Fixed a condition where cpu frequency won't set to default after using ECO Mode
- Update : Added toggle to enable GPU Mali Scheduling
- Update : Added toggle to enable FPSGO and GED Parameters (it was applied by default before)
- Update : Added toggle to enable Scheduler Tunes (it was applied by default before)
- Change : Removed ML Prior and Replace it to App priority settings
- Update : Added Real time monitoring Ram Usage and Cpu Frequency on WebUI
- Change : Refine WebUI a little bit to improve UX
- Change : Change UP_RATE limit from 7000 => 7500
- Change : Change DOWN_RATE limit from 15000 => 14000
- Change : Increase Swappiness from 10 => 20
- Change : Increase nr_request from 64 => 128
- Change : Increase read_ahead_kb from 128 => 256
- Change : Decrease dirty_background_ratio from 35 => 10
- Change : Decrease dirty_ratio from 30 => 20
- Change : Decrease vfs_cache_pressure from 120 => 80
- Change : Decrease dirty_expire_centisecs from 400 => 300
- Change : Decrease dirty_writeback_centisecs from 6000 => 3000
- Change : Increase stat_interval from 10 => 20
- Change : Disable compaction_proactiveness from 1 => 0
- Change : Disable watermark_boost_factor from 1 => 0
- Change : Decrease watermark_scale_factor from 50 => 20
- Change : Decrease vfs_cache_pressure from 100 => 40
- Change : Decrease perf_cpu_time_max_percent from 3 => 1


## Stellarium 2.4
### • Changelog
- Changes : Redesign the WebUI a little bit to enhance stability and user experiences
- Updates : Add 2 new profiles, ECO Mode(Powersave) and Balanced Performance(Lite Mode)
- Updates : Remove toggle to force performance profile manually because it's buggy and unstable
- Fixes : Fix a problem where webui won't load after restarting Daemon
- Fixes : Restarting Daemon now doesn't take times and restart immediately (It took 45 Seconds in AZenith 2.0)
- Changes : Remove button to Kill the service since we don't really have to use it
- Changes : Move all startup process from service.sh to main AZenith Process for faster process and reduce child process
- Update : Add new logic to change from Balanced profile to ECO Mode and vice versa
- Change : New Logging method for better Readability, I also added Preload Log to check all game libraries that has been processed by VMT
- Update : New Logic to change profiler, using 2 different dumpsys in different flow but still in the same loop, this is prevent a bug where performance profile always run without opening any games.
- Changes : Daemon now run directly to improve responsiveness and faster process
- Changes : Move all AZenith file libraries from /AZenith/libs to /AZenith/system/bin
- Changes : Merge some small process to one single flow
- Updates : Add toggle to enable Lite Mode (balanced Performance)
- Changes : Limit Max Frequency now only work on ECO Mode and Lock High Frequency works only in High Performance Mode
- Updates : Add new path to bypass charging : /mt-battery/disable_charger


## Stellarium 2.0
### • Changelog
- Increase Loop delay to 35 Seconds when Using GamePreload to reduce usage
- Fix bootloop issue on some devices
- Fix Bypass Charge Checking when Installing Module
- Adjust Surfaceflinger Value
- Removed System.prop 
- Bypass charge now only supports Specific Devices!


## Stellarium 1.9
### • Changelog
- Introducing Game Preload, Preload game libs to memory to reduce load time and minimize lag
- Ram Freed, Kill background apps when entering performance profiles to reduce ram usage
- WebUi: added loading screen on WebUI, let everything to load before accessing WebUI
- WebUi: Now chipset automatically detect name, it'll use it's marketing name instead using the codename
- Removed the script to kill mlbb when it's in the background for too long
- Adjust the monitoring loops to 15 S
- Drop PID detection and using dumpsys activity recents instead
- Refining Module Logging, now it has 2 logging files, /data/AZenith/AZenith.log && /data/AZenith/AZenithMon.log thanks to @kanaochar


## Stellarium 1.8 R2
### • Changelog
- Fix Profiler, some settings wouldn't work without this one


## Stellarium 1.8 R1
### • Changelog
- Optimizing Script
- Added a script to clear background apps on Performance Profiles


## Stellarium 1.7
### • Changelog
- Optimize Performance Script and Tweak
- Added Feature to Underclock CPU Frequency
- Rebrand to Universal MediaTek Modules
- Optimize Monitoring Service
- Fix a bug where service won't start after being restarted
- Added KillLogger
- Fix a bug where ML High Prior always killed the Monitoring Service


## Stellarium 1.2
### • Changelog
- Fix a bug where service won't start again after being disabled
- Fix Volt Opt wont save the Value before Disabling it
- Adjust monitoring loop to 10 Seconds
- Change some shell Notification
- Reworked Something in WebUI
- Droped Kill Logger
- Some rework on Monitoring Service (Background Service)


## Stellarium 1.0
### • Changelog
- Initial Release on Github
- Sync with Encore 2.3 WebUi
- Added FSTrim (Adjustable in Webui)
- Fixed Bypass Charge won't active in Perf Mode
- Add Zenith Thermal (Adjustable in Webui)
- Add Disable Vsync (Can be Applied in Webui)
- Add Kill Logger
- Adjustable Performance mode (Automatically kill the Service)
- Fix a bug PID is running twice when restarting services
- Restarting Service now will took 15 Seconds until its start the service.
