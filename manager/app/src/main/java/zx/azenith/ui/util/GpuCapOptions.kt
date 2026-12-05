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
 * The kernel OPP table is read at runtime, one table at a time, so the menu
 * only offers clocks the device actually exposes. There is deliberately no
 * hardcoded fallback list: if no table can be read the menus show only
 * "Disabled"/"Default" instead of pretending the GPU has frequencies from
 * another SoC.
 */
object GpuCapOptions {
    private val TABLES = listOf(
        "/proc/gpufreqv2/gpu_working_opp_table",
        "/proc/gpufreqv2/gpu_signed_opp_table",
        "/proc/gpufreqv2/stack_working_opp_table",
        "/proc/gpufreq/gpufreq_opp_dump",
    )

    fun read(): List<Int> {
        // Wait for the cached shell (root when granted) instead of racing the
        // first su prompt, which would read an empty table and leave the menu
        // with only the sentinel for the rest of the screen's lifetime.
        runCatching { Shell.getShell() }.getOrNull() ?: return emptyList()
        for (table in TABLES) {
            // Read each table on its own. Joining every `cat` into one command
            // made the exit status depend on the last path, so a missing
            // legacy node could discard a perfectly good gpufreqv2 table.
            val raw = runCatching {
                Shell.cmd("cat $table 2>/dev/null").exec()
            }.getOrNull()?.out?.joinToString("\n").orEmpty()
            val values = parse(raw)
            if (values.isNotEmpty()) return values
        }
        return emptyList()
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
            .toList()
    }
}

@Composable
fun rememberGpuCapMhzValues(): List<Int> {
    // Start empty so no other device's clocks are shown while the table is
    // being read; the menus render only the sentinel until the real list lands.
    var values by remember { mutableStateOf(emptyList<Int>()) }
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
