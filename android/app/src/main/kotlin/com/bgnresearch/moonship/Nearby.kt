package com.bgnresearch.moonship

import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ext.SdkExtensions
import androidx.annotation.RequiresExtension
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.validAddress
import java.io.Closeable
import java.net.Inet4Address
import java.net.InetAddress
import java.util.concurrent.Executor

internal enum class BroadcastService(val type: String) {
    Moonship("_moonship._udp"), SSH("_ssh._tcp"), VNC("_rfb._tcp")
}

internal class AddressHint(val name: String, val address: String, val port: Int, val kind: BroadcastService?) {
    val shell get() = kind == BroadcastService.SSH
}

internal class LocalOffer(
    val name: String,
    val kind: BroadcastService,
    internal val service: NsdServiceInfo,
)

internal fun visibleServiceName(value: String?) = value != null && value.isNotBlank() &&
    value.toByteArray().size <= 128 && value.none { c ->
        c.isISOControl() || c.code in 0x200b..0x200f || c.code == 0x061c || c.code in 0x2028..0x202e ||
            c.code in 0x2060..0x2069 || c.code == 0xfeff || c == '\ufffd'
    }

internal fun localAddress(addresses: List<InetAddress>, hostname: String?): String? {
    val accepted = addresses.filter { address ->
        !address.isAnyLocalAddress && !address.isLoopbackAddress && !address.isMulticastAddress &&
            if (address is Inet4Address) address.isSiteLocalAddress || address.isLinkLocalAddress
            else !address.isLinkLocalAddress && (address.address[0].toInt() and 0xfe) == 0xfc
    }
    val address = accepted.firstOrNull { it is Inet4Address } ?: accepted.firstOrNull()
    if (address != null) return address.hostAddress?.substringBefore('%')?.takeIf(::validAddress)
    // NsdServiceInfo omits the .local. suffix. Accept one DNS label, never
    // a hostname supplied via an advertisement's untrusted TXT attributes.
    if (hostname == null || hostname.length !in 1..63 || hostname.startsWith('-') || hostname.endsWith('-') ||
        !hostname.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' }) return null
    return "$hostname.local"
}

/** Explicit DNS-SD discovery. No subnet or port probes, credentials, TXT
 * records or automatic resolutions. The selected row alone can fill a form. */
internal class Nearby(
    private val nsd: NsdManager,
    private val selected: (AddressHint) -> Unit,
) : Closeable {
    private val main = Handler(Looper.getMainLooper())
    private val executor = Executor { task -> main.post(task) }
    private val listeners = mutableSetOf<NsdManager.DiscoveryListener>()
    val services = mutableStateMapOf<String, LocalOffer>()
    var resolving by mutableStateOf<LocalOffer?>(null)
        private set
    var problem by mutableStateOf<Int?>(null)
        private set
    var running by mutableStateOf(false)
        private set
    private var closed = false
    private var cancelResolver: (() -> Unit)? = null
    private var attempt = 0L
    private val timeout = Runnable { resolving?.let { complete(it, null) } }

    fun start(forScreen: Boolean = false) {
        check(!closed && listeners.isEmpty())
        val kinds = if (forScreen) listOf(BroadcastService.VNC)
            else listOf(BroadcastService.Moonship, BroadcastService.SSH)
        for (kind in kinds) {
            val observer = object : NsdManager.DiscoveryListener {
                override fun onDiscoveryStarted(type: String) = Unit
                override fun onStartDiscoveryFailed(type: String, error: Int) = done(this, failed = true)
                override fun onStopDiscoveryFailed(type: String, error: Int) = done(this, failed = true)
                override fun onDiscoveryStopped(type: String) = done(this, failed = false)
                override fun onServiceFound(info: NsdServiceInfo) = update(this, kind, info, true)
                override fun onServiceLost(info: NsdServiceInfo) = update(this, kind, info, false)
            }
            listeners.add(observer)
            try {
                nsd.discoverServices(kind.type, NsdManager.PROTOCOL_DNS_SD, observer)
            } catch (_: RuntimeException) {
                listeners.remove(observer)
                problem = R.string.discover_local_failed
            }
        }
        running = listeners.isNotEmpty()
    }

    private fun done(listener: NsdManager.DiscoveryListener, failed: Boolean) {
        main.post {
            if (!listeners.remove(listener)) return@post
            running = listeners.isNotEmpty()
            if (failed) problem = R.string.discover_local_failed
        }
    }

    private fun update(
        listener: NsdManager.DiscoveryListener, kind: BroadcastService, info: NsdServiceInfo, added: Boolean,
    ) {
        main.post {
            if (closed || listener !in listeners) return@post
            val name = info.serviceName ?: return@post
            if (!visibleServiceName(name)) return@post
            val network = if (Build.VERSION.SDK_INT >= 33 && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.TIRAMISU) >= 3)
                info.network?.networkHandle else null
            val key = "${kind.name}/$network/$name"
            if (added) {
                if (key !in services && services.size < 256) services[key] = LocalOffer(name, kind, info)
            } else {
                val old = services.remove(key)
                if (old != null && resolving === old) complete(old, null)
            }
        }
    }

    fun resolve(offer: LocalOffer) {
        if (closed || resolving != null || offer !in services.values) return
        problem = null
        val token = ++attempt
        resolving = offer
        main.postDelayed(timeout, 5_000)
        try {
            if (Build.VERSION.SDK_INT >= 33 && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.TIRAMISU) >= 7) watch(offer, token)
            else legacy(offer, token)
        } catch (_: RuntimeException) {
            complete(offer, null)
        }
    }

    private fun resolvedName(serviceInfo: NsdServiceInfo): String? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            SdkExtensions.getExtensionVersion(Build.VERSION_CODES.TIRAMISU) >= 17
        ) serviceInfo.hostname else null

    @RequiresExtension(extension = Build.VERSION_CODES.TIRAMISU, version = 7)
    private fun watch(offer: LocalOffer, token: Long) {
        val observer = object : NsdManager.ServiceInfoCallback {
            private fun failed() { if (attempt == token) complete(offer, null) }
            override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) = failed()
            override fun onServiceInfoCallbackUnregistered() = Unit
            override fun onServiceLost() = failed()
            override fun onServiceLost(serviceInfo: NsdServiceInfo) = failed()
            override fun onServiceUpdated(serviceInfo: NsdServiceInfo) {
                if (attempt != token) return
                val address = localAddress(serviceInfo.hostAddresses, resolvedName(serviceInfo)) ?: return
                finish(offer, serviceInfo, address)
            }
        }
        nsd.registerServiceInfoCallback(offer.service, executor, observer)
        cancelResolver = { nsd.unregisterServiceInfoCallback(observer) }
    }

    @Suppress("DEPRECATION") // The only single-service API before T extension 7.
    private fun legacy(offer: LocalOffer, token: Long) {
        nsd.resolveService(offer.service, object : NsdManager.ResolveListener {
            override fun onResolveFailed(info: NsdServiceInfo, error: Int) {
                main.post { if (attempt == token) complete(offer, null) }
            }
            override fun onServiceResolved(info: NsdServiceInfo) {
                main.post { if (attempt == token) finish(offer, info, localAddress(listOfNotNull(info.host), null)) }
            }
        })
    }

    private fun finish(offer: LocalOffer, info: NsdServiceInfo, address: String?) {
        if (closed || offer !== resolving) return
        val port = if (offer.kind == BroadcastService.Moonship) 22 else info.port
        val hint = if (address == null || port !in 1..65535 || info.serviceName != offer.name) null
            else AddressHint(offer.name, address, port, offer.kind)
        complete(offer, hint)
    }

    private fun complete(offer: LocalOffer, hint: AddressHint?) {
        if (closed || resolving !== offer) return
        clearResolver()
        if (hint == null || offer !in services.values) problem = R.string.discover_resolve_failed
        else selected(hint)
    }

    private fun clearResolver() {
        attempt++
        resolving = null
        main.removeCallbacks(timeout)
        try { cancelResolver?.invoke() } catch (_: RuntimeException) {}
        cancelResolver = null
    }

    override fun close() {
        if (closed) return
        closed = true
        clearResolver()
        val copy = listeners.toList()
        listeners.clear()
        for (listener in copy) {
            try { nsd.stopServiceDiscovery(listener) } catch (_: RuntimeException) {}
        }
        services.clear()
        running = false
    }
}
