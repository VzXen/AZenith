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

import android.content.Context
import android.hardware.display.DisplayManager
import android.os.Build
import android.view.Display
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Thermostat
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import zx.azenith.BuildConfig
import zx.azenith.R
import zx.azenith.ui.component.ExpressiveList
import zx.azenith.ui.component.ExpressiveListItem
import zx.azenith.ui.component.LeadingIcon
import zx.azenith.ui.component.RegisterGamepadActions
import zx.azenith.ui.component.ScaffoldContainerColor
import zx.azenith.ui.component.ScaffoldContentColor
import zx.azenith.ui.component.gamepadScreenEntry
import zx.azenith.ui.component.hazePageSource
import zx.azenith.ui.navigation.safePopBackStack
import zx.azenith.ui.util.ConfigUtils
import zx.azenith.ui.util.GpuCapOptions
import zx.azenith.ui.util.PropertyUtils
import zx.azenith.ui.util.RendererCatalog
import zx.azenith.ui.util.RootUtils
import zx.azenith.ui.util.getChipsetName
import zx.azenith.ui.util.getSupportedRefreshRatesPicker
import java.io.File
import kotlin.math.roundToInt

private data class CapabilitySnapshot(
    val device: String = "Reading…",
    val soc: String = "Reading…",
    val android: String = "Reading…",
    val gpu: String = "Reading…",
    val renderer: String = "Reading…",
    val vulkan: String = "Reading…",
    val refreshRates: String = "Reading…",
    val currentRefreshRate: String = "Reading…",
    val gpuOpp: String = "Reading…",
    val governor: String = "Reading…",
    val thermalCore: String = "Reading…",
    val temperature: String = "Reading…",
    val guard: String = "Reading…",
    val profile: String = "Reading…",
    val module: String = "Reading…",
    val root: String = "Reading…"
)

@Composable
fun DeviceCapabilitiesScreen(navController: NavController) {
    val context = LocalContext.current
    val scrollBehavior = TopAppBarDefaults.pinnedScrollBehavior(rememberTopAppBarState())
    val listState = rememberLazyListState()
    var snapshot by remember { mutableStateOf(CapabilitySnapshot()) }

    RegisterGamepadActions(
        enabled = true,
        onBack = {
            navController.safePopBackStack()
            true
        },
        scrollState = listState,
        onScrollDelta = { delta ->
            scrollBehavior.state.heightOffset =
                (scrollBehavior.state.heightOffset - delta)
                    .coerceIn(scrollBehavior.state.heightOffsetLimit, 0f)
        },
    )

    LaunchedEffect(Unit) {
        snapshot = withContext(Dispatchers.IO) { collectSnapshot(context) }
    }

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        topBar = {
            AboutTopAppBar(
                title = stringResource(R.string.device_capabilities),
                onBack = { navController.safePopBackStack() },
                scrollBehavior = scrollBehavior
            )
        },
        contentColor = ScaffoldContentColor(),
        containerColor = ScaffoldContainerColor(MaterialTheme.colorScheme.surface)
    ) { innerPadding ->
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .hazePageSource()
                .gamepadScreenEntry(scopeKey = "subscreen:device-capabilities"),
            contentPadding = PaddingValues(
                top = innerPadding.calculateTopPadding(),
                start = 16.dp,
                end = 16.dp,
                bottom = 16.dp + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
            )
        ) {
            item {
                Spacer(modifier = Modifier.height(12.dp))
                AboutSectionTitle("Device")
            }
            item {
                ExpressiveList(
                    content = listOf(
                        { CapabilityRow(Icons.Rounded.Smartphone, "Model", snapshot.device) },
                        { CapabilityRow(Icons.Rounded.Memory, "SoC", snapshot.soc) },
                        { CapabilityRow(Icons.Rounded.Info, "Android", snapshot.android) },
                        { CapabilityRow(Icons.Rounded.Layers, "GPU", snapshot.gpu) },
                    )
                )
            }

            item {
                Spacer(modifier = Modifier.height(8.dp))
                AboutSectionTitle("Rendering")
            }
            item {
                ExpressiveList(
                    content = listOf(
                        { CapabilityRow(Icons.Rounded.Bolt, "HWUI renderer", snapshot.renderer) },
                        { CapabilityRow(Icons.Rounded.Shield, "Vulkan HWUI", snapshot.vulkan) },
                        { CapabilityRow(Icons.Rounded.Refresh, "Supported rates", snapshot.refreshRates) },
                        { CapabilityRow(Icons.Rounded.Refresh, "Current rate", snapshot.currentRefreshRate) },
                    )
                )
            }

            item {
                Spacer(modifier = Modifier.height(8.dp))
                AboutSectionTitle("Performance")
            }
            item {
                ExpressiveList(
                    content = listOf(
                        { CapabilityRow(Icons.Rounded.Speed, "GPU OPP table", snapshot.gpuOpp) },
                        { CapabilityRow(Icons.Rounded.Speed, "CPU governor", snapshot.governor) },
                        { CapabilityRow(Icons.Rounded.Thermostat, "ThermalCore", snapshot.thermalCore) },
                        { CapabilityRow(Icons.Rounded.Thermostat, "SoC temperature", snapshot.temperature) },
                        { CapabilityRow(Icons.Rounded.Shield, "Thermal guard", snapshot.guard) },
                    )
                )
            }

            item {
                Spacer(modifier = Modifier.height(8.dp))
                AboutSectionTitle("AZenith")
            }
            item {
                ExpressiveList(
                    content = listOf(
                        { CapabilityRow(Icons.Rounded.Person, "Active profile", snapshot.profile) },
                        { CapabilityRow(Icons.Rounded.Info, "Module version", snapshot.module) },
                        { CapabilityRow(Icons.Rounded.Shield, "Root access", snapshot.root) },
                    )
                )
            }

            item {
                Spacer(modifier = Modifier.height(12.dp))
                Text(
                    text = "Values are read when this screen opens. Pull out and open it again after changing a setting.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.outline
                )
            }
        }
    }
}

@Composable
private fun CapabilityRow(icon: ImageVector, title: String, value: String) {
    ExpressiveListItem(
        headlineContent = { Text(title) },
        supportingContent = { Text(value) },
        leadingContent = { LeadingIcon(icon = icon) }
    )
}

private fun collectSnapshot(context: Context): CapabilitySnapshot {
    val display = try {
        val manager = context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
        manager.getDisplay(Display.DEFAULT_DISPLAY)
    } catch (_: Exception) {
        null
    }

    val rates = getSupportedRefreshRatesPicker(context)
        .mapNotNull { it.toIntOrNull() }
        .filter { it > 0 }
        .distinct()
        .sorted()
    val currentRate = display?.refreshRate?.roundToInt() ?: 0

    val gpu = firstNonBlank(
        readText("/sys/class/kgsl/kgsl-3d0/gpu_model"),
        PropertyUtils.get("ro.hardware.egl"),
        PropertyUtils.get("ro.board.platform"),
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) Build.SOC_MODEL else "",
        Build.HARDWARE,
    )

    val governor = firstNonBlank(
        readText("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        RootUtils.readRootFile("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
    ).ifBlank { "Unknown" }

    val opp = runCatching { GpuCapOptions.read() }.getOrDefault(emptyList())
    val oppText = when {
        opp.isEmpty() -> "Not exposed by this kernel"
        else -> "${opp.size} steps · up to ${opp.first()} MHz"
    }

    val config = runCatching { ConfigUtils.load() }.getOrNull()
    val profile = runCatching { context.getString(RootUtils.getCurrentProfileRes()) }
        .getOrDefault("Unknown")
    val root = runCatching { RootUtils.isRootGranted() }.getOrDefault(false)

    val renderer = context.getString(
        RendererCatalog.labelRes(RendererCatalog.effectiveRenderer())
    )
    val vulkan = if (RendererCatalog.isVulkanSupported()) "Available" else "Not available"
    val temperature = readSocTempC().let { if (it > 0) "$it °C" else "Unreadable" }
    val guard = if (config?.thermalGuard == true) {
        "On · ${config.thermalGuardTemp}°C / ${config.thermalGuardBattery}%"
    } else {
        "Off"
    }

    return CapabilitySnapshot(
        device = listOf(Build.MANUFACTURER, Build.MODEL)
            .filter { it.isNotBlank() && it != Build.UNKNOWN }
            .joinToString(" ")
            .ifBlank { "Unknown" },
        soc = getChipsetName(context).ifBlank { "Unknown" },
        android = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
        gpu = gpu.ifBlank { "Unknown" },
        renderer = renderer,
        vulkan = vulkan,
        refreshRates = if (rates.isEmpty()) "Unknown" else rates.joinToString(" / ") + " Hz",
        currentRefreshRate = if (currentRate > 0) "$currentRate Hz" else "Unknown",
        gpuOpp = oppText,
        governor = governor,
        thermalCore = if (config?.thermalcore == true) "Enabled" else "Disabled",
        temperature = temperature,
        guard = guard,
        profile = profile,
        module = BuildConfig.VERSION_NAME,
        root = if (root) "Granted" else "Not granted"
    )
}

private fun readText(path: String): String = try {
    File(path).takeIf { it.isFile }?.readText()?.trim().orEmpty()
} catch (_: Exception) {
    ""
}

/**
 * Hottest CPU/SoC/GPU thermal zone, normalized from the milli-/deci-degree
 * units kernels use. Mirrors the daemon guard so the dashboard shows the same
 * number that drives the automatic profile drop.
 */
private fun readSocTempC(): Int {
    val zones = try {
        File("/sys/class/thermal").listFiles { file -> file.name.startsWith("thermal_zone") }
    } catch (_: Exception) {
        null
    } ?: return -1

    var best = -1
    for (zone in zones) {
        val kind = runCatching { File(zone, "type").readText().trim().lowercase() }
            .getOrNull() ?: continue
        val targeted = kind.contains("cpu") || kind.contains("soc") ||
            kind.contains("gpu") || kind.contains("tjmax")
        if (!targeted) continue
        val raw = runCatching { File(zone, "temp").readText().trim().toLong() }
            .getOrNull() ?: continue
        val celsius = when {
            raw <= 0 -> continue
            raw > 2_000 -> raw / 1_000
            raw > 200 -> raw / 10
            else -> raw
        }
        if (celsius in 10..120) best = maxOf(best, celsius.toInt())
    }
    return best
}

private fun firstNonBlank(vararg values: String?): String =
    values.firstOrNull { !it.isNullOrBlank() && it != Build.UNKNOWN }.orEmpty()
