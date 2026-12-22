package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

/** Stop ends the turn it was pressed in, over a lost line too, and never the one after it. */
class ChatStopTest {
    @Test fun aStopThatWasLostWithTheLineIsForThatTurnAlone() = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        val scope = CoroutineScope(coroutineContext + job)
        val program = ChatProgram(scope, "stop")
        val line = ChatLine(1, "test", "Ada's phone")
        val stops = ChatStop(line, scope)
        line.onChange = { if (it.ready) stops.ready() }
        line.onEnd = { stops.lost() }
        suspend fun pressedInATunnel() {
            program.slow = true
            stops.stop()
            delay(SOON)
            program.lose()
            program.slow = false
            delay(SOON)
        }
        program.began = 100
        program.connect(line)
        delay(SOON)
        pressedInATunnel()
        assertEquals(0, program.did("stop").size)
        program.connect(line)
        delay(SOON)
        assertEquals(1, program.did("stop").size)
        // The next turn ends by itself in the tunnel, and another one runs when the line is there again.
        program.phase = "working"
        program.began = 200
        program.tellState()
        delay(SOON)
        pressedInATunnel()
        program.began = 300
        program.connect(line)
        delay(SOON)
        assertEquals("nobody stopped that one", 1, program.did("stop").size)
        stops.stop()
        delay(SOON)
        assertEquals(2, program.did("stop").size)
        job.cancelChildren()
        job.complete()
    }

    private companion object {
        const val SOON = 30L
    }
}
