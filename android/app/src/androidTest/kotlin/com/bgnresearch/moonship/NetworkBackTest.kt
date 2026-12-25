package com.bgnresearch.moonship

import android.os.Build
import androidx.lifecycle.Lifecycle
import org.junit.After
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Android keeps the network from an app that is out of sight, and gives it back a moment after its person is there again. The computer is reached
 * then, and nobody goes on reading that the phone has no network. Here the system is asked to keep it for longer. Run with `sample`. */
internal class NetworkBackTest : Tour() {
    private fun kept(value: Boolean) {
        shell("cmd connectivity set-package-networking-enabled ${!value} ${context.packageName}")
        // It takes the connections that stand with it.
        shell("cmd connectivity set-chain3-enabled $value")
    }

    @After fun given() = kept(false)

    @Test fun theComputerIsReachedAsSoonAsAndroidGivesTheNetworkBack() {
        assumeTrue(Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM)
        begin()
        val scenario = ui.activityRule.scenario
        repeat(3) {
            waitFor("connected before $it", 20_000) { host.online }
            scenario.moveToState(Lifecycle.State.CREATED)
            kept(true)
            waitFor("its connection is gone $it", 40_000) { host.link == null }
            scenario.moveToState(Lifecycle.State.RESUMED)
            waitFor("no network yet $it") { host.phase == Phase.Waiting }
            Thread.sleep(600)
            kept(false)
            waitFor("connected again $it, and not ${host.phase}", 5_000) { host.online }
        }
    }
}
