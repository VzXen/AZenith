package zx.azenith.ui.util

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.topjohnwu.superuser.Shell
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.abs

/**
 * GPU clock steps offered by the cap menus, in MHz.
 *
 * The kernel OPP table is read at runtime instead of hardcoding one SoC's
 * frequencies, then only the top eight steps are kept because the lower ones
 * are not useful for gaming. [FALLBACK] matches Helio G99 so the menu still
 * works if root output is unavailable.
 */
object GpuCapOptions {
    val FALLBACK = listOf(1750, 1700, 1650, 1500, 1400, 1300, 1100, 1003)

    fun read(): List<Int> {
        val paths = listOf(
            "/proc/gpufreqv2/gpu_working_opp_table",
            "/proc/gpufreqv2/gpu_signed_opp_table",
            "/proc/gpufreqv2/stack_working_opp_table",
            "/proc/gpufreq/gpufreq_opp_dump",
        )
        val command = paths.joinToString("; ") { "cat $it 2>/dev/null" }
        val result = runCatching { Shell.cmd(command).exec() }.getOrNull()
        val raw = if (result?.isSuccess == true) result.out.joinToString("\n") else ""
        return parse(raw)
    }

    fun parse(raw: String): List<Int> {
        val freqRegex = Regex("freq\\s*[:=]\\s*(\\d+)", RegexOption.IGNORE_CASE)
        return freqRegex.findAll(raw)
            .mapNotNull { match ->
                val value = match.groupValues[1].toLongOrNull() ?: return@mapNotNull null
                val mhz = if (value > 100_000) value / 1000 else value
                if (mhz in 100..3000) mhz.toInt() else null
            }
            .distinct()
            .sortedDescending()
            .take(8)
            .toList()
            .ifEmpty { FALLBACK }
    }
}

@Composable
fun rememberGpuCapMhzValues(): List<Int> {
    var values by remember { mutableStateOf(GpuCapOptions.FALLBACK) }
    LaunchedEffect(Unit) {
        values = withContext(Dispatchers.IO) { GpuCapOptions.read() }
    }
    return values
}

/**
 * Index in a cap menu whose first entry is the "Disabled"/"default" sentinel.
 * Legacy percentage values (5.6.x) are mapped to the nearest MHz step so the
 * menu still shows a sensible selection instead of falling back to Disabled.
 */
fun gpuCapSelectedIndex(value: String, values: List<Int>): Int {
    val direct = values.indexOf(value.trim().toIntOrNull())
    if (direct >= 0) return direct + 1

    val raw = value.trim().trimEnd('%')
    val legacy = raw.toIntOrNull() ?: return 0
    if (legacy !in 50..100) return 0

    val top = values.firstOrNull() ?: return 0
    val target = top * legacy / 100
    val nearest = values.indices.minByOrNull { abs(values[it] - target) } ?: return 0
    return nearest + 1
}
