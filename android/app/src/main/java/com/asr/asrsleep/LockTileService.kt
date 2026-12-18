package com.asr.asrsleep

import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.widget.Toast

class LockTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        qsTile?.apply {
            state = Tile.STATE_INACTIVE
            label = getString(R.string.tile_lock_label)
            updateTile()
        }
    }

    override fun onClick() {
        super.onClick()
        val appContext = applicationContext

        qsTile?.apply {
            state = Tile.STATE_ACTIVE
            updateTile()
        }

        Thread {
            val (message, success) = try {
                SleepWidgetProvider.sendLockCommand(appContext)
            } catch (e: Exception) {
                Pair("ПК недоступен", false)
            }
            SleepWidgetProvider.vibrateFeedback(appContext, success)

            Handler(Looper.getMainLooper()).post {
                Toast.makeText(appContext, message, Toast.LENGTH_SHORT).show()
                qsTile?.apply {
                    state = Tile.STATE_INACTIVE
                    updateTile()
                }
            }
        }.start()
    }
}
