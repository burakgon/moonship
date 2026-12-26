package com.bgnresearch.moonship

import com.bgnresearch.moonship.AppWords.Companion.says
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.UpdateAbility
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.UpdateEntry.Kind
import com.bgnresearch.moonship.bridge.UpdateEntry.State
import com.bgnresearch.moonship.bridge.UpdateThing
import com.bgnresearch.moonship.bridge.VersionReading
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the page of updates says of each thing and offers for it, and what one press on all of them begins. */
class UpdateWordsTest {
    private fun behind(from: String = "0.178.0", to: String = "0.179.0", runs: Boolean = true) = VersionReading("/bin/it", from, to, VersionReading.State.Behind, runs = runs)
    private fun moonship(reading: VersionReading = behind("0.46.0", "0.47.0"), entry: UpdateEntry? = null) = UpdateThing(emptyList(), reading, entry)
    private fun agent(id: String, reading: VersionReading = behind(), entry: UpdateEntry? = null) = UpdateThing(listOf(AgentProfile(id, id)), reading, entry)
    private fun entry(state: State, says: String = "", kind: Kind = Kind.Update, terminal: Int? = null, atWork: Int = 0, minutes: Int = 0, kept: Int = 0, window: Boolean = false) =
        UpdateEntry(4, kind, listOf("codex"), "Codex", "0.178.0", "0.179.0", state = state, atWork = atWork, minutes = minutes, says = says, terminal = terminal, kept = kept, windowWaits = window)
    private fun UpdateThing.read() = lines().map { says(it.words) }
    private fun UpdateThing.english() = lines().map { AppWords.english.say(it.words) }

    @Test fun whatIsBehindSaysBothVersionsAndIsUpdatedOrHasItsCommand() {
        val codex = agent("codex")
        assertEquals(listOf(UpdateAct.Update), codex.acts(takes = true))
        assertEquals(listOf("0.178.0 → 0.179.0" to "0.178.0 → 0.179.0"), codex.read())
        // The arrow is no word for whoever hears the row.
        assertEquals("0.178.0, the newest is 0.179.0" to "0.178.0, en yenisi 0.179.0", says(codex.lines().single().spoken))
        // Where the computer cannot do it the person has the command, and why; without one, who does it.
        val own = agent("codex", behind(runs = false).copy(command = "sudo npm i -g codex", said = "Its folder belongs to another user. Run the command yourself with sudo."))
        assertEquals(listOf(UpdateAct.Copy), own.acts(takes = false))
        assertEquals("Klasörü başka bir kullanıcının. Komutu kendiniz sudo ile çalıştırın.", own.read().last().second)
        val app = agent("codex", behind(runs = false).copy(method = "app"))
        assertEquals(emptyList<UpdateAct>(), app.acts(takes = false))
        assertEquals("Its app updates it." to "Kendi uygulaması günceller.", app.read().last())
        // An older Moonship cannot update its agents, and nothing is offered there.
        assertEquals(emptyList<UpdateAct>(), codex.acts(takes = false))
        assertEquals(listOf("0.179.0 · Up to date" to "0.179.0 · Güncel"), agent("codex", behind("0.179.0").copy(state = VersionReading.State.Current)).read())
        // One of before 0.29 does not say which it is.
        assertEquals("→ 0.47.0", moonship(olderReading(null, "0.47.0", asked = true)).english().single())
    }

    @Test fun eachStateOfAnUpdateSaysHowItGoesAndOffersWhatHelps() {
        fun of(entry: UpdateEntry, reading: VersionReading = behind()) = agent("codex", reading, entry).let { it.acts(takes = false) to it.english().last() }
        assertEquals(listOf(UpdateAct.Now, UpdateAct.Out) to "Waits for 2 agents at work", of(entry(State.Waits, atWork = 2)))
        assertEquals(listOf(UpdateAct.Out) to "Waits for its turn", of(entry(State.Queued)))
        assertEquals(emptyList<UpdateAct>() to "Updating to 0.179.0…", of(entry(State.Runs)))
        assertEquals(listOf(UpdateAct.Answer) to "It asks “Replace it?”", of(entry(State.Asks, "Replace it?", terminal = 12)))
        assertEquals(listOf(UpdateAct.Terminal) to "Nothing from it for 3 minutes", of(entry(State.Quiet, minutes = 3)))
        // One this phone looks after has a Terminal to be looked at, and is under way for all that is known.
        assertEquals(listOf(UpdateAct.Terminal) to "Updating to 0.179.0…", of(entry(State.Quiet)))
        assertEquals(listOf(UpdateAct.Again, UpdateAct.Terminal) to "The disk is full. Make room, then try again.", of(entry(State.Failed, "The disk is full. Make room, then try again", terminal = 12)))
        assertEquals(listOf(UpdateAct.Again) to "Not finished: the computer restarted", of(entry(State.Cut, "the computer restarted")))
        // To try it again would end the same way.
        assertEquals(listOf(UpdateAct.Copy), of(entry(State.Failed, "/usr/lib/node_modules belongs to another user. Run the command yourself with sudo"), behind().copy(command = "npm i -g codex")).first)
        // It is there now, however that came: that it did not go through is told no more.
        assertEquals(emptyList<UpdateAct>() to "0.179.0 · Up to date", of(entry(State.Failed), behind("0.179.0").copy(state = VersionReading.State.Current)))
        assertEquals(listOf("0.179.0 · Updated", "1 running agent has it from its next start"), agent("codex", entry = entry(State.Done, kept = 1)).english())
        val window = moonship(entry = entry(State.Done, kind = Kind.Moonship, window = true)).read().last()
        assertEquals("Its window takes it on once nothing unsaved is open there." to "Oradaki pencere, kaydedilmemiş bir şey kalmayınca yeni sürüme geçer.", window)
        assertEquals("It did not go through" to "Güncelleme tamamlanmadı", moonship(entry = entry(State.Failed, kind = Kind.Moonship)).read().last())
    }

    @Test fun twoProfilesOfOneProgramAreOneRowThatNamesBoth() {
        val both = UpdateThing(listOf(AgentProfile("codex", "codex", "Codex"), AgentProfile("codex@work", "codex", "Codex · Work", "Work")), behind())
        assertEquals(listOf("Codex, Work", "0.178.0 → 0.179.0"), both.english())
    }

    @Test fun updateAllBeginsWithMoonshipAndTakesWhatAComputerCanDoItself() {
        val here = UpdateAbility(versions = true, agents = true, moonship = true)
        val codex = agent("codex")
        val things = listOf(codex, agent("pi", behind(runs = false)), agent("claude", behind("2.1").copy(state = VersionReading.State.Current)), moonship())
        assertEquals(listOf("moonship", "codex"), startable(things, here).map { it.id })
        // An older one takes its agents along once its Moonship is new; until then it cannot.
        assertEquals(listOf("moonship", "codex"), startable(things, UpdateAbility(versions = true)).map { it.id })
        assertEquals(emptyList<UpdateThing>(), startable(things.dropLast(1), UpdateAbility(versions = true)))
        assertEquals(emptyList<UpdateThing>(), startable(things, null))
        // What goes on is not begun twice, and what failed meanwhile waits for its own Try Again.
        val goes = listOf(moonship(entry = entry(State.Runs, kind = Kind.Moonship)), codex.copy(entry = entry(State.Failed)), agent("opencode"))
        assertEquals(listOf("opencode"), startable(goes, here).map { it.id })
        assertEquals(listOf("codex"), startable(listOf(codex.copy(entry = entry(State.Failed))), here).map { it.id })
        assertEquals("Moonship on 2 computers, 5 agents" to "2 bilgisayarda Moonship, 5 ajan", says(UpdateSum(2, 5).covers(alone = false)))
        assertEquals("Moonship, 1 agent" to "Moonship, 1 ajan", says(UpdateSum(1, 1).covers(alone = true)))
        assertEquals("1 agent · 2 updates under way" to "1 ajan · 2 güncelleme sürüyor", says(UpdateSum(0, 1, 2).covers(alone = false)))
    }

    @Test fun anOlderMoonshipIsMeasuredByTheNewestThatIsKnownHere() {
        assertEquals("0.47.1", newestOf(listOf("0.46.0", "", "0.47.1", "0.47.0")))
        val old = olderReading("0.46.0", "0.47.0", asked = true)
        assertTrue(old.updatable)
        assertFalse(olderReading("0.46.0", "0.47.0", asked = false).updatable)
        assertEquals(VersionReading.State.Current, olderReading("0.47.0", "0.47.0", asked = true).state)
        // What an update brought is known before the computer is asked again. Where it was not the newest there is more to do.
        assertEquals("0.47.0" to VersionReading.State.Current, old.brought("0.47.0").let { it.installed to it.state })
        assertEquals("0.46.5" to VersionReading.State.Behind, old.brought("0.46.5").let { it.installed to it.state })
        assertEquals("0.47.0" to VersionReading.State.Current, old.brought("").let { it.installed to it.state })
    }
}
