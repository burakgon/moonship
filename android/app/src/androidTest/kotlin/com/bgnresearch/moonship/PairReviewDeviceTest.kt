package com.bgnresearch.moonship

import android.view.WindowManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.ConnectionCard
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import java.io.File
import java.util.Base64
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Fixed emulator gateway and disposable home only. Alias tests point the
 * primary address at the AVD loopback and the secondary at this fixture. */
internal class PairReviewDeviceTest : EmulatorClient() {
    private fun assertProtected() {
        ui.waitForIdle()
        ui.runOnUiThread { assertTrue(ui.activity.window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0) }
    }

    private fun pairing(endpoint: Endpoint, alternate: String = ""): Pairing {
        val raw = JSONObject().put("version", 1).put("name", "Portable").put("endpoint", endpoint.toJson())
            .put("alternate", alternate).toString()
        return ui.runOnUiThread {
            val form = Pairing()
            fleet.open(form)
            form.read(raw.encodeToByteArray())
            assertTrue(form.card is ConnectionCard.SSH)
            form
        }
    }

    private fun givePassword() {
        val password = JSONObject(File(context.cacheDir, "test-access").readText()).getString("password")
        ui.onNodeWithTag("ssh-password").performTextInput(password)
        waitFor("credential entered") { (fleet.panel as? SignIn)?.canContinue == true }
        ui.onNodeWithTag("login").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun login() {
        givePassword()
        // A computer that signs in shows the list, or stays on screen when it was there.
        waitFor("fresh login") { fleet.panel == null && fleet.saved.any { it.online } }
    }

    private val otherKey get() = "SHA256:" + Base64.getEncoder().withoutPadding().encodeToString(ByteArray(32))

    @Test fun secondaryAddressAndExtraKeysNeverReplaceTheVerifiedProfile() {
        loginSSH()
        openTerminal()
        val endpoint = ui.runOnUiThread { host.profile.endpoint }
        val link = ui.runOnUiThread { host.link }
        val terminal = ui.runOnUiThread { session }
        val offered = endpoint.copy(host = "127.0.0.1", fingerprints = endpoint.fingerprints + otherKey)
        pairing(offered, endpoint.host)
        ui.onNodeWithTag("pair-add-alternate").performScrollTo().assertIsOff()
        click("approve-pair")
        waitFor("no opt in") { fleet.panel == null && host.profile.alternate.isEmpty() && terminal.view != null }
        pairing(offered, endpoint.host)
        click("pair-add-alternate")
        ui.onNodeWithTag("pair-add-alternate").assertIsOn()
        assertProtected()
        click("approve-pair")
        waitFor("explicit addition") { fleet.panel == null && host.profile.alternate == offered.host }
        ui.runOnUiThread {
            assertEquals(endpoint, host.profile.endpoint)
            assertEquals(1, fleet.saved.size)
            assertSame(link, host.link)
            assertSame(terminal, session)
            assertTrue(host.hasLogin && host.profile.login == null)
        }
        pairing(endpoint, "127.0.0.2")
        ui.onNodeWithTag("pair-add-alternate").assertDoesNotExist()
        click("approve-pair")
        waitFor("manual address retained") { fleet.panel == null && host.profile.alternate == offered.host }
        pairing(endpoint.copy(fingerprints = listOf(otherKey)))
        ui.onNodeWithTag("approve-pair").assertDoesNotExist()
        ui.onNodeWithTag("pair-manage").performScrollTo().assertIsDisplayed()
        assertProtected()
        click("pair-manage")
        waitFor("conflict leads only to saved computers") {
            fleet.panel === Panel.Computers && link === host.link && host.profile.endpoint == endpoint && fleet.saved.size == 1
        }
    }

    @Test fun changedReviewCannotAuthorizeAnAddressOrSignInWithStaleCredentials() {
        loginSSH()
        val endpoint = ui.runOnUiThread { host.profile.endpoint }
        val form = pairing(endpoint, "127.0.0.1")
        ui.runOnUiThread {
            val offer = form.card as ConnectionCard.SSH
            val reviewed = offer.review(fleet.saved.map { it.profile })
            host.change(host.profile.copy(alternate = "127.0.0.2"))
            form.pair(fleet, offer, reviewed, addAddress = true)
            assertEquals(R.string.pair_saved_changed, form.problem)
            assertEquals("127.0.0.2", host.profile.alternate)
            assertSame(form, fleet.panel)
            fleet.back()
            fleet.signIn(host)
            val login = fleet.panel as SignIn
            val live = host.link
            host.change(host.profile.copy(alternate = ""))
            login.password.edit { append("unused") }
            login.connect(fleet)
            assertEquals(Failure.Conflict.message(), login.problem)
            assertSame(live, host.link)
            assertSame(login, fleet.panel)
            assertTrue(host.interactive)
        }
    }

    /** Moonship was started anew on the computer since the phone saved it, and the phone has no way in any more. */
    private fun startedAnewSince() = ui.runOnUiThread {
        host.disconnect()
        host.change(host.profile.copy(keeper = Base64.getEncoder().encodeToString(ByteArray(16) { 7 }), direct = null))
    }

    /** The form has done its work: what is left is the question about the new Terminals, and after it nothing more is asked. */
    private fun asksOnceAndGoesOn() {
        waitFor("taken in, with the question about its new terminals") { fleet.panel == null && host.failure == Failure.Keeper }
        ui.runOnUiThread { host.acceptKeeper() }
        waitFor("connected") { host.online }
        ui.runOnUiThread { assertTrue(fleet.panel == null && fleet.saved.size == 1) }
    }

    @Test fun aComputerWhereMoonshipWasStartedAnewIsPairedWithAgain() {
        val auth = fixture()
        loginSSH(auth)
        startedAnewSince()
        ui.runOnUiThread {
            val form = Pairing()
            fleet.open(form)
            form.read(auth.getJSONObject("direct").toString().encodeToByteArray())
            assertTrue(form.card is ConnectionCard.Direct)
        }
        click("approve-pair")
        asksOnceAndGoesOn()
        assertTrue(ui.runOnUiThread { host.link?.direct != null })
    }

    @Test fun whoSignsInWhereMoonshipWasStartedAnewGivesThePasswordOnce() {
        loginSSH()
        startedAnewSince()
        ui.runOnUiThread { fleet.signIn(host) }
        givePassword()
        asksOnceAndGoesOn()
    }

    private fun alternate(direct: Boolean) {
        if (direct) loginDirect() else loginSSH()
        val owner = ui.runOnUiThread {
            val p = host.profile
            assertEquals("10.0.2.2", p.endpoint.networkHost)
            host.change(p.copy(endpoint = p.endpoint.copy(host = "127.0.0.1"), alternate = ""))
            fleet.open(Panel.Manage(host))
            host
        }
        click("manage-alternate")
        ui.onNodeWithTag("alternate-field").performTextReplacement("127.0.0.1")
        ui.onNodeWithTag("alternate-save").assertIsNotEnabled()
        ui.onNodeWithTag("alternate-field").performTextReplacement("10.0.2.2")
        assertProtected()
        click("alternate-save")
        waitFor("verified alias") { fleet.panel is Panel.Manage && owner.profile.alternate == "10.0.2.2" }
        ui.runOnUiThread { fleet.connect(owner) }
        if (!direct) {
            waitFor("login after changing primary") { fleet.panel is SignIn }
            login()
        }
        waitFor("primary unavailable, same verified computer") {
            host === owner && host.interactive && host.link?.host == "10.0.2.2"
        }
        openTerminal()
        val live = ui.runOnUiThread { fleet.open(Panel.Manage(owner)); owner.link }
        click("manage-alternate")
        click("alternate-remove")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("remove without closing a working channel") {
            fleet.panel is Panel.Manage && owner.profile.alternate.isEmpty() && owner.link === live && owner.interactive
        }
        ui.runOnUiThread { fleet.back() }
        waitFor("still attached") { session.view?.inputEnabled == true }
        submit("printf 'same %s\\n' computer")
        waitFor("PTY remains live") { "same computer" in session.screen!!.text }
    }

    @Test fun verifiedDirectAliasIsUsableWithoutSendingAnSshCredential() = alternate(true)

    @Test fun verifiedSshAliasKeepsTheCurrentLoginAlive() = alternate(false)

    @Test fun editSearchReconnectAndForgetOnlyTheChosenComputer() {
        loginSSH()
        val owner = ui.runOnUiThread {
            val first = host
            repeat(2) { n ->
                val endpoint = first.profile.endpoint.copy(user = "offline$n")
                fleet.app.update(Profile("Other $n", endpoint, automatic = false), adding = true)
            }
            fleet.home()
            first
        }
        waitFor("three computers") { fleet.saved.size == 3 }
        manage(owner)
        val live = ui.runOnUiThread { owner.link }
        // The name is kept when the page is left without Done, and when the field is left with Done.
        ui.onNodeWithTag("manage-name").performTextReplacement("Işık Laboratuvar")
        ui.runOnUiThread { fleet.back() }
        waitFor("name kept on leaving the page") { owner.profile.name == "Işık Laboratuvar" && owner.link === live }
        manage(owner)
        ui.onNodeWithTag("manage-name").performTextReplacement("Işık Çalışma")
        ui.onNodeWithTag("manage-name").performImeAction()
        click("manage-launch")
        waitFor("renamed without changing live login") {
            !owner.profile.automatic && owner.profile.name == "Işık Çalışma" && owner.link === live
        }
        ui.activityRule.scenario.recreate()
        waitFor("editor retains changes") { (fleet.panel as? Panel.Manage)?.host === owner }
        click("manage-login")
        waitFor("change login") { (fleet.panel as? SignIn)?.existing === owner }
        ui.runOnUiThread { fleet.back() }
        click("manage-disconnect")
        waitFor("disconnected") { !owner.wantsConnection && !owner.hasLogin && owner.link == null }
        click("manage-login")
        login()
        ui.runOnUiThread {
            assertTrue(owner.online && owner in fleet.saved)
            assertFalse(owner.profile.automatic)
            assertNull(owner.profile.login)
            fleet.home()
        }
        manage(owner)
        click("manage-forget")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        assertTrue(ui.runOnUiThread { owner in fleet.saved })
        click("manage-forget")
        ui.pressOnceSettled("computer-remove-now")
        waitFor("only the original profile removed") {
            fleet.saved.size == 2 && owner !in fleet.saved && !owner.online && fleet.saved.all { !it.wantsConnection }
        }
    }
}
