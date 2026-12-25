package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.Ticket
import com.bgnresearch.moonship.bridge.base64
import java.io.Closeable
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class AppModelTest {
    private val endpoint = Endpoint("host.example", "someone", 8022,
        listOf("SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')))
    private val device = ByteArray(16) { 3 }.base64()
    private val keeper = ByteArray(12) { 7 }.base64()
    private val ticket = Ticket.restored(JSONObject().put("grant", JSONObject().put("port", 4317)
        .put("certificate", ByteArray(80) { 7 }.base64()).put("expires", 4_000_000_000L)).toString())

    @Test fun validateDirectGrantsAgainstAccountDeviceAndMode() {
        val profile = Profile("Build", endpoint, installation = device, keeper = keeper, selected = 7,
            direct = DirectAccess(ticket, endpoint.user, device))
        assertNotNull(profile.access)
        assertNull(profile.copy(endpoint = endpoint.copy(user = "other")).access)
        assertNull(profile.copy(installation = ByteArray(16).base64()).access)
        assertNull(profile.copy(mode = Mode.Shell).access)
        assertNull(profile.copy(jump = "other").access)
        val restored = Profile.restored(profile.storage())
        assertEquals(7, restored.selected)
        assertEquals(profile.greeting, restored.greeting)
        assertEquals(profile.access!!.ticket.fingerprint, restored.access!!.ticket.fingerprint)
        assertNull(restored.resetKeeper().selected)
        assertNull(restored.resetKeeper().greeting)
        assertNotNull(restored.resetKeeper().access)
    }

    @Test fun permitDisplayLabelsOnPinnedDirectButNotSsh() {
        val account = Endpoint("10.0.2.2", "Display Name")
        val direct = Profile("Local", account, installation = device, direct = DirectAccess(ticket, account.user, device))
        assertTrue(Profile.restored(direct.storage()).valid)
        assertFalse(direct.copy(direct = null).valid)
        assertFalse(direct.copy(login = Credential.password("secret")).valid)
        assertFalse(account.valid)
    }

    @Test fun oneThatIsOnlyReachedOverAnotherIsKeptWithItsWay() {
        val profile = Profile("studio", Profile.NOWHERE, installation = device, through = listOf(Via("mac", "studio-1", "studio")), kind = DeviceKind.Desktop,
            told = PhoneThere("Work", "Pixel 10", setOf("pc"), joins = true), rested = 5)
        assertTrue(profile.valid && !profile.own && !profile.canEnroll && !profile.directOnly)
        assertEquals("", profile.account)
        val saved = profile.storage()
        assertFalse("It has no address that somebody could take for one", saved.has("endpoint"))
        assertEquals(profile, Profile.restored(saved))
        // Nothing leads to it, or it holds what only one with an address can have.
        assertFalse(profile.copy(through = emptyList()).valid)
        assertFalse(profile.copy(login = Credential.password("fixture")).valid)
        assertFalse(profile.copy(mode = Mode.Shell).valid)
        assertFalse(profile.copy(jump = "other").valid)
        // With an address of its own it goes on with what was written for it, and another user of it does not.
        val own = profile.copy(endpoint = endpoint, kept = profile.account)
        assertEquals("", Profile.restored(own.storage()).account)
        assertEquals(endpoint.user, own.copy(kept = null).account)
        // One that an earlier app kept has none of this.
        val before = Profile("Build", endpoint, installation = device).storage()
        for (field in listOf("through", "told", "kind", "rested", "account")) assertFalse(field, before.has(field))
        assertEquals(PhoneThere(), Profile.restored(before).told)
    }

    @Test fun neverLogLoginOrGrantContents() {
        val profile = Profile("Build", endpoint, login = Credential.password("fixture"),
            installation = device, direct = DirectAccess(ticket, endpoint.user, device))
        assertFalse(profile.toString().contains("fixture"))
        assertFalse(profile.toString().contains(device))
        assertFalse(profile.login.toString().contains("fixture"))
        assertTrue(profile.storage().toString().contains("fixture"))
        assertFalse(profile.copy(login = null).storage().toString().contains("fixture"))
    }

    @Test fun quoteMultiplexerNamesAsOneShellArgument() {
        assertEquals("'a'\\''b'", quote("a'b"))
        for (text in listOf("", "-a", "/a", "one.two", "bad:name", "\u0000", "a".repeat(129))) {
            assertFalse(validSession(text))
        }
        assertTrue(validSession("Ay araçları"))
        assertTrue(Mode.Tmux.attach("a'b", false).contains("attach-session"))
    }

    @Test fun capRapidRecoveryAndAvoidRetryStormsAfterShortLogins() {
        val retry = Retry()
        assertEquals(0, retry.next(15_000, 0, false, 0))
        assertEquals(360, retry.next(90, 50, false, 0))
        assertEquals(460, retry.next(null, 7_999, false, 0))
        repeat(8) { assertTrue(retry.next(null, 10_000, true, 0) <= 1_500) }
        assertEquals(8_000, retry.next(null, 31_000, true, 0))
        assertEquals(1_500, retry.next(null, 95_000, false, 0))
        assertEquals(8_000, retry.next(null, 120_000, false, 100))
        assertEquals(0, retry.next(1_000, 1_000, true))
    }

    @Test fun raceOnlyTwoRoutesAndRetireTheLosingTransport() = runBlocking {
        val started = mutableSetOf<String>()
        val closed = mutableSetOf<String>()
        val value = firstRoute(listOf("a", "b", "c"), 0) { host ->
            started.add(host)
            Closeable { closed.add(host) }
        }
        value.close()
        assertEquals(setOf("a", "b"), started)
        assertEquals(started, closed)
    }

    @Test fun surfaceIdentityErrorEvenWhenOtherRouteIsOffline() {
        val failure = assertThrows(LinkException::class.java) {
            runBlocking {
                firstRoute<Closeable>(listOf("a", "b"), 0) { host ->
                    if (host == "a") delay(10)
                    throw LinkException(if (host == "a") Failure.Offline else Failure.Identity)
                }
            }
        }
        assertEquals(Failure.Identity, failure.failure)
    }

    @Test fun rejectedVideoGrantStopsTheRaceBeforeAnyCapture() {
        var closed = false
        val error = assertThrows(LinkException::class.java) {
            runBlocking {
                firstRoute<Closeable>(listOf("a", "b"), 0, stopOnRejection = true) { host ->
                    if (host == "a") throw LinkException(Failure.Identity)
                    Closeable { closed = true }
                }
            }
        }
        assertEquals(Failure.Identity, error.failure)
        assertTrue(closed)
    }

    @Test fun pageEveryLeafAtMostTwelveAtATime() {
        val all = (1..37).map { Pane.Terminal(it) }
        val tree = Pane.Split(true, all, List(all.size) { it + 1L })
        val groups = tree.ids.map { tree.groupFor(it) }.distinct()
        assertEquals(4, groups.size)
        assertEquals(tree.ids, groups.flatMap { it.ids })
        assertTrue(groups.all { it.ids.size in 9..10 })
    }

    @Test fun preserveHingeAndChooseNeighborAlongGreatestSharedEdge() {
        val stacked = Pane.Split(false, listOf(Pane.Terminal(12), Pane.Terminal(13)), listOf(1, 2))
        val tree = Pane.Split(true, listOf(Pane.Terminal(11), stacked), listOf(1, 5))
        val plan = PanePlan(tree, 800f, 600f, Fold(true, 385f, 415f))
        assertEquals(385f, plan.cells.getValue(11).right)
        assertEquals(415f, plan.cells.getValue(13).left)
        assertEquals(13, plan.neighbor(11, Side.Right))
        assertEquals(12, plan.neighbor(13, Side.Up))
        assertEquals(11, plan.neighbor(13, Side.Left))
        assertNull(plan.neighbor(12, Side.Up))
        assertTrue(plan.handles.isEmpty())
    }

    @Test fun denseRowsAndExtremeWeightsKeepReadablePanes() {
        val tree = Pane.Split(true, (1..11).map { Pane.Terminal(it) }, List(11) { 1L })
        val plan = PanePlan(tree, 460f, 180f)
        assertTrue(plan.cells.values.all { it.width >= 145 && it.height >= 116 })
        assertEquals(11, plan.cells.size)
        assertTrue(plan.contentHeight > 180f)
        assertTrue(plan.handles.isEmpty())
        val pair = Pane.Split(true, tree.children.take(2), listOf(Long.MAX_VALUE, 1))
        val two = PanePlan(pair, 400f, 190f)
        assertTrue(two.cells.values.all { it.width.isFinite() && it.width >= 145f })
        assertEquals(950_000, two.handles.single().millionths(1_000f))
    }

    @Test fun aSavedStandbyChoiceIsIgnoredSinceItLeftTheComputersPage() {
        val p = Profile("Build", endpoint, installation = device, keeper = keeper)
        assertFalse(p.usesStandby)
        // Saved by 0.15.8 with standby on: read back without error, and not used.
        val saved = Profile.restored(p.copy(standby = true).storage())
        assertTrue(saved.standby)
        assertTrue(saved.supportsStandby)
        assertFalse(saved.usesStandby)
    }

    @Test fun idleRouteRetryStopsOnIdentityOrCredentialFailure() {
        val backoff = StandbyRetry()
        assertFalse(backoff.due(Long.MAX_VALUE))
        for (seconds in listOf(4, 8, 16, 32, 64, 120, 120)) {
            backoff.failed(Failure.Timeout, 400L)
            assertFalse(backoff.due(399L + 1_000 * seconds))
            assertTrue(backoff.due(400L + 1_000 * seconds))
        }
        for (failure in listOf(Failure.Identity, Failure.Authentication, Failure.HostKey, Failure.Installation, Failure.Keeper)) {
            backoff.failed(failure, 0)
            assertFalse(backoff.due(Long.MAX_VALUE))
        }
    }

    @Test fun directOverrideValidatesBeforeNormalizingAndNeverReplacesSshAddresses() {
        val profile = Profile("Build", endpoint, installation = device, keeper = keeper, alternate = "spare.local",
            selected = 42, direct = DirectAccess(ticket, endpoint.user, device))
        for (bad in listOf("ssh://server", "other:123", "[server]", "[2001:db8::1]:443", "invalid host")) {
            assertNull(profile.withTransport(Route.Direct, bad))
        }
        val direct = checkNotNull(profile.withTransport(Route.Direct, "  [2001:db8::1]  "))
        assertEquals(listOf("2001:db8::1"), direct.directAddresses)
        assertEquals(profile.addresses, direct.addresses)
        assertEquals(42, direct.selected)
        assertEquals(profile.greeting, direct.greeting)
        assertSame(ticket, direct.access?.ticket)
        val ssh = checkNotNull(direct.withTransport(Route.SSH, "unreviewed"))
        assertEquals(direct.directAddresses, ssh.directAddresses)
        assertEquals(profile.addresses, ssh.withTransport(Route.Automatic, "")?.directAddresses)
    }

    @Test fun expiredGrantRequiresFreshPairingAndDirectOnlyCannotInventAnSshIdentity() {
        val profile = Profile("Build", endpoint, installation = device, keeper = keeper,
            direct = DirectAccess(ticket, endpoint.user, device))
        val only = profile.copy(endpoint = endpoint.copy(fingerprints = emptyList()))
        assertNull(only.withTransport(Route.Automatic, ""))
        assertNull(only.withTransport(Route.SSH, ""))
        assertTrue(checkNotNull(only.withTransport(Route.Direct, "")).directOnly)
        val expired = Ticket.restored(JSONObject(ticket.storage()).apply {
            getJSONObject("grant").put("expires", 1)
        }.toString())
        val paired = profile.copy(direct = DirectAccess(expired, endpoint.user, device))
        assertNull(paired.withTransport(Route.Direct, ""))
        assertNull(paired.withTransport(Route.Automatic, ""))
        assertEquals(Route.SSH, paired.withTransport(Route.SSH, "")?.route)
    }
}
