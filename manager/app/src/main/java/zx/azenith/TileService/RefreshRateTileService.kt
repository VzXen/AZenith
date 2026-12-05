/*
 * Copyright (C) 2026-2027 Zexshia
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 * http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package zx.azenith.TileService

import android.content.Context
import android.content.Intent
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.view.Display
import kotlin.math.roundToInt
import zx.azenith.R
import zx.azenith.RefreshRateReceiver
import zx.azenith.ui.util.getSupportedRefreshRatesPicker

/**
 * Cycles through the refresh rates this panel actually reports.
 *
 * The selected mode is applied through the same `SET_FPS` receiver the manager
 * uses, so the hardware mode id lookup and `current_rr.txt` bookkeeping stay in
 * one place. The tile always shows the rate Android currently reports, not the
 * one that was last requested.
 */
class RefreshRateTileService : TileService() {

    private val handler = Handler(Looper.getMainLooper())

    override fun onStartListening() {
        super.onStartListening()
        updateTileState()
    }

    override fun onTileAdded() {
        super.onTileAdded()
        updateTileState()
    }

    override fun onClick() {
        super.onClick()
        val tile = qsTile ?: return
        if (tile.state == Tile.STATE_UNAVAILABLE) return

        val rates = supportedRates()
        if (rates.isEmpty()) {
            tile.state = Tile.STATE_UNAVAILABLE
            updateSubtitle(tile, getString(R.string.status_not_supported))
            tile.updateTile()
            return
        }

        val current = currentRefreshRate()
        val next = rates.firstOrNull { it > current } ?: rates.first()
        applyRate(next)

        // The receiver applies modes asynchronously; refresh the subtitle after
        // it has had a moment to touch SurfaceFlinger and current_rr.txt.
        updateSubtitle(tile, getString(R.string.refresh_rate_format, next.toString()))
        tile.state = Tile.STATE_ACTIVE
        tile.updateTile()
        handler.removeCallbacksAndMessages(null)
        handler.postDelayed({ updateTileState() }, 1_200L)
    }

    private fun applyRate(rate: Int) {
        val intent = Intent(this, RefreshRateReceiver::class.java).apply {
            action = "zx.azenith.SET_FPS"
            putExtra("fps", rate)
        }
        sendBroadcast(intent)
    }

    private fun updateTileState() {
        val tile = qsTile ?: return
        val current = currentRefreshRate()
        if (current <= 0) {
            tile.state = Tile.STATE_UNAVAILABLE
            updateSubtitle(tile, getString(R.string.status_not_supported))
        } else {
            tile.state = Tile.STATE_ACTIVE
            updateSubtitle(tile, getString(R.string.refresh_rate_format, current.toString()))
        }
        tile.updateTile()
    }

    private fun supportedRates(): List<Int> =
        getSupportedRefreshRatesPicker(this)
            .mapNotNull { it.toIntOrNull() }
            .filter { it > 0 }
            .distinct()
            .sorted()

    private fun currentRefreshRate(): Int {
        return try {
            val manager = getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
            val display = manager.getDisplay(Display.DEFAULT_DISPLAY)
            display?.refreshRate?.roundToInt() ?: 0
        } catch (_: Exception) {
            0
        }
    }

    private fun updateSubtitle(tile: Tile, text: String) {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
            tile.subtitle = text
        }
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }
}
