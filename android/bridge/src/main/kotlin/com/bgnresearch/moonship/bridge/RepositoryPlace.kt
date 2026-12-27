package com.bgnresearch.moonship.bridge

import java.io.ByteArrayOutputStream
import java.util.Locale

/** A repository by the server that has it, whichever way its address is written, and what of it the address of one of its pages leads to.
 * `docs/cases/addresses.txt` has the rules, and the window and the iPhone read the same. */
data class RepositoryPlace(
    /** In small letters, without a login and without a port. */
    val server: String,
    /** With a slash in it where the server has groups in groups. */
    val owner: String,
    val name: String,
    /** All that stands behind `/tree/`: a branch, or one and a folder in it. */
    val branch: String? = null,
    /** The number of a pull request. */
    val pull: Int? = null,
) {
    /** `server/owner/name`, as a computer tells a project's. */
    val origin get() = "$server/$owner/$name"

    /** As it is read: the owner and the name, with the server before them where it is not GitHub. */
    val shown get() = if (server == GITHUB) "$owner/$name" else origin

    companion object {
        /** What `owner/name` alone stands for. */
        const val GITHUB = "github.com"

        /** Whether two of [origin] are one repository: capital and small letters are alike. */
        fun same(one: String, other: String) = one.isNotEmpty() && one.lowercase(Locale.ROOT) == other.lowercase(Locale.ROOT)

        /** The repository that a computer told as an [origin]. */
        fun of(origin: String): RepositoryPlace? {
            val parts = origin.split('/')
            return if (parts.size < 3 || parts.any { it.isBlank() }) null
                else RepositoryPlace(parts.first(), parts.subList(1, parts.size - 1).joinToString("/"), parts.last())
        }

        /** The repository that a pasted [text] names where it is an address, and no name: `://` or `git@` makes it one, and so does the name of a server with two
         * parts after it. */
        fun pasted(text: String): RepositoryPlace? {
            val words = text.trim()
            if ("://" in words || "git@" in words) return read(words)
            val server = words.substringBefore('/', "")
            val named = '.' in server && !server.startsWith('.') && server.all { it.isAscii() || it in ".-:" }
            return if (named && words.substringAfter('/').split('/').count { it.isNotEmpty() } > 1) read("https://$words") else null
        }

        /** The same where a repository is looked for: `owner/name` alone is GitHub's there. */
        fun sought(text: String): RepositoryPlace? = pasted(text) ?: short.matchEntire(text.trim())?.destructured?.let { (owner, name) ->
            if (name == "." || name == "..") null else RepositoryPlace(GITHUB, owner, name.removeSuffix(".git"))
        }

        private val short = Regex("([A-Za-z0-9][A-Za-z0-9-]{0,38})/([A-Za-z0-9._-]{1,100})")

        private fun Char.isAscii() = this in 'a'..'z' || this in 'A'..'Z' || this in '0'..'9'

        /** The server and the path of an address of Git's or of a page: none of a folder. */
        private fun parts(url: String): Pair<String, String>? {
            for (scheme in listOf("ssh://", "git+ssh://", "https://", "http://")) {
                if (!url.startsWith(scheme, ignoreCase = true)) continue
                val rest = url.substring(scheme.length)
                val path = rest.substringAfter('/', "")
                // A login may hold "@" itself: the last one before the first slash ends it.
                val host = rest.substringBefore('/').substringAfterLast('@').let { if (it.startsWith('[')) it.substringBefore(']') + "]" else it.substringBefore(':') }
                return if (host.isEmpty() || path.isEmpty() || host.any(Char::isWhitespace)) null else host to path
            }
            if ("://" in url || url.first() in "/.~") return null
            // `[user@]host:path`, as scp writes it.
            val before = url.substringBefore(':', "")
            val path = url.substringAfter(':', "")
            if (path.isEmpty() || path.startsWith("//") || '/' in before || before.any(Char::isWhitespace)) return null
            return before.substringAfterLast('@').takeIf { it.isNotEmpty() }?.let { it to path }
        }

        /** These have an owner and a name, and never a group in a group. */
        private val flat = setOf(GITHUB, "bitbucket.org", "codeberg.org")
        private val pulls = setOf("pull", "pull-requests", "merge_requests")
        private val pages = setOf("tree", "blob", "pull", "pull-requests")

        /** The repository that an address names: none where it has no owner or no name. */
        private fun read(address: String): RepositoryPlace? {
            if (address.isEmpty() || address.length > 2048 || address.any(Char::isISOControl)) return null
            val (host, whole) = parts(address) ?: return null
            // What a server is called where port 22 is closed, or for SSH alone.
            val server = when (val plain = host.lowercase(Locale.ROOT).removePrefix("www.")) {
                "ssh.github.com" -> GITHUB
                "altssh.gitlab.com" -> "gitlab.com"
                "ssh.bitbucket.org", "altssh.bitbucket.org" -> "bitbucket.org"
                else -> plain
            }
            val path = whole.substringBefore('?').substringBefore('#')
            fun parts(path: String) = path.split('/').filter { it.isNotEmpty() }.map { decoded(it) ?: it }
            // GitLab puts the page's own words after `/-/`.
            var names = parts(path.substringBefore("/-/"))
            var page = if ("/-/" in path) parts(path.substringAfter("/-/")) else null
            if (page == null && names.size > 2 && (server in flat || names.size > 3 && names[2] in pages)) {
                page = names.drop(2)
                names = names.take(2)
            }
            val name = names.lastOrNull()?.removeSuffix(".git").orEmpty()
            val owner = names.dropLast(1)
            if (name.isEmpty() || owner.isEmpty() || (owner + name).any { it == "." || it == ".." || it.any(Char::isISOControl) }) return null
            val leads = page.orEmpty()
            return RepositoryPlace(server, owner.joinToString("/"), name,
                if (leads.firstOrNull() == "tree") leads.drop(1).joinToString("/").ifEmpty { null } else null,
                if (leads.firstOrNull() in pulls) leads.getOrNull(1)?.toIntOrNull()?.takeIf { it > 0 } else null)
        }

        private fun decoded(text: String): String? {
            if ('%' !in text) return text
            val bytes = text.encodeToByteArray()
            val out = ByteArrayOutputStream(bytes.size)
            var at = 0
            while (at < bytes.size) if (bytes[at] == '%'.code.toByte()) {
                if (at + 2 >= bytes.size) return null
                val digits = CharArray(2) { bytes[at + 1 + it].toInt().toChar() }
                out.write(String(digits).takeIf { all -> all.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' } }?.toInt(16) ?: return null)
                at += 3
            } else out.write(bytes[at++].toInt())
            return try { out.toByteArray().decodeToString(throwOnInvalidSequence = true) } catch (_: CharacterCodingException) { null }
        }
    }
}
