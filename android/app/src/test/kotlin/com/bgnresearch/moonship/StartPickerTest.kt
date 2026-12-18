package com.bgnresearch.moonship

import com.bgnresearch.moonship.NewTabTest.Companion.english
import com.bgnresearch.moonship.NewTabTest.Companion.turkish
import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.LastStart
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The chip of a new workspace and where it opens (0.27). */
class StartPickerTest {
    private val claude = AgentProfile("claude", "claude", "Claude Code")
    private val work = AgentProfile("claude@work", "claude", "Claude Code · Work", "Work", "--chrome", "opus", "high")
    private val models = listOf(AgentModel("opus", "Opus 5.5", "high", listOf("low", "high", "xhigh")), AgentModel("haiku", "Haiku 5.5", "", listOf("low")))

    @Test fun theChipSaysTheModelThenTheEffortAndTheProfile() {
        assertEquals(StartChip("Opus 5.5", "High · Work"), StartChip.words(work, "claude@work", ModelPick("opus", "high"), models, english))
        // The model as its id until the list names it; the effort alone where the profile is the agent's own.
        assertEquals(StartChip("opus", "High · Work"), StartChip.words(work, "claude@work", ModelPick("opus", "high"), null, english))
        assertEquals(StartChip("Haiku 5.5", "Low"), StartChip.words(claude, "claude", ModelPick("haiku", "low"), models, english))
        // No model named: the agent's name, then the profile's.
        assertEquals(StartChip("Claude Code", ""), StartChip.words(claude, "claude", ModelPick(), models, english))
        assertEquals(StartChip("Claude Code", "Work"), StartChip.words(work, "claude@work", ModelPick(), models, english))
        // A Terminal only, and a computer of before profiles: the agent's name alone.
        assertEquals(StartChip("Terminal", ""), StartChip.words(null, "", ModelPick(), null, english))
        assertEquals(StartChip("Terminal", ""), StartChip.words(null, "", ModelPick(), null, turkish))
        assertEquals(StartChip("Codex", ""), StartChip.words(null, "codex", ModelPick(), null, english))
        // TalkBack: its words, then what the plan has left in the row's words.
        assertEquals("Opus 5.5, High · Work, Week 81% left", StartChip.spoken(StartChip("Opus 5.5", "High · Work"), "Week 81% left"))
        assertEquals("Terminal", StartChip.spoken(StartChip("Terminal", ""), null))
    }

    @Test fun aNewWorkspaceOpensWhereTheProjectsLastOneWasMade() {
        assertEquals(Place.Folder, opensAt(LastStart.Place.Folder, folderAllowed = true))
        // In its folder where a computer cannot make a workspace there: a new branch.
        assertEquals(Place.Fresh, opensAt(LastStart.Place.Folder, folderAllowed = false))
        assertEquals(Place.Fresh, opensAt(LastStart.Place.Branch, folderAllowed = true))
        assertNull(opensAt(null, folderAllowed = true))
    }

    @Test fun aChatsModeHasOneShortWordWhereItsWholeWordsDoNotFit() {
        assertEquals("Ask", english(ChatModeWord.short("Ask before edits")!!, emptyArray()))
        assertEquals("Sor", turkish(ChatModeWord.short("Ask before edits")!!, emptyArray()))
        assertEquals("Edit", english(ChatModeWord.short("Accept edits")!!, emptyArray()))
        assertEquals("Atla", turkish(ChatModeWord.short("Bypass permissions")!!, emptyArray()))
        // The agent's own words, and those short already, have none.
        assertNull(ChatModeWord.short("Default"))
        assertNull(ChatModeWord.short("Plan"))
    }
}
