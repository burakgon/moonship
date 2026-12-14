package com.bgnresearch.moonship

import androidx.activity.compose.setContent
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

internal class AgentComposerHostTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()

    private fun press(tag: String) = ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()

    private fun ime(): Boolean = ViewCompat.getRootWindowInsets(ui.activity.window.decorView)
        ?.isVisible(WindowInsetsCompat.Type.ime()) == true

    private fun open(): AgentPage {
        loginDirect()
        openTerminal()
        val activity = ui.activity
        val state = ui.runOnUiThread { fleet }
        if (options.getString("double") == "yes") {
            val postures = WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity)
            ui.runOnUiThread {
                activity.setContent {
                    val posture by postures.collectAsState(null)
                    val fold = posture?.displayFeatures?.filterIsInstance<FoldingFeature>()?.firstOrNull()
                    val density = LocalDensity.current.density
                    CompositionLocalProvider(
                        LocalDensity provides Density(density, 2f), LocalFleet provides state, LocalFold provides fold,
                    ) {
                        MoonTheme(state.settings) { ClientWindow(state) {} }
                    }
                }
            }
            ui.waitForIdle()
        }
        waitFor("usable terminal and provider catalog") { session.view?.inputEnabled == true && "codex" in host.programs }
        press("workspace-agents")
        waitFor("new agent draft") {
            val page = fleet.panel as? AgentPage
            page?.ready == true && !page.fetching && page.program.isNotEmpty()
        }
        return ui.runOnUiThread { fleet.panel as AgentPage }
    }

    private val modelLabel get() = "Orbit One · " + context.getString(R.string.prompt_effort_high)

    private fun chooseModel(page: AgentPage) {
        press("agent-program")
        click("agent-program-codex")
        ui.waitUntil(6_000) {
            !ui.onNodeWithTag("agent-model-save").fetchSemanticsNode().config
                .contains(androidx.compose.ui.semantics.SemanticsProperties.Disabled)
        }
        val options = ui.onNodeWithTag("agent-models-list")
        options.performScrollToNode(hasTestTag("agent-choice-orbit-1"))
        click("agent-choice-orbit-1")
        options.performScrollToNode(hasTestTag("agent-effort-high"))
        click("agent-effort-high")
        capture("composer-reasoning")
        press("agent-model-save")
        waitFor("current catalog and chosen model") {
            page.program == "codex" && !page.fetching && !page.missingModel &&
                page.draft.model == ModelPick("orbit-1", "high") && page.modelSummary == ModelSummary("Orbit One", "high")
        }
        ui.onNodeWithTag("agent-program").assertContentDescriptionContains(modelLabel, substring = true)
    }

    private fun visible(tag: String) {
        val node = ui.onNodeWithTag(tag).assertIsDisplayed().fetchSemanticsNode()
        assertTrue("$tag clipped by keyboard", node.boundsInWindow.height + 2 >= node.size.height)
        assertTrue("$tag clipped by adjacent controls", node.boundsInWindow.width + 2 >= node.size.width)
    }

    @Test fun keyboardLeavesTheSameInputModelAndAuthorityAvailableInLandscape() {
        assumeTrue(context.resources.configuration.screenHeightDp < 480)
        val page = open()
        chooseModel(page)
        press("agent-mode")
        press("agent-text")
        waitFor("landscape keyboard") { ime() }
        ui.waitForIdle()
        val text = "Keep this exact target.\nPlease review the current screen."
        val field = ui.onNodeWithTag("agent-text")
        field.assertIsFocused().performTextInput(text)
        capture("composer-landscape")
        for (tag in listOf("agent-text", "agent-program", "agent-mode", "agent-ask", "agent-send")) visible(tag)
        ui.onNodeWithTag("agent-mode").assertIsSelected()
        press("agent-ask")
        field.assertIsFocused()
        ui.runOnUiThread {
            assertTrue(ime())
            assertEquals(text, page.draft.text)
            assertEquals(false, page.envelope()?.message?.task)
            assertEquals("orbit-1@high", page.envelope()?.message?.model)
            assertNull(page.draft.attempt)
        }
        press("agent-mode")
        press("agent-hide-ime")
        waitFor("keyboard hidden on request") { !ime() }
        capture("composer-closed-ime")
        press("agent-text")
        waitFor("second keyboard") { ime() }
        ui.waitForIdle()
        press("agent-send")
        waitFor("permission review") { page.delivery != null && !ime() }
        ui.onNodeWithTag("agent-confirm-target").performScrollTo().assertIsDisplayed()
        ui.onNode(hasText(modelLabel, substring = true) and
            hasAnyAncestor(hasTestTag("agent-confirm-target")), useUnmergedTree = true).assertIsDisplayed()
        ui.onNodeWithTag("agent-confirm-send").performScrollTo().assertIsDisplayed()
        ui.runOnUiThread {
            val message = checkNotNull(page.delivery).message
            assertEquals(text, message.body)
            assertTrue(message.task)
            assertEquals("orbit-1@high", message.model)
            assertEquals(session.id, message.parent)
            assertNull(page.draft.attempt)
            assertTrue(page.history.isEmpty())
        }
    }

    @Test fun selectedModelAndFocusedDraftSurviveAnOpenBookAndTabletopHinge() {
        assumeTrue(context.resources.configuration.screenWidthDp >= 820)
        val page = open()
        chooseModel(page)
        press("agent-text")
        waitFor("open keyboard") { ime() }
        val field = ui.onNodeWithTag("agent-text")
        field.assertIsFocused().performTextInput("Read this")
        val activity = ui.activity
        val vertical = ui.runOnUiThread {
            TestFold(activity, activity.window.decorView.width / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL)
        }
        val horizontal = ui.runOnUiThread {
            TestFold(activity, activity.window.decorView.height / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.HORIZONTAL)
        }
        for ((index, hinge) in listOf(vertical, null, horizontal, null).withIndex()) {
            folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOfNotNull(hinge)))
            ui.waitForIdle()
            capture("composer-fold-$index")
            field.assertIsDisplayed().assertIsFocused()
            if (hinge != null) {
                val rect = field.fetchSemanticsNode().boundsInWindow
                if (hinge == vertical) assertTrue(rect.left >= hinge.bounds.right)
                else assertTrue(rect.bottom <= hinge.bounds.top || rect.top >= hinge.bounds.bottom)
            }
            visible("agent-ask")
            visible("agent-program")
            visible("agent-send")
            ui.runOnUiThread {
                assertTrue(ime())
                assertEquals("Read this", page.draft.text)
                assertEquals(false, page.envelope()?.message?.task)
                assertEquals("orbit-1@high", page.envelope()?.message?.model)
                assertNull(page.draft.attempt)
            }
        }
        field.performTextInput(" only")
        assertEquals("Read this only", ui.runOnUiThread { page.draft.text })
    }

    @Test fun aMissingModelOrReasoningLevelCannotFallBackWithoutReview() {
        val page = open()
        chooseModel(page)
        val previous = ui.runOnUiThread {
            page.draft.change("Stay with this choice")
            assertTrue(page.canSend)
            page.draft.model = ModelPick("orbit-1", "unlisted")
            assertNull(page.envelope())
            val before = page.options
            page.models()
            before
        }
        waitFor("model refresh cannot grant another level") {
            !page.fetching && page.options !== previous && page.options.models.isNotEmpty() &&
                page.missingModel && page.draft.model.effort == "unlisted"
        }
        press("agent-missing-model")
        ui.runOnUiThread { page.dialog = null }
        assertNull(ui.runOnUiThread { page.envelope() })
        ui.runOnUiThread {
            page.draft.model = ModelPick("unsupported")
            assertNull(page.envelope())
        }
        ui.onNodeWithTag("agent-send").assertIsNotEnabled()
        capture("composer-missing-model")
        chooseModel(page)
        assertTrue(ui.runOnUiThread { page.draft.text == "Stay with this choice" && page.canSend })
    }
}
