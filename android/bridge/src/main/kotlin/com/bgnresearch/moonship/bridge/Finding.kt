package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/* A project that is not where it was, or nowhere else yet: its computer finds the folder it moved to, and gives it a repository on GitHub that others can be cloned from. */

/** Where a project may be whose folder is gone. */
data class Located(
    /** The one folder that holds its repository; null where none does, or several do. */
    val found: String?,
    /** Those several: copies, none of which is surely the one that moved. */
    val copies: List<String> = emptyList(),
) {
    internal companion object {
        fun of(json: JSONObject) = Located((json.opt("found") as? String)?.takeIf { it.wholeFolder() }, json.optJSONArray("copies").folders().take(50))
    }
}

/** Where the project of [folder] is now, as far as its repository tells. */
suspend fun ProjectDirectory.locate(folder: String): Located = call("locate", folder) { Located.of(this) }

/** The project of [folder] goes on in [to]. Null once it does; where that may be another repository, what differs: then nothing was done, unless it was to go on there [anyway]. */
suspend fun ProjectDirectory.relocate(folder: String, to: String, anyway: Boolean = false): String? =
    call(*listOfNotNull("relocate", folder, to, if (anyway) "--anyway" else null).toTypedArray()) { (opt("differs") as? String)?.takeIf { it.isNotBlank() }?.take(4096) }

/** The files among a workspace's commits that look like keys: they would go to GitHub with it. */
suspend fun ProjectDirectory.secretsToPublish(workspace: String): List<String> = call("publish", workspace) { optJSONArray("secrets").strings().filter { it.safeLabel(4096) }.take(500) }

/** The project of [folder] gets a repository on the person's GitHub, for them alone or [open] to everybody, and what is committed is pushed there. Its address. */
suspend fun ProjectDirectory.publish(folder: String, open: Boolean): String = call("publish", folder, if (open) "public" else "private") { text("github") }
