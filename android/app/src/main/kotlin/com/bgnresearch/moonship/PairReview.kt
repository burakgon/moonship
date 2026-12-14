package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ConnectionCard
import com.bgnresearch.moonship.bridge.Endpoint
import java.net.InetAddress

/** A QR review contains public host identity only. No credential, proxy
 * secret or active transport is copied into the form. */
internal data class SavedIdentity(
    val id: String,
    val name: String,
    val endpoint: Endpoint,
    val alternate: String,
    val installation: String?,
    val keeper: String?,
    val route: Route,
) {
    override fun toString() = "SavedIdentity"
}

internal data class SshReview(
    val saved: SavedIdentity? = null,
    val conflict: Boolean = false,
    val candidate: String? = null,
    private val matches: List<SavedIdentity> = emptyList(),
) {
    override fun toString() = "SshReview(conflict=$conflict)"
}

// The parser has already checked IPv6 syntax. Never resolve a scanned DNS
// address during review, even when trying to match an alternate route.
internal fun String.addressKey(): String {
    val value = removeSurrounding("[", "]").lowercase().removeSuffix(".")
    return if (':' in value && value.all { it in "0123456789abcdef:." }) {
        runCatching { InetAddress.getByName(value).hostAddress }.getOrNull() ?: value
    } else value
}

internal fun ConnectionCard.SSH.review(profiles: List<Profile>): SshReview {
    val offered = listOf(endpoint.host, alternate).filter(String::isNotEmpty).distinctBy { it.addressKey() }
    val keys = offered.map { it.addressKey() }
    val matches = mutableListOf<SavedIdentity>()
    var selected: SavedIdentity? = null
    var primary = false
    for (profile in profiles) {
        val known = profile.endpoint
        if (!profile.simpleRoute || !profile.isBridge || known.user != endpoint.user || known.port != endpoint.port) continue
        val addresses = profile.addresses.map { it.addressKey() }
        if (addresses.none(keys::contains)) continue
        val identity = SavedIdentity(profile.id, profile.name, known, profile.alternate,
            profile.installation, profile.keeper, profile.route)
        // Conflicts at either address override a successful match elsewhere.
        if (known.fingerprints.none(endpoint.fingerprints::contains)) return SshReview(identity, conflict = true)
        matches += identity
        val isPrimary = keys.first() in addresses
        if (selected == null || isPrimary && !primary) {
            selected = identity
            primary = isPrimary
        }
    }
    val chosen = selected ?: return SshReview()
    val extra = if (matches.size == 1 && chosen.alternate.isEmpty() && offered.size == 2)
        offered.firstOrNull { it.addressKey() != chosen.endpoint.host.addressKey() } else null
    return SshReview(chosen, candidate = extra, matches = matches)
}
