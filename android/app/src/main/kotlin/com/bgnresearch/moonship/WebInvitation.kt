package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Capability
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.readExactly
import com.bgnresearch.moonship.bridge.writeMessage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONObject

/** One reviewed tap, bound to the computer and authenticated transport which
 * produced it. Opening a URL can change state. A missing acknowledgement never
 * triggers a resend, alternate address, new login or fallback transport. */
internal class WebInvitation(
    val host: Computer,
    val text: String,
    private val target: Target? = null,
) {
    enum class Result { Ready, Opening, Opened, Denied, Changed, Unconfirmed }

    val site = WebAddress.parse(text, typed = false)
    val name = host.profile.name
    private val token = host.connectionId
    private val transport = host.link
    private val account = host.accountKey
    var result by mutableStateOf(Result.Ready)
        private set

    val valid get() = host.interactive && host.connectionId == token && host.accountKey == account &&
        host.link === transport && (target == null || target.host === host && target.valid)

    val available get(): Boolean {
        val link = transport ?: return false
        if (site == null || !valid) return false
        val ticket = link.direct?.ticket ?: return link.login?.ssh?.active == true
        return ticket.valid && ticket.fingerprint == host.profile.access?.ticket?.fingerprint
    }

    suspend fun open() {
        if (result != Result.Ready) return
        val address = site?.url
        if (!available || address == null || transport == null) {
            result = Result.Changed
            return
        }
        result = Result.Opening
        try {
            currentCoroutineContext().ensureActive()
            val direct = transport.direct
            val channel = if (direct != null) direct.open(Capability.OpenLink, timeoutMillis = 6_000)
                else checkNotNull(transport.login).ssh.exec(LAUNCH, 6_000)
            host.bind(token, channel).use {
                currentCoroutineContext().ensureActive()
                if (!available) {
                    result = Result.Changed
                    return
                }
                val opened = channel.exchange(6_000) {
                    if (direct != null) {
                        writeMessage(JSONObject.quote(address).encodeToByteArray())
                        readExactly(1)[0].toInt() == 1
                    } else {
                        // Only stdin carries user data. The command and its arguments are fixed.
                        write((address + "\n").encodeToByteArray())
                        finishWriting()
                        val buffer = ByteArray(512)
                        var count = 0
                        while (true) {
                            val n = read(buffer)
                            if (n == 0) break
                            count += n
                            if (count > 2048) throw LinkException(Failure.Overflow)
                        }
                        exitCode() == 0
                    }
                }
                result = if (opened) Result.Opened else Result.Unconfirmed
            }
        } catch (cancelled: CancellationException) {
            result = Result.Unconfirmed
            throw cancelled
        } catch (error: Exception) {
            result = if (error is LinkException && error.failure == Failure.Denied && transport.direct != null)
                Result.Denied else Result.Unconfirmed
        }
    }

    private companion object {
        const val LAUNCH = """exec /bin/sh -c '
IFS= read -r address || exit 1
case "${'$'}address" in http://*|https://*) ;; *) exit 2 ;; esac
case "${'$'}(/usr/bin/uname -s)" in
  Darwin) exec /usr/bin/open "${'$'}address" ;;
  Linux) exec xdg-open "${'$'}address" ;;
  *) exit 3 ;;
esac'"""
    }
}
