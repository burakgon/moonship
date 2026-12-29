package com.bgnresearch.moonship

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.Build
import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Holds the app awake while agents are heard with it closed, with a line of its own among the notifications that says who is heard and who is not. */
class AwayService : Service() {
    private val app get() = application as MoonshipApp

    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val lookouts = app.lookouts
        try {
            if (Build.VERSION.SDK_INT >= 34) startForeground(NOTE, note(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE) else startForeground(NOTE, note())
        } catch (_: RuntimeException) {
            // Android does not let it begin now.
            stopSelf()
            return START_NOT_STICKY
        }
        if (intent?.action == OFF) {
            app.settings.toggle("alertsClosed", false)
            stopSelf()
            return START_NOT_STICKY
        }
        if (!lookouts.always && !lookouts.work) {
            stopSelf()
            return START_NOT_STICKY
        }
        lookouts.onChange = {
            app.getSystemService(NotificationManager::class.java).notify(NOTE, note())
            if (!lookouts.front) lookouts.begin()
        }
        lookouts.begin()
        AwayReceiver.next(this)
        return if (lookouts.always) START_STICKY else START_NOT_STICKY
    }

    private fun note(): Notification {
        app.alerts.channels()
        val opens = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stand = app.lookouts.stand()
        val built = Notification.Builder(this, AgentAlerts.STANDING).setSmallIcon(R.drawable.moonship_mono).setContentTitle(getString(if (app.lookouts.always) R.string.away_title else R.string.alerts_work))
            .setContentText(stand.substringBefore('\n')).setStyle(Notification.BigTextStyle().bigText(stand)).setContentIntent(opens).setOngoing(true).setShowWhen(false).setLocalOnly(true)
        if (app.lookouts.always) built.addAction(Notification.Action.Builder(null as Icon?, getString(R.string.away_off),
            PendingIntent.getService(this, 0, Intent(this, AwayService::class.java).setAction(OFF), PendingIntent.FLAG_IMMUTABLE)).build())
        return built.build()
    }

    override fun onDestroy() {
        app.lookouts.onChange = {}
        app.lookouts.rest()
        app.workNotes.clear()
        AwayReceiver.stop(this)
        super.onDestroy()
    }

    companion object {
        private const val OFF = "off"
        const val NOTE = 2
    }
}

/** The phone was started, the app brought up to date, or it is time to look whether the computers still answer. */
class AwayReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as MoonshipApp
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> app.lookouts.settled()
            LOOK -> {
                if (!app.lookouts.listening && !app.lookouts.front) return app.lookouts.settled()
                next(context)
                val ends = goAsync()
                CoroutineScope(Dispatchers.Main.immediate).launch { try { withTimeoutOrNull(9_000) { app.lookouts.looks() } } finally { ends.finish() } }
            }
        }
    }

    companion object {
        private const val LOOK = "com.bgnresearch.moonship.LOOK"
        /** While the phone sleeps Android wakes an app no more often than this. */
        const val EVERY = 9 * 60_000L

        private fun wakes(context: Context) = PendingIntent.getBroadcast(context, 0, Intent(context, AwayReceiver::class.java).setAction(LOOK), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        fun next(context: Context) { context.getSystemService(AlarmManager::class.java)?.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + EVERY, wakes(context)) }
        fun stop(context: Context) { context.getSystemService(AlarmManager::class.java)?.cancel(wakes(context)) }
    }
}
