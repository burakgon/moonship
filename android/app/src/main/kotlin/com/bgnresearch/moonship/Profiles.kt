package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Greeting
import com.bgnresearch.moonship.bridge.NetworkProxy
import com.bgnresearch.moonship.bridge.ProxyKind
import com.bgnresearch.moonship.bridge.Ticket
import com.bgnresearch.moonship.bridge.fromBase64
import com.bgnresearch.moonship.bridge.validAddress
import org.json.JSONObject
import org.json.JSONArray
import java.util.UUID

enum class Mode(val label: String) {
    Moonship("Moonship"), Shell("SSH"), Tmux("tmux"), Zellij("Zellij"), Herdr("Herdr");
    val multiplexer get() = this == Tmux || this == Zellij || this == Herdr
}

enum class Route { Automatic, Direct, SSH }

/** A grant belongs to exactly one account and installation. SSH fingerprints
 * and Direct certificate pins cannot substitute for one another. */
data class DirectAccess(
    val ticket: Ticket,
    val user: String,
    val installation: String,
    val address: String = "",
) {
    fun storage() = JSONObject().put("ticket", ticket.storage()).put("user", user)
        .put("device", installation).put("address", address)
}

data class Profile(
    val name: String,
    val endpoint: Endpoint,
    val id: String = UUID.randomUUID().toString(),
    val mode: Mode = Mode.Moonship,
    val alternate: String = "",
    val automatic: Boolean = true,
    val proxy: NetworkProxy? = null,
    val jump: String? = null,
    val session: String = "moonship",
    val standby: Boolean = false,
    val mosh: Boolean = false,
    val installation: String? = null,
    val keeper: String? = null,
    val selected: Int? = null,
    val direct: DirectAccess? = null,
    val route: Route = Route.Automatic,
    val preferDirect: Boolean = true,
    val login: Credential? = null,
    val receipts: Map<Int, String> = emptyMap(),
    val web: List<SavedTabs> = emptyList(),
) {
    val isBridge get() = mode == Mode.Moonship
    val simpleRoute get() = proxy == null && jump == null
    val canEnroll get() = isBridge && simpleRoute && endpoint.fingerprints.isNotEmpty()
    val supportsStandby get() = canEnroll && route != Route.Direct && (route == Route.SSH || access == null)
    val usesStandby get() = standby && supportsStandby
    val access: DirectAccess?
        get() = direct?.takeIf {
            simpleRoute && isBridge && endpoint.user == it.user &&
                installation == it.installation && it.installation.fromBase64().size == 16
        }
    val greeting get() = if (installation != null && keeper != null) Greeting(installation, keeper) else null
    val directOnly get() = route == Route.Direct || (access != null && endpoint.fingerprints.isEmpty())
    val addresses get() = listOf(endpoint.networkHost, alternate.removeSurrounding("[", "]"))
        .filter(::validAddress).distinct()
    val directAddresses get() = access?.address?.takeIf(::validAddress)?.let { listOf(it) } ?: addresses
    val valid get() = name.isNotBlank() && name.toByteArray().size <= 128 && name.none(Char::isISOControl) &&
        (endpoint.valid || (access != null && endpoint.directLabelValid && login == null)) &&
        (alternate.isBlank() || validAddress(alternate)) && proxy?.valid != false &&
        (proxy == null || jump == null) && jump != id && (!mode.multiplexer || validSession(session))

    fun resetKeeper() = copy(keeper = null, selected = null, receipts = emptyMap())
    fun sameTarget(other: Profile) = id == other.id && endpoint == other.endpoint &&
        mode == other.mode && installation == other.installation && keeper == other.keeper

    fun storage(): JSONObject {
        val saved = JSONObject().put("id", id).put("name", name).put("endpoint", endpoint.toJson())
            .put("mode", mode.name).put("alternate", alternate).put("automatic", automatic)
            .put("jump", jump).put("session", session).put("standby", standby).put("mosh", mosh)
            .put("installation", installation).put("keeper", keeper).put("selected", selected)
            .put("direct", direct?.storage()).put("route", route.name).put("preferDirect", preferDirect)
            .put("login", login?.storage()).put("receipts", JSONObject(receipts.mapKeys { it.key.toString() }))
            .put("web", JSONArray(web.map { it.storage() }))
        proxy?.let {
            saved.put(
                "proxy",
                JSONObject().put("kind", it.kind.name).put("host", it.host).put("port", it.port)
                    .put("user", it.username).put("password", it.password),
            )
        }
        return saved
    }

    override fun toString() = "Profile($id)"

    companion object {
        fun restored(item: JSONObject): Profile {
            fun field(name: String): String? = if (item.isNull(name)) null else item.getString(name)
            val pending = item.optJSONObject("receipts") ?: JSONObject()
            return Profile(
                name = item.getString("name"),
                endpoint = Endpoint.parse(item.getJSONObject("endpoint"), directLabel = !item.isNull("direct")),
                id = UUID.fromString(item.getString("id")).toString(),
                mode = Mode.valueOf(item.getString("mode")),
                alternate = item.optString("alternate"),
                automatic = item.optBoolean("automatic", true),
                proxy = item.optJSONObject("proxy")?.let {
                    NetworkProxy(
                        ProxyKind.valueOf(it.getString("kind")), it.getString("host"), it.getInt("port"),
                        it.optString("user"), it.optString("password"),
                    )
                },
                jump = field("jump"), session = item.optString("session", "moonship"),
                standby = item.optBoolean("standby"), mosh = item.optBoolean("mosh"),
                installation = field("installation"), keeper = field("keeper"),
                selected = item.optInt("selected").takeIf { it > 0 },
                direct = item.optJSONObject("direct")?.let {
                    DirectAccess(
                        Ticket.restored(it.getString("ticket")), it.getString("user"),
                        it.getString("device"), it.optString("address"),
                    )
                },
                route = Route.valueOf(item.optString("route", Route.Automatic.name)),
                preferDirect = item.optBoolean("preferDirect", true),
                login = field("login")?.let(Credential::restored),
                receipts = pending.keys().asSequence().associate { it.toInt() to pending.getString(it) },
                web = SavedTabs.restored(item.optJSONArray("web")),
            ).also {
                require(it.valid && (it.keeper == null || it.keeper.fromBase64().size == 12))
                require(it.installation == null || it.installation.fromBase64().size == 16)
            }
        }
    }
}

fun validSession(name: String): Boolean = name.isNotBlank() && name.toByteArray().size <= 128 &&
    name.first() !in "-=" && name.none { it in "/:\\." || it.isISOControl() }

fun quote(value: String): String {
    require('\u0000' !in value)
    return "'" + value.replace("'", "'\\''") + "'"
}

fun Mode.attach(name: String, create: Boolean): String {
    require(validSession(name))
    val target = quote(name)
    val action = when (this) {
        Mode.Tmux -> if (create) "tmux -u new-session -A -s $target" else "tmux -u attach-session -t ${quote("=$name")}"
        Mode.Zellij -> "zellij attach " + (if (create) "--create " else "") + target
        Mode.Herdr -> "herdr " + (if (create) "--session " else "session attach ") + target
        else -> error("Not a multiplexer")
    }
    return shellTool("exec $action")
}

fun shellTool(script: String) =
    "exec /bin/sh -c " + quote("export PATH=\"\$PATH:/opt/homebrew/bin:/usr/local/bin:\$HOME/.local/bin\"\n$script")
