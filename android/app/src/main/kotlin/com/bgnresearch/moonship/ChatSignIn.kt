package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The sign-in to a server that a chat's agent began, for a browser on this phone (0.54). The service comes back to a port of the agent's computer: this phone's own leads there for as long as
 * that is open ([SignInLeads]). Where it did not, the address that the browser ended on is given to the agent, whole. */
internal class ChatSignIn(val server: String, val url: String, /** The agent takes that address. */ val finishes: Boolean) {
    companion object {
        /** None where the [answer] names no page of the web. */
        fun of(answer: JSONObject, server: String): ChatSignIn? {
            val url = answer.text("url", 8_000).trim()
            if (!webLink(url)) return null
            return ChatSignIn(server, url, answer.optBoolean("finish") || answer.text("returns", 2_000).isNotEmpty())
        }
    }
}

/** Where it is gone through, and what helps where the browser did not find back. It goes as the server is connected. */
@Composable
internal fun SignInSheet(room: ChatRoom, sign: ChatSignIn) {
    val fleet = LocalFleet.current
    val context = LocalContext.current
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val tells = room.tells
    val host = room.host
    val link = remember(sign) { PressedLink(host, sign.url) }
    val taken = link.taken()
    val name = visibleText(sign.server)
    var went by remember(sign) { mutableStateOf(false) }
    val close = { tells.signing = null }
    // Looked at while somebody is here again: the browser is another app.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(sign, went, lifecycle) {
        if (went) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                if (sign.server !in tells.asked) tells.servers.read()
                delay(LOOKS)
            }
        }
    }
    val last = tells.servers.last
    LaunchedEffect(last) {
        if (went && last != null && McpServer.all(last).firstOrNull { it.name == sign.server }?.state.let { it == McpServer.State.On || it == McpServer.State.Starting }) close()
    }
    Sheet(t(R.string.sign_in_to, name), close) {
        Column(Modifier.testTag("mcp-sign-in"), Arrangement.spacedBy(Measure.gap)) {
            NameText(t(R.string.sign_in_comes_back), color = ink.muted, style = Type.body)
            if (went && sign.finishes) NameText(t(R.string.sign_in_paste_about), color = ink.muted, style = Type.body)
            tells.refused[sign.server]?.let { NameText(said(it), Modifier.testTag("sign-in-problem"), color = ink.danger, style = Type.body) }
        }
        Column(verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            val opens = t(R.string.sign_in_browser)
            if (!went) MainAnswer(opens, tag = "sign-in-browser") { link.openHere(fleet, context, taken) { went = true } }
            else {
                if (sign.finishes) MainAnswer(t(R.string.sign_in_paste), tag = "sign-in-paste", enabled = room.there && sign.server !in tells.asked) {
                    scope.launch {
                        val address = clipboard.getClipEntry()?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()?.trim().orEmpty()
                        if (address.isNotEmpty()) tells.finishes(sign, address)
                    }
                }
                PlainAnswer(opens, tag = "sign-in-browser") { link.openHere(fleet, context, taken) }
            }
            PlainAnswer(t(R.string.link_via, visibleText(host.profile.name)), tag = "sign-in-via") {
                close()
                fleet.browse(host, sign.url)
            }
        }
    }
}

/** So often it is asked meanwhile how the server stands, in milliseconds. */
private const val LOOKS = 4_000L
