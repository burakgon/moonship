package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BrowserAgents
import com.bgnresearch.moonship.bridge.BrowserProfile
import com.bgnresearch.moonship.bridge.BrowserProfiles
import org.json.JSONArray
import org.json.JSONObject

/** The profiles of the browser of a computer that is made up, beside the two that are always there. It does what it is asked with them as a Moonship does, and answers with all of them. */
internal class ToldProfiles(vararg own: BrowserProfile, projects: Map<String, String> = emptyMap(), opens: Map<String, String> = emptyMap()) {
    var list = BrowserProfiles(listOf(BrowserProfile(BrowserProfiles.STANDARD, "Default")) + own + BrowserProfile(BrowserProfiles.SECRET, "Private"), projects = projects, opens = opens)
        private set

    /** [words] are those after `browser`. */
    @Synchronized fun answer(words: List<String>): String {
        val of = words.getOrNull(1).orEmpty()
        fun change(change: (BrowserProfile) -> BrowserProfile) {
            if (list[of] == null) throw ToldWire.No("That browser profile is gone.")
            list = list.copy(profiles = list.profiles.map { if (it.id == of) change(it) else it })
        }
        fun Map<String, String>.put(value: String) = minus(of) + if (value.isEmpty()) emptyMap() else mapOf(of to value)
        list = list.copy(made = "")
        when (words.first()) {
            "list" -> Unit
            "add" -> {
                if (list.profiles.any { it.name.equals(of, ignoreCase = true) }) throw ToldWire.No("A profile is called $of already.")
                val made = "p%08x".format(list.profiles.size)
                list = list.copy(profiles = list.profiles + BrowserProfile(made, of, colour = list.profiles.count { it.own }), made = made)
            }
            "rename" -> change { it.copy(name = words[2]) }
            "colour" -> change { it.copy(colour = words[2].toInt()) }
            "agents" -> change { it.copy(agents = BrowserAgents(words[2] == "but", words.drop(3))) }
            "remove" -> list = list.copy(profiles = list.profiles.filter { it.id != of }, projects = list.projects.filterValues { it != of }, opens = list.opens.filterValues { it != of })
            "project" -> list = list.copy(projects = list.projects.put(words[2]))
            "opens" -> list = list.copy(opens = list.opens.put(words[2]))
            "new-pages" -> list = list.copy(newPages = of)
            else -> throw ToldWire.No("This Moonship does not know that of the browser's profiles.")
        }
        val rows = list.profiles.map { one ->
            JSONObject().put("id", one.id).put("name", one.name).putOpt("colour", one.colour).put("agents", JSONObject().put("how", if (one.agents.later) "but" else "only").put("keys", JSONArray(one.agents.keys)))
        }
        return JSONObject().put("profiles", JSONArray(rows)).put("default", list.newPages).put("projects", JSONObject(list.projects)).put("opens", JSONObject(list.opens))
            .putOpt("made", list.made.ifEmpty { null }).toString()
    }
}
