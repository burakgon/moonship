package com.bgnresearch.moonship

import android.app.PendingIntent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** New work from the system's quick settings. */
class WorkTile : TileService() {
    override fun onStartListening() {
        qsTile?.apply {
            state = Tile.STATE_INACTIVE
            label = getString(R.string.shortcut_new)
            updateTile()
        }
    }

    override fun onClick() {
        val opens = newWorkIntent()
        // Over a locked screen its own unlock comes first.
        val go = {
            if (Build.VERSION.SDK_INT >= 34) startActivityAndCollapse(PendingIntent.getActivity(this, 3, opens, PendingIntent.FLAG_IMMUTABLE))
            else @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated") startActivityAndCollapse(opens)
        }
        if (isLocked) unlockAndRun(go) else go()
    }
}
