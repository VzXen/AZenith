/*
 * Copyright (C) 2026-2027 Zexshia
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

@file:OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)

package zx.azenith.ui.subscreens

import zx.azenith.ui.theme.azShape


import zx.azenith.ui.navigation.safePopBackStack
import android.app.Activity
import android.content.Context
import android.os.Build
import android.view.WindowManager
import android.widget.Toast
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.rounded.*
import androidx.compose.material.icons.automirrored.rounded.List
import androidx.compose.material.icons.filled.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.*
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.navigation.NavController
import com.topjohnwu.superuser.Shell
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt
import zx.azenith.R
import zx.azenith.ui.component.*
import zx.azenith.ui.util.ConfigUtils
import zx.azenith.ui.util.RebootManager
import zx.azenith.ui.util.getChipsetVendor
import zx.azenith.ui.util.gpuCapSelectedIndex
import zx.azenith.ui.util.rememberGpuCapMhzValues


/**
 * Which LazyColumn item holds each searchable row, so a search result can scroll
 * to it. Positional: the list is built inline inside the screen and the rows
 * carry no keys of their own.
 */
private val PREFS_ROW_ITEMS: Map<String, Int> = mapOf(
    "prefs.gpu_cap" to 2,
    "prefs.gpu_mali" to 2,
    "prefs.ged_aniso" to 2,
    "prefs.sustained_gaming" to 2,
    "prefs.dynamic_gpu_cap" to 2,
    "prefs.ue4_affinity" to 2,
    "prefs.jit" to 2,
    "prefs.ksm" to 2,
    "prefs.gaming_memory" to 2,
    "prefs.gaming_io" to 2,
    "prefs.logd" to 2,
    "prefs.sched_tunes" to 2,
    "prefs.section" to 1,
    "prefs.sfl" to 2,
    "prefs.sf_image" to 2,
    "prefs.touch_rate" to 2,
    "prefs.thermals" to 2,
    "prefs.external_thermal" to 2,
    "prefs.thermal_guard" to 2,
    "prefs.thermal_guard_temp" to 2,
    "prefs.thermal_guard_battery" to 2,
    "prefs.launch_boost" to 2,
    "prefs.launch_boost_duration" to 2,
    "prefs.launch_mem_io" to 2,
    "prefs.trace" to 2,
    "prefs.walt_tunes" to 2,)

@Composable
fun PreferenceTweakScreen(navController: NavController) {
    val scrollBehavior = TopAppBarDefaults.pinnedScrollBehavior(rememberTopAppBarState())
    val context = LocalContext.current
    val listState = rememberLazyListState()
    RegisterGamepadActions(
        enabled = true,
        onBack = {
            navController.safePopBackStack()
            true
        },
        scrollState = listState,
    )

    // Search results land here: entry id -> the LazyColumn item
    // holding that row.
    val jumpPulse = listState.searchJumpTarget(
        owns = { it.startsWith("prefs.") },
        indexOf = { id -> PREFS_ROW_ITEMS[id] }
    )
    val colorScheme = MaterialTheme.colorScheme
    val coroutineScope = rememberCoroutineScope()

    var socType by remember { mutableStateOf<String?>(null) }
    var schedTunes by remember { mutableStateOf<Boolean?>(null) }
    var sflstate by remember { mutableStateOf<Boolean?>(null) }
    var jitstate by remember { mutableStateOf<Boolean?>(null) }
    var malischedstate by remember { mutableStateOf<Boolean?>(null) }
    var gpuCap by remember { mutableStateOf<String?>(null) }
    var externalThermal by remember { mutableStateOf<Boolean?>(null) }
    var sustainedGaming by remember { mutableStateOf<Boolean?>(null) }
    var dynamicGpuCap by remember { mutableStateOf<Boolean?>(null) }
    var ue4Affinity by remember { mutableStateOf<Boolean?>(null) }
    var thermalGuard by remember { mutableStateOf<Boolean?>(null) }
    var thermalGuardTemp by remember { mutableIntStateOf(45) }
    var thermalGuardBattery by remember { mutableIntStateOf(15) }
    var launchBoost by remember { mutableStateOf<Boolean?>(null) }
    var launchBoostDuration by remember { mutableIntStateOf(25) }
    var launchMemIo by remember { mutableStateOf<Boolean?>(null) }
    var gedAnisoState by remember { mutableStateOf<Boolean?>(null) }
    var ksmState by remember { mutableStateOf<Boolean?>(null) }
    var gamingMemory by remember { mutableStateOf<Boolean?>(null) }
    var gamingIo by remember { mutableStateOf<Boolean?>(null) }
    var waltTunes by remember { mutableStateOf<Boolean?>(null) }
    var sfImageState by remember { mutableStateOf<Boolean?>(null) }
    var touchRateState by remember { mutableStateOf<Boolean?>(null) }
    var DTraces by remember { mutableStateOf<Boolean?>(null) }
    var dlogcat by remember { mutableStateOf<Boolean?>(null) }
    var distherm by remember { mutableStateOf<Boolean?>(null) }
    val gpuCapValues = rememberGpuCapMhzValues()

    // Load all properties asynchronously - skeleton shows immediately while loading
    LaunchedEffect(Unit) {
        val (loadedVendor, cfg) = withContext(Dispatchers.IO) {
            getChipsetVendor(context) to ConfigUtils.load()
        }
        socType = loadedVendor
        schedTunes = cfg.schedtunes
        sflstate = cfg.sfl
        jitstate = cfg.justintime
        malischedstate = cfg.maliSched
        gpuCap = cfg.gpuCap
        externalThermal = cfg.externalThermal
        sustainedGaming = cfg.sustainedGaming
        dynamicGpuCap = cfg.dynamicGpuCap
        ue4Affinity = cfg.ue4Affinity
        thermalGuard = cfg.thermalGuard
        thermalGuardTemp = cfg.thermalGuardTemp.coerceIn(35, 65)
        thermalGuardBattery = cfg.thermalGuardBattery.coerceIn(5, 40)
        launchBoost = cfg.launchBoost
        launchBoostDuration = cfg.launchBoostDuration.coerceIn(10, 60)
        launchMemIo = cfg.launchMemIo
        gedAnisoState = cfg.gedAniso
        ksmState = cfg.ksm
        gamingMemory = cfg.gamingMemory
        gamingIo = cfg.gamingIo
        waltTunes = cfg.walttunes
        sfImageState = cfg.sfImage
        touchRateState = cfg.touchRate
        DTraces = cfg.disableTrace
        dlogcat = cfg.killLogd
        distherm = cfg.disableThermal

        // Capture baselines after all values are loaded
        if (socType != null && schedTunes != null && sflstate != null && jitstate != null && 
            malischedstate != null && gpuCap != null && gedAnisoState != null && ksmState != null &&
            waltTunes != null && sfImageState != null && touchRateState != null &&
            DTraces != null && dlogcat != null && distherm != null && thermalGuard != null) {
            RebootManager.captureBaselineOnce("pref_schedtunes", schedTunes!!)
            RebootManager.captureBaselineOnce("pref_SFL", sflstate!!)
            RebootManager.captureBaselineOnce("pref_justintime", jitstate!!)
            RebootManager.captureBaselineOnce("pref_malisched", malischedstate!!)
            RebootManager.captureBaselineOnce("pref_walttunes", waltTunes!!)
            RebootManager.captureBaselineOnce("pref_disabletrace", DTraces!!)
            RebootManager.captureBaselineOnce("pref_logd", dlogcat!!)
            RebootManager.captureBaselineOnce("pref_DThermal", distherm!!)
        }
    }

    // --- Reboot confirm dialog plumbing ---
    var pendingToggle by remember { mutableStateOf<(() -> Unit)?>(null) }
    val rebootDialog = rememberConfirmDialog(
        onConfirm = {
            pendingToggle?.invoke()
            pendingToggle = null
        },
        onDismiss = { pendingToggle = null }
    )

    fun toggleWithRebootCheck(key: String, isChecked: Boolean, apply: () -> Unit) {
        if (RebootManager.wouldRequireReboot(key, isChecked)) {
            pendingToggle = apply
            rebootDialog.showConfirm(
                title = context.getString(R.string.dialog_reboot_required_title),
                content = context.getString(R.string.reboot_required_content),
                confirm = context.getString(R.string.yes),
                dismiss = context.getString(R.string.no)
            )
        } else {
            apply()
        }
    }
    // ---------------------------------------


    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        topBar = { PreferenceTweakTopAppBar(
            onBack = { navController.safePopBackStack() },
            scrollBehavior = scrollBehavior
            ) 
        },
        contentColor = ScaffoldContentColor(),
        containerColor = ScaffoldContainerColor(colorScheme.surface)
    ) { innerPadding ->
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .hazePageSource()
                .gamepadScreenEntry(scopeKey = "subscreen:preferenced"),
            contentPadding = PaddingValues(
                top = innerPadding.calculateTopPadding(),
                start = 16.dp,
                end = 16.dp,
                bottom = 16.dp + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
            )
        ) {

            item {
                Spacer(modifier = Modifier.height(16.dp))
                ExpressiveList(
                    content = listOf {
                        ExpressiveInfoCard(
                            supportingContent = { Text(text = stringResource(R.string.str_apply_add_on_configurations_ta)) },
                            leadingContent = { LeadingIcon(icon = Icons.Filled.Info) },
                            containerColor = colorScheme.surfaceContainerLow,
                            onClick = {}
                        )
                    }
                )
            }

            item { JumpRow(activeId = jumpPulse, entryId = "prefs.section", highlightShape = azShape(14.dp)) { PrefSectionTitle(stringResource(R.string.section_prefstweaks)) } }
                        item {
                            if (socType != null && schedTunes != null && sflstate != null && jitstate != null && 
                                malischedstate != null && gpuCap != null && gedAnisoState != null && ksmState != null &&
                                waltTunes != null && sfImageState != null && touchRateState != null &&
                                DTraces != null && dlogcat != null && distherm != null && thermalGuard != null) {

                                val isMediaTek   = socType == "mediatek"
                                val isSnapdragon = socType == "qualcomm"

                                ExpressiveList(
                        content = buildList {
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.sched_tunes") {
                                    ExpressiveSwitchItem(
                                                                        icon = Icons.Rounded.Tune,
                                                                        title = stringResource(R.string.sched_tunes),
                                                                        summary = stringResource(R.string.sched_tunes_desc),
                                                                        checked = schedTunes!!,
                                                                        onCheckedChange = { isChecked ->
                                                                            toggleWithRebootCheck("pref_schedtunes", isChecked) {
                                                                                schedTunes = isChecked
                                                                                ConfigUtils.setBool("schedtunes", isChecked)
                                                                                RebootManager.checkAgainstBaseline("pref_schedtunes", isChecked)
                                    
                                                                                if (isChecked && waltTunes == true) {
                                                                                    waltTunes = false
                                                                                    ConfigUtils.setBool("walttunes", false)
                                                                                    RebootManager.checkAgainstBaseline("pref_walttunes", false)
                                                                                }
                                                                            }
                                                                        }
                                                                    )
                                }
                            }
                            add {
                                Box(modifier = Modifier.alpha(if (isSnapdragon) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.walt_tunes") {
                                        ExpressiveSwitchItem(
                                                                                icon = Icons.Rounded.Timeline,
                                                                                title = stringResource(R.string.walt_tunes),
                                                                                summary = if (isSnapdragon) stringResource(R.string.walt_tunes_desc) else stringResource(R.string.str_unavailable_snapdragon),
                                                                                checked = waltTunes!!,
                                                                                enabled = isSnapdragon,
                                                                                onCheckedChange = { isChecked ->
                                                                                    toggleWithRebootCheck("pref_walttunes", isChecked) {
                                                                                        waltTunes = isChecked
                                                                                        ConfigUtils.setBool("walttunes", isChecked)
                                                                                        RebootManager.checkAgainstBaseline("pref_walttunes", isChecked)
                                        
                                                                                        if (isChecked && schedTunes == true) {
                                                                                            schedTunes = false
                                                                                            ConfigUtils.setBool("schedtunes", false)
                                                                                            RebootManager.checkAgainstBaseline("pref_schedtunes", false)
                                                                                        }
                                                                                    }
                                                                                }
                                                                            )
                                    }
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.sfl") {
                                    ExpressiveSwitchItem(
                                                                        icon = Icons.Rounded.Layers,
                                                                        title = stringResource(R.string.sfl_latency),
                                                                        summary = stringResource(R.string.sfl_latency_desc),
                                                                        checked = sflstate!!,
                                                                        onCheckedChange = { isChecked ->
                                                                            toggleWithRebootCheck("pref_SFL", isChecked) {
                                                                                sflstate = isChecked
                                                                                ConfigUtils.setBool("sfl", isChecked)
                                                                                RebootManager.checkAgainstBaseline("pref_SFL", isChecked)
                                                                            }
                                                                        }
                                                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.sf_image") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Image,
                                        title = stringResource(R.string.sf_image),
                                        summary = stringResource(R.string.sf_image_desc),
                                        checked = sfImageState!!,
                                        onCheckedChange = { isChecked ->
                                            sfImageState = isChecked
                                            ConfigUtils.setBool("sf_image", isChecked)
                                            coroutineScope.launch(Dispatchers.IO) {
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings applysfimage ${if (isChecked) "1" else "0"}").exec()
                                            }
                                        }
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.touch_rate") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.TouchApp,
                                        title = stringResource(R.string.touch_rate),
                                        summary = stringResource(R.string.touch_rate_desc),
                                        checked = touchRateState!!,
                                        onCheckedChange = { isChecked ->
                                            touchRateState = isChecked
                                            ConfigUtils.setBool("touch_rate", isChecked)
                                            coroutineScope.launch(Dispatchers.IO) {
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings applytouchrate ${if (isChecked) "1" else "0"}").exec()
                                            }
                                        }
                                    )
                                }
                            }
                                add {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.jit") {
                                        ExpressiveSwitchItem(
                                                                                icon = Icons.Rounded.Bolt,
                                                                                title = stringResource(R.string.jit_compilation),
                                                                                summary = stringResource(R.string.jit_compilation_desc),
                                                                                checked = jitstate!!,
                                                                                onCheckedChange = { isChecked ->
                                                                                    toggleWithRebootCheck("pref_justintime", isChecked) {
                                                                                        jitstate = isChecked
                                                                                        ConfigUtils.setBool("justintime", isChecked)
                                                                                        RebootManager.checkAgainstBaseline("pref_justintime", isChecked)
                                                                                    }
                                                                                }
                                                                            )
                                    }
                                }
                                add {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.trace") {
                                        ExpressiveSwitchItem(
                                                                                icon = Icons.Rounded.TrackChanges,
                                                                                title = stringResource(R.string.disable_trace),
                                                                                summary = stringResource(R.string.disable_trace_desc),
                                                                                checked = DTraces!!,
                                                                                onCheckedChange = { isChecked ->
                                                                                    toggleWithRebootCheck("pref_disabletrace", isChecked) {
                                                                                        DTraces = isChecked
                                                                                        ConfigUtils.setBool("disable_trace", isChecked)
                                                                                        RebootManager.checkAgainstBaseline("pref_disabletrace", isChecked)
                                                                                    }
                                                                                }
                                                                            )
                                    }
                                }
                                add {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.logd") {
                                        ExpressiveSwitchItem(
                                                                                icon = Icons.AutoMirrored.Rounded.Notes,
                                                                                title = stringResource(R.string.disable_logging),
                                                                                summary = stringResource(R.string.disable_logging_desc),
                                                                                checked = dlogcat!!,
                                                                                onCheckedChange = { isChecked ->
                                                                                    toggleWithRebootCheck("pref_logd", isChecked) {
                                                                                        dlogcat = isChecked
                                                                                        ConfigUtils.setBool("kill_logd", isChecked)
                                                                                        RebootManager.checkAgainstBaseline("pref_logd", isChecked)
                                                                                    }
                                                                                }
                                                                            )
                                    }
                                }

                            add {
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.gpu_mali") {
                                        ExpressiveSwitchItem(
                                                                                icon = Icons.Rounded.DeveloperBoard,
                                                                                title = stringResource(R.string.gpu_mali),
                                                                                summary = if (isMediaTek) stringResource(R.string.gpu_mali_desc) else stringResource(R.string.str_unavailable_mediatek),
                                                                                checked = malischedstate!!,
                                                                                enabled = isMediaTek,
                                                                                onCheckedChange = { isChecked ->
                                                                                    toggleWithRebootCheck("pref_malisched", isChecked) {
                                                                                        malischedstate = isChecked
                                                                                        ConfigUtils.setBool("mali_sched", isChecked)
                                                                                        RebootManager.checkAgainstBaseline("pref_malisched", isChecked)
                                                                                    }
                                                                                }
                                                                            )
                                    }
                                }
                            }
                            add {
                                val gpuCapOptions = listOf("Disabled") + gpuCapValues.map { it.toString() }
                                val gpuCapLabels = listOf(stringResource(R.string.disabled)) + gpuCapValues.map { "$it MHz" }
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.gpu_cap") {
                                        ExpressiveDropdownItem(
                                            icon = Icons.Rounded.Memory,
                                            title = stringResource(R.string.gpu_power_cap),
                                            summary = if (isMediaTek) stringResource(R.string.gpu_power_cap_desc) else stringResource(R.string.str_unavailable_mediatek),
                                            items = gpuCapLabels,
                                            selectedIndex = gpuCapSelectedIndex(gpuCap ?: "Disabled", gpuCapValues),
                                            enabled = isMediaTek,
                                            onItemSelected = { index ->
                                                val value = gpuCapOptions.getOrElse(index) { "Disabled" }
                                                gpuCap = value
                                                ConfigUtils.set("gpu_cap", value)
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetGpuCap $value").submit()
                                            },
                                            focusKey = "prefs.gpu_cap"
                                        )
                                    }
                                }
                            }
                            add {
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.sustained_gaming") {
                                        ExpressiveSwitchItem(
                                            icon = Icons.Rounded.Thermostat,
                                            title = stringResource(R.string.sustained_gaming),
                                            summary = if (isMediaTek) stringResource(R.string.sustained_gaming_desc) else stringResource(R.string.str_unavailable_mediatek),
                                            checked = sustainedGaming == true,
                                            enabled = isMediaTek,
                                            onCheckedChange = { isChecked ->
                                                sustainedGaming = isChecked
                                                ConfigUtils.setBool("sustained_gaming", isChecked)
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetSustainedGaming ${if (isChecked) "1" else "0"}").submit()
                                            },
                                            focusKey = "prefs.sustained_gaming"
                                        )
                                    }
                                }
                            }
                            add {
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.dynamic_gpu_cap") {
                                        ExpressiveSwitchItem(
                                            icon = Icons.Rounded.Speed,
                                            title = stringResource(R.string.dynamic_gpu_cap),
                                            summary = if (isMediaTek) stringResource(R.string.dynamic_gpu_cap_desc) else stringResource(R.string.str_unavailable_mediatek),
                                            checked = dynamicGpuCap == true,
                                            enabled = isMediaTek,
                                            onCheckedChange = { isChecked ->
                                                dynamicGpuCap = isChecked
                                                ConfigUtils.setBool("dynamic_gpu_cap", isChecked)
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetDynamicGpuCap ${if (isChecked) "1" else "0"}").submit()
                                            },
                                            focusKey = "prefs.dynamic_gpu_cap"
                                        )
                                    }
                                }
                            }
                            add {
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.ue4_affinity") {
                                        ExpressiveSwitchItem(
                                            icon = Icons.Rounded.Memory,
                                            title = stringResource(R.string.ue4_affinity),
                                            summary = if (isMediaTek) stringResource(R.string.ue4_affinity_desc) else stringResource(R.string.str_unavailable_mediatek),
                                            checked = ue4Affinity == true,
                                            enabled = isMediaTek,
                                            onCheckedChange = { isChecked ->
                                                ue4Affinity = isChecked
                                                ConfigUtils.setBool("ue4_affinity", isChecked)
                                            },
                                            focusKey = "prefs.ue4_affinity"
                                        )
                                    }
                                }
                            }
                            add {
                                Box(modifier = Modifier.alpha(if (isMediaTek) 1f else 0.4f)) {
                                    JumpRow(activeId = jumpPulse, entryId = "prefs.ged_aniso") {
                                        ExpressiveSwitchItem(
                                            icon = Icons.Rounded.Image,
                                            title = stringResource(R.string.ged_aniso),
                                            summary = if (isMediaTek) stringResource(R.string.ged_aniso_desc) else stringResource(R.string.str_unavailable_mediatek),
                                            checked = gedAnisoState == true,
                                            enabled = isMediaTek,
                                            onCheckedChange = { isChecked ->
                                                gedAnisoState = isChecked
                                                ConfigUtils.setBool("ged_aniso", isChecked)
                                                Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetGedAniso ${if (isChecked) "1" else "0"}").submit()
                                            },
                                            focusKey = "prefs.ged_aniso"
                                        )
                                    }
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.ksm") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.CleaningServices,
                                        title = stringResource(R.string.ksm),
                                        summary = stringResource(R.string.ksm_desc),
                                        checked = ksmState == true,
                                        onCheckedChange = { isChecked ->
                                            ksmState = isChecked
                                            ConfigUtils.setBool("ksm", isChecked)
                                            Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetKsm ${if (isChecked) "1" else "0"}").submit()
                                        },
                                        focusKey = "prefs.ksm"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.gaming_memory") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Memory,
                                        title = stringResource(R.string.gaming_memory),
                                        summary = stringResource(R.string.gaming_memory_desc),
                                        checked = gamingMemory == true,
                                        onCheckedChange = { isChecked ->
                                            gamingMemory = isChecked
                                            ConfigUtils.setBool("gaming_memory", isChecked)
                                            Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetGamingMemory ${if (isChecked) "1" else "0"}").submit()
                                        },
                                        focusKey = "prefs.gaming_memory"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.gaming_io") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Storage,
                                        title = stringResource(R.string.gaming_io),
                                        summary = stringResource(R.string.gaming_io_desc),
                                        checked = gamingIo == true,
                                        onCheckedChange = { isChecked ->
                                            gamingIo = isChecked
                                            ConfigUtils.setBool("gaming_io", isChecked)
                                            Shell.cmd("/data/adb/modules/AZenith/system/bin/sys.azenith-profilesettings SetGamingIo ${if (isChecked) "1" else "0"}").submit()
                                        },
                                        focusKey = "prefs.gaming_io"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.thermals") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Thermostat,
                                        title = stringResource(R.string.disable_thermals),
                                        summary = stringResource(R.string.disable_thermals_desc),
                                        checked = distherm!!,
                                        onCheckedChange = { isChecked ->
                                            toggleWithRebootCheck("pref_DThermal", isChecked) {
                                                distherm = isChecked
                                                ConfigUtils.setBool("disable_thermal", isChecked)
                                                RebootManager.checkAgainstBaseline("pref_DThermal", isChecked)
                                            }
                                        }
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.external_thermal") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Thermostat,
                                        title = stringResource(R.string.external_thermal),
                                        summary = stringResource(R.string.external_thermal_desc),
                                        checked = externalThermal == true,
                                        onCheckedChange = { isChecked ->
                                            externalThermal = isChecked
                                            ConfigUtils.setBool("external_thermal", isChecked)
                                        },
                                        focusKey = "prefs.external_thermal"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.thermal_guard") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Shield,
                                        title = stringResource(R.string.thermal_guard),
                                        summary = stringResource(R.string.thermal_guard_desc),
                                        checked = thermalGuard == true,
                                        onCheckedChange = { isChecked ->
                                            thermalGuard = isChecked
                                            ConfigUtils.setBool("thermal_guard", isChecked)
                                        },
                                        focusKey = "prefs.thermal_guard"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.thermal_guard_temp") {
                                    ExpressiveSliderItem(
                                        icon = Icons.Rounded.Speed,
                                        title = stringResource(R.string.thermal_guard_temp),
                                        subtitle = stringResource(R.string.thermal_guard_temp_desc),
                                        badgeText = "${thermalGuardTemp}°C",
                                        sliderPosition = thermalGuardTemp.toFloat(),
                                        valueRange = 35f..65f,
                                        steps = 29,
                                        enabled = thermalGuard == true,
                                        onValueChange = { thermalGuardTemp = it.roundToInt() },
                                        onValueChangeFinished = {
                                            ConfigUtils.setInt("thermal_guard_temp", thermalGuardTemp)
                                        }
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.thermal_guard_battery") {
                                    ExpressiveSliderItem(
                                        icon = Icons.Rounded.BatteryAlert,
                                        title = stringResource(R.string.thermal_guard_battery),
                                        subtitle = stringResource(R.string.thermal_guard_battery_desc),
                                        badgeText = "${thermalGuardBattery}%",
                                        sliderPosition = thermalGuardBattery.toFloat(),
                                        valueRange = 5f..40f,
                                        steps = 34,
                                        enabled = thermalGuard == true,
                                        onValueChange = { thermalGuardBattery = it.roundToInt() },
                                        onValueChangeFinished = {
                                            ConfigUtils.setInt("thermal_guard_battery", thermalGuardBattery)
                                        }
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.launch_boost") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.RocketLaunch,
                                        title = stringResource(R.string.launch_boost),
                                        summary = stringResource(R.string.launch_boost_desc),
                                        checked = launchBoost == true,
                                        onCheckedChange = { isChecked ->
                                            launchBoost = isChecked
                                            ConfigUtils.setBool("launch_boost", isChecked)
                                        },
                                        focusKey = "prefs.launch_boost"
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.launch_boost_duration") {
                                    ExpressiveSliderItem(
                                        icon = Icons.Rounded.Timer,
                                        title = stringResource(R.string.launch_boost_duration),
                                        subtitle = stringResource(R.string.launch_boost_duration_desc),
                                        badgeText = "${launchBoostDuration}s",
                                        sliderPosition = launchBoostDuration.toFloat(),
                                        valueRange = 10f..60f,
                                        steps = 49,
                                        enabled = launchBoost == true,
                                        onValueChange = { launchBoostDuration = it.roundToInt() },
                                        onValueChangeFinished = {
                                            ConfigUtils.setInt("launch_boost_duration", launchBoostDuration)
                                        }
                                    )
                                }
                            }
                            add {
                                JumpRow(activeId = jumpPulse, entryId = "prefs.launch_mem_io") {
                                    ExpressiveSwitchItem(
                                        icon = Icons.Rounded.Memory,
                                        title = stringResource(R.string.launch_mem_io),
                                        summary = stringResource(R.string.launch_mem_io_desc),
                                        checked = launchMemIo == true,
                                        onCheckedChange = { isChecked ->
                                            launchMemIo = isChecked
                                            ConfigUtils.setBool("launch_mem_io", isChecked)
                                        },
                                        focusKey = "prefs.launch_mem_io"
                                    )
                                }
                            }
                        }
                    )
                } else {
                    SkeletonSettingsList(rowCount = 2)
                }
            }
        }
    }

    ConfirmDialogHost(handle = rebootDialog)
}

@Composable
fun PrefSectionTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(
            start = 12.dp,
            end = 12.dp,
            top = 16.dp,
            bottom = 8.dp
        )
    )
}

@Composable
fun PreferenceTweakTopAppBar(
    onBack: () -> Unit,
    scrollBehavior: TopAppBarScrollBehavior
) {
    val colorScheme = MaterialTheme.colorScheme

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .gamepadNotFocusable()
            .appBarFade(colorScheme.surface, scrollBehavior.state.overlappedFraction)
            .statusBarsPadding()
    ) {
        TopAppBar(
            title = { 
                Text(
                    text = stringResource(R.string.prefs),
                    fontWeight = FontWeight.Bold
                ) 
            },
            navigationIcon = {
                IconButton(
                    onClick = onBack,
                    modifier = Modifier.focusProperties { canFocus = false }
                ) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.cd_back))
                }
            },       
            colors = TopAppBarDefaults.topAppBarColors(
                containerColor = Color.Transparent,
                scrolledContainerColor = Color.Transparent
            ),
            scrollBehavior = scrollBehavior,
            windowInsets = WindowInsets(0, 0, 0, 0)
        )
    }
}