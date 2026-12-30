package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Greeting
import com.bgnresearch.moonship.bridge.NetworkProxy
import com.bgnresearch.moonship.bridge.ProxyKind
import com.bgnresearch.moonship.bridge.RoadWay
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

/** A way to a computer through another one of this phone: [by] is that one's id here, [name] what it calls the computer there, and [title] what it shows it as. */
data class Via(val by: String, val name: String, val title: String = name) {
    fun leads(by: String, name: String) = this.by == by && this.name == name
}

/** What this phone and one of its computers have told each other about the phone, and what that computer has yet to hear. */
data class PhoneThere(
    /** The name of the phone that a person gave it in this app and that this computer was told, and the one the computer had for it last. */
    val name: String? = null,
    val known: String? = null,
    /** Computers behind it that were taken off this phone, by its own names for them, until it was told so. */
    val leaves: Set<String> = emptySet(),
    /** A person added it on this phone since they last spoke: it is to know the phone, also where that was removed there before. */
    val joins: Boolean = false,
)

data class Profile(
    val name: String,
    /** Its own address, or [NOWHERE] for one that this phone reaches only through others. */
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
    /** The [account] of one that was reached over another before it had an address here. */
    val kept: String? = null,
    val through: List<Via> = emptyList(),
    /** What it is drawn as, once a computer has said what it is. */
    val kind: DeviceKind? = null,
    val told: PhoneThere = PhoneThere(),
    /** Since when it is not on this phone any more, in milliseconds, as the one it was reached through says. It is in no list then; what was written for it waits
     * a while, should it come back. */
    val rested: Long? = null,
    /** Where the road finds it (ADR-0087), as it said itself. */
    val link: RoadWay? = null,
) {
    val isBridge get() = mode == Mode.Moonship
    /** This phone reaches it by itself. */
    val own get() = endpoint != NOWHERE
    /** Whose words and files are kept here for it: its user's, and for one that got its address later whose they were before. */
    val account get() = kept ?: endpoint.user
    val simpleRoute get() = proxy == null && jump == null
    val canEnroll get() = isBridge && simpleRoute && endpoint.fingerprints.isNotEmpty()
    val supportsStandby get() = canEnroll && route != Route.Direct && (route == Route.SSH || access == null)
    /** The standby connection left the computer's page in 0.17: a saved choice is ignored. */
    val usesStandby get() = false
    val access: DirectAccess?
        get() = direct?.takeIf {
            simpleRoute && isBridge && endpoint.user == it.user &&
                installation == it.installation && it.installation.fromBase64().size == 16
        }
    val greeting get() = if (installation != null && keeper != null) Greeting(installation, keeper) else null
    val directOnly get() = route == Route.Direct || (access != null || link != null) && endpoint.fingerprints.isEmpty()
    val addresses get() = listOf(endpoint.networkHost, alternate.removeSurrounding("[", "]"))
        .filter(::validAddress).distinct()
    val directAddresses get() = access?.address?.takeIf(::validAddress)?.let { listOf(it) } ?: addresses
    /** The road to it: what it said of itself, and the addresses that this phone knows it by. */
    val road: RoadWay?
        get() = link?.takeIf { route != Route.SSH && own && isBridge && simpleRoute && installation != null }
            ?.let { way -> (listOfNotNull(access?.address) + addresses).fold(way, RoadWay::known) }
    /** What lets this phone in without a sign-in, in the order in which it is asked: the road, on which the computer knows the phone's key, then Moonship Direct at each
     * address, for a computer whose Moonship is older than the road. */
    val entries: List<Direct>
        get() = listOfNotNull(road?.let(::Direct)) + access?.ticket?.takeIf { it.valid }?.let { ticket -> directAddresses.take(2).map { Direct(it, ticket) } }.orEmpty()
    /** A person let this phone connect to it without being asked again. */
    val comesBack get() = own && (link != null || direct != null || login != null)
    val valid get() = name.isNotBlank() && name.toByteArray().size <= 128 && name.none(Char::isISOControl) &&
        (if (own) endpoint.valid || (access != null && endpoint.directLabelValid && login == null)
        else isBridge && simpleRoute && login == null && direct == null && through.isNotEmpty()) &&
        (alternate.isBlank() || validAddress(alternate)) && proxy?.valid != false &&
        (proxy == null || jump == null) && jump != id && (!mode.multiplexer || validSession(session))

    fun resetKeeper() = copy(keeper = null, selected = null, receipts = emptyMap())
    fun sameTarget(other: Profile) = id == other.id && endpoint == other.endpoint &&
        mode == other.mode && installation == other.installation && keeper == other.keeper

    fun storage(): JSONObject {
        val saved = JSONObject().put("id", id).put("name", name).put("endpoint", if (own) endpoint.toJson() else null)
            .put("mode", mode.name).put("alternate", alternate).put("automatic", automatic)
            .put("jump", jump).put("session", session).put("standby", standby).put("mosh", mosh)
            .put("installation", installation).put("keeper", keeper).put("selected", selected)
            .put("direct", direct?.storage()).put("route", route.name).put("preferDirect", preferDirect)
            .put("login", login?.storage()).put("receipts", JSONObject(receipts.mapKeys { it.key.toString() }))
        proxy?.let {
            saved.put(
                "proxy",
                JSONObject().put("kind", it.kind.name).put("host", it.host).put("port", it.port)
                    .put("user", it.username).put("password", it.password),
            )
        }
        if (kept != null) saved.put("account", kept)
        if (through.isNotEmpty()) saved.put("through", JSONArray(through.map { JSONObject().put("by", it.by).put("name", it.name).put("title", it.title) }))
        if (told != PhoneThere()) saved.put("told", JSONObject().put("name", told.name).put("known", told.known)
            .put("leaves", JSONArray(told.leaves.toList())).put("joins", told.joins))
        return saved.put("kind", kind?.name).put("rested", rested).put("link", link?.json())
    }

    override fun toString() = "Profile($id)"

    companion object {
        /** The address of a computer that has none here. */
        val NOWHERE = Endpoint("", "")

        private fun JSONArray?.words() = this?.let { rows -> List(rows.length()) { rows.getString(it) } }.orEmpty()

        fun restored(item: JSONObject): Profile {
            fun JSONObject.field(name: String): String? = if (isNull(name)) null else getString(name)
            fun field(name: String) = item.field(name)
            val pending = item.optJSONObject("receipts") ?: JSONObject()
            val endpoint = item.optJSONObject("endpoint")?.let { Endpoint.parse(it, directLabel = !item.isNull("direct")) } ?: NOWHERE
            return Profile(
                name = item.getString("name"),
                endpoint = endpoint,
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
                kept = field("account"),
                through = item.optJSONArray("through")?.let { rows ->
                    List(rows.length()) { at -> rows.getJSONObject(at).let { Via(it.getString("by"), it.getString("name"), it.getString("title")) } }
                }.orEmpty(),
                kind = DeviceKind.entries.firstOrNull { it.name == field("kind") },
                told = item.optJSONObject("told")?.let {
                    PhoneThere(it.field("name"), it.field("known"), it.optJSONArray("leaves").words().toSet(), it.optBoolean("joins"))
                } ?: PhoneThere(),
                rested = item.optLong("rested").takeIf { it > 0 },
                link = RoadWay.of(item.optJSONObject("link")),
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
