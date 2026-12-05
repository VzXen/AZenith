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

package zx.azenith.ui.util

import androidx.annotation.StringRes
import zx.azenith.R

/**
 * The renderer choices that Android 14+ HWUI actually implements.
 *
 * HWUI only reads `debug.hwui.renderer`, and only the exact value `skiavk`
 * selects the Vulkan pipeline. Every other value, including the old
 * `skiavkthreaded`, `skiaglthreaded`, `opengl`, `openglthreaded` and `vulkan`
 * names, is silently rendered with SkiaGL. Those dead entries are no longer
 * offered, and old configs are folded onto the two real pipelines here.
 */
object RendererCatalog {
    const val DEFAULT = "default"
    const val SKIA_GL = "skiagl"
    const val SKIA_VK = "skiavk"

    /** Written at boot by `sys.azenith-profilesettings vulkanprobe`. */
    private const val VULKAN_PROBE_PROP = "sys.azenith.vulkan_hwui"

    /**
     * Vulkan is offered only when the boot-time driver probe says HWUI can
     * actually initialize it: Android 14+ asks the first graphics queue family
     * for two queues and aborts every app when the driver exposes one. The ROM
     * flag (`ro.hwui.use_vulkan`) remains the fallback only until the device has
     * been probed, because some ROMs enable the path without a usable driver.
     */
    fun isVulkanSupported(): Boolean {
        when (PropertyUtils.get(VULKAN_PROBE_PROP, "").trim()) {
            "1" -> return true
            "0" -> return false
        }
        return PropertyUtils.get("ro.hwui.use_vulkan", "false").equals("true", ignoreCase = true) ||
            PropertyUtils.get("debug.hwui.renderer", "").equals(SKIA_VK, ignoreCase = true)
    }

    /**
     * Canonical key for the pipeline the device is really running. Unknown or
     * legacy property values are reported as SkiaGL because HWUI ignores them
     * on Android 14+.
     */
    fun effectiveRenderer(raw: String? = null): String {
        val value = raw ?: PropertyUtils.get("debug.hwui.renderer", "")
        return when {
            value.equals(SKIA_VK, ignoreCase = true) -> SKIA_VK
            value.equals(SKIA_GL, ignoreCase = true) -> SKIA_GL
            value.isNotBlank() -> SKIA_GL
            isVulkanSupported() -> SKIA_VK
            else -> DEFAULT
        }
    }

    /** Normalises a stored setting, including values written by older builds. */
    fun normalizeSetting(value: String?): String {
        val stored = value?.trim().orEmpty()
        return when {
            stored.isEmpty() || stored.equals(DEFAULT, ignoreCase = true) -> DEFAULT

            stored.equals(SKIA_VK, ignoreCase = true) ||
                stored.equals("vulkan", ignoreCase = true) ||
                stored.equals("skiavkthreaded", ignoreCase = true) ->
                if (isVulkanSupported()) SKIA_VK else SKIA_GL

            else -> SKIA_GL
        }
    }

    fun values(includeVulkan: Boolean = isVulkanSupported()): List<String> = buildList {
        add(DEFAULT)
        add(SKIA_GL)
        if (includeVulkan) add(SKIA_VK)
    }

    @StringRes
    fun labelRes(value: String?): Int = when (value?.lowercase()) {
        SKIA_VK -> R.string.renderer_skia_vk
        SKIA_GL -> R.string.renderer_skiagl
        else -> R.string.Renderer_Default
    }
}
