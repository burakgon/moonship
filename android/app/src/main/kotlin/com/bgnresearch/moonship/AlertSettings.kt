package com.bgnresearch.moonship

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.bgnresearch.moonship.kit.Type

/** Settings › Alerts: whether agents are told of, also with the app closed, and what that costs. How each kind is told is the system's own to say. */
@Composable
internal fun AlertSettings(fleet: Fleet) {
    val p = prefs
    val app = fleet.app
    val context = LocalContext.current
    var looks by remember { mutableIntStateOf(0) }
    // The person may have been in the system's settings.
    LifecycleResumeEffect(Unit) { looks++; onPauseOrDispose { } }
    val allowed = remember(looks) { app.alerts.allowed }
    var turns by remember { mutableStateOf<(() -> Unit)?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { looks++; turns?.invoke(); turns = null }
    LaunchedEffect(Unit) { app.alerts.channels() }
    /** The system asks once whether the app may show anything; what was switched on is on whatever the answer is, and the page says what is missing. */
    fun turn(name: String, on: Boolean) {
        val does = {
            p.toggle(name, on)
            if (on && name == "alertsClosed" && !p.alerts) p.toggle("alerts", true)
            app.lookouts.settled()
        }
        if (on && Build.VERSION.SDK_INT >= 33 && !app.alerts.allowed) {
            turns = does
            ask.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else does()
    }
    Page(t(R.string.alerts), fleet::back) {
        Group {
            Toggle(t(R.string.alerts), p.alerts, Modifier.testTag("settings-alerts"), subtitle = t(R.string.alerts_hint), icon = G.Bell) { turn("alerts", it) }
        }
        if (!allowed && (p.alerts || p.agentsAtWork)) Group {
            Detail(t(R.string.alerts_blocked), Modifier.testTag("alerts-blocked"), subtitle = t(R.string.alerts_blocked_about), icon = G.BellOff) { context.notificationsPage() }
        }
        Section(t(R.string.alerts_away))
        Group {
            Toggle(t(R.string.alerts_closed), p.alerts && p.alertsClosed, Modifier.testTag("alerts-closed"), subtitle = t(R.string.alerts_closed_about), icon = G.Moon) { turn("alertsClosed", it) }
            if (p.alerts && p.alertsClosed && remember(looks) { context.sparing() }) {
                Rule()
                Detail(t(R.string.alerts_battery), Modifier.testTag("alerts-battery"), subtitle = t(R.string.alerts_battery_about), icon = G.Activity) { context.batteryPage() }
            }
            Rule()
            Toggle(t(R.string.alerts_work), p.agentsAtWork, Modifier.testTag("alerts-work"), subtitle = t(R.string.alerts_work_about), icon = G.Clock3) { turn("agentsAtWork", it) }
        }
        PushedAlerts(fleet)
        Section(t(R.string.alerts_kinds))
        Group {
            AgentAlerts.NAMES.forEachIndexed { at, (kind, name) ->
                if (at > 0) Rule()
                Detail(t(name), Modifier.testTag("alerts-${kind.word}"), subtitle = if (remember(looks) { app.alerts.off(kind) }) t(R.string.alerts_kind_off) else null) { context.channelPage(app.alerts.channel(kind)) }
            }
        }
        Text(t(R.string.alerts_kinds_about), color = ink.muted, style = Type.second, modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp))
    }
}

/** Android may take the connection from the app after a while, as it does from any that is not let run unrestricted. */
private fun Context.sparing() = getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(packageName) == false

private fun Context.opens(vararg pages: Intent) {
    for (page in pages) try { return startActivity(page) } catch (_: ActivityNotFoundException) { } catch (_: SecurityException) { }
    permissionsPage()
}

/** The system's page of the app, where a person can let it run unrestricted: that is theirs to do, and is not asked for. */
private fun Context.batteryPage() = opens(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
private fun Context.notificationsPage() = opens(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
private fun Context.channelPage(channel: String) = opens(Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName).putExtra(Settings.EXTRA_CHANNEL_ID, channel))
