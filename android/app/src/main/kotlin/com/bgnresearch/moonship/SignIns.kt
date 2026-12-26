package com.bgnresearch.moonship

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.SystemClock
import androidx.compose.runtime.snapshotFlow
import androidx.core.content.ContextCompat
import com.bgnresearch.moonship.bridge.FarPlace
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PageDoor
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** The sign-ins that a person goes through in this phone's own browser for an agent on a computer. The service sends that browser back to a port of "this computer": for as
 * long as the sign-in is open, the port of this phone leads to the one of the computer, where the agent waits. */
internal class SignInLeads(private val app: MoonshipApp, private val scope: CoroutineScope) {
    private class Lead(val host: Computer, val place: FarPlace, val door: PageDoor) {
        var over = until()
    }

    private val leads = mutableListOf<Lead>()
    /** How many are over, while the person is still in the browser. */
    private var staying = 0
    /** Whether there is one, or was until the person is back. */
    val open = MutableStateFlow(false)
    /** The person signs in to the network that the app joins itself ([PhoneTailnet]): it is the app that hears how that ends. */
    var joining = false
        set(value) {
            if (field == value) return
            field = value
            looks()
            if (value) serve()
        }

    private fun looks() { open.value = joining || staying > 0 || leads.isNotEmpty() }

    private fun serve() = try { ContextCompat.startForegroundService(app, Intent(app, SignInService::class.java)) } catch (_: IllegalStateException) {
        // Android lets the app go on for a moment without it too.
    }

    /** Leads [place] of this phone to that of [host]. False where another app has the port. */
    suspend fun lead(host: Computer, place: FarPlace): Boolean {
        val same = leads.firstOrNull { it.host === host && it.place == place }
        // The page of one sign-in may be opened twice.
        if (same != null) same.over = until() else {
            // Another computer's at the same port goes for the newest.
            leads.filter { it.place.port == place.port }.forEach(::end)
            val site = WebAddress.parse("localhost:${place.port}")
            val door = try {
                PageDoor.leadTo(place, { trouble -> site?.let { trouble.words(app, host, it) }.orEmpty() }) { withContext(Dispatchers.Main.immediate) { host.pages.now() } }
            } catch (_: LinkException) { return false }
            stands(Lead(host, place, door))
        }
        // Also where one stands: this one has the whole of its time.
        serve()
        return true
    }

    private fun stands(lead: Lead) {
        leads += lead
        lead.host.awaited = true
        open.value = true
        scope.launch {
            while (lead in leads && SystemClock.elapsedRealtime() < lead.over && !lead.door.rests(USED)) delay(1_000)
            end(lead)
        }
    }

    fun end(host: Computer, place: FarPlace) = leads.filter { it.host === host && it.place == place }.forEach(::end)

    /** No sign-in goes to a computer that a person disconnected. */
    fun end(host: Computer) = leads.filter { it.host === host }.forEach(::end)

    private fun end(lead: Lead) {
        if (!leads.remove(lead)) return
        lead.door.close()
        staying++
        scope.launch {
            // The browser has a last page to read. Where the computer has no Moonship the agent that waited ends with this connection, which Android takes from an app out of sight.
            withTimeoutOrNull(BACK) { snapshotFlow { lead.host.background }.first { !it } }
            staying--
            if (leads.none { it.host === lead.host }) lead.host.awaited = false
            looks()
        }
    }

    private companion object {
        /** How long nothing moves once the browser has come back before the port is let go: its last page may ask for a picture still. */
        const val USED = 10_000L
        /** As long as Android lets [SignInService] go on. */
        const val BACK = 180_000L
        fun until() = SystemClock.elapsedRealtime() + 600_000
    }
}

/** Holds the connection to a computer up while a person signs in in their browser: from an app that is out of sight Android takes the network, and then stops it. It is given
 * three minutes for that. The port stands for longer: where the app was stopped, the answer waits there until the person is back in it. */
class SignInService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val note = note()
        if (Build.VERSION.SDK_INT >= 34) startForeground(NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE) else startForeground(NOTE, note)
        // It ends itself, and is never ended from outside: Android takes it amiss where that comes before the line above.
        scope.launch {
            (application as MoonshipApp).signIns.open.first { !it }
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun note(): Notification {
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(CHANNEL, getString(R.string.sign_in_channel), NotificationManager.IMPORTANCE_LOW))
        val app = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.moonship_mono).setContentTitle(getString(R.string.sign_in_waits)).setContentText(getString(R.string.sign_in_waits_about))
            .setContentIntent(app).build()
    }

    override fun onTimeout(startId: Int) = stopSelf()

    override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private companion object {
        const val CHANNEL = "sign-ins"
        const val NOTE = 1
    }
}
