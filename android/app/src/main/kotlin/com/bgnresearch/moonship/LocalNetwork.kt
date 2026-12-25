package com.bgnresearch.moonship

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

/** How the way to a computer stands to the local network, which Android 17 lets an app into only once the person said yes. */
internal enum class LocalWay { No, One, Only }

/** The way to this computer, or to the one it is reached over, which [over] finds by its id. */
internal fun Profile.localWay(over: (String) -> Profile?): LocalWay {
    val first = jump?.let(over) ?: this
    if (!first.needsLan()) return LocalWay.No
    return if (first.proxy == null && (first.addresses + first.directAddresses).any { !likelyLocal(it) }) LocalWay.One else LocalWay.Only
}

/** What a press on a computer that is away does, wherever it is seen: the person signs in where that is needed, and is asked for the
 * local network only where the way there goes through it. A computer that has another way is reached whatever they answered. */
@Composable
internal fun connecting(fleet: Fleet, start: (Computer) -> Unit = { it.start() }): (Computer) -> Unit {
    val local = askingLocal()
    return { host ->
        // Where nothing leads there now but another computer, that one is reached first: what it needs is asked for.
        val first = host.takeUnless { it.online }?.gate ?: host
        val way = first.profile.localWay { fleet.lookup(it)?.profile }
        when {
            first.needsLogin && !first.online -> fleet.signIn(first)
            way == LocalWay.No || first.online || first.connecting -> start(host)
            else -> local(if (way == LocalWay.One) ({ start(host) }) else null) { start(host) }
        }
    }
}

/** Runs what needs the local network once Android lets the app into it, and says what to do where the person keeps it out. */
@Composable
internal fun localNetwork(): ((() -> Unit) -> Unit) {
    val local = askingLocal()
    return { act -> local(null, act) }
}

/** The first act is what to do instead where the person says no; without one they are told where to allow it. */
@Composable
private fun askingLocal(): ((() -> Unit)?, () -> Unit) -> Unit {
    val context = LocalContext.current
    var pending by remember { mutableStateOf<Pair<(() -> Unit)?, () -> Unit>?>(null) }
    var denied by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        val (instead, act) = pending ?: return@rememberLauncherForActivityResult
        pending = null
        if (allowed) act() else if (instead != null) instead() else denied = true
    }
    if (denied) Confirm(
        t(R.string.local_permission_title), t(R.string.local_permission_text) + " " + t(R.string.use_settings),
        t(R.string.open_settings), { denied = false },
    ) { denied = false; context.permissionsPage() }
    return { instead, act ->
        if (Build.VERSION.SDK_INT < 37 ||
            context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED
        ) act()
        else if (pending == null) {
            pending = instead to act
            launcher.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
        }
    }
}
