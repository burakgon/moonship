package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChatGoingTest {
    @Test fun aChatTellsItsGoalItsServersAndHowOftenItTries() {
        val state = ChatState(JSONObject("""{"goal":{"text":"All tests pass","why":"Two fail."},"cold":{"tokens":240000,"first":true},
            "servers":[{"port":5173,"name":"vite","by":"left"},{"port":0},{"port":8080,"url":"http://localhost:8080"}],"goOn":{"at":9,"try":2,"tries":3}}"""))
        assertEquals("Two fail.", state.goal?.why)
        assertEquals(false, state.goal?.met)
        assertEquals(true, state.cold?.first)
        assertEquals(listOf(5173, 8080), state.servers.map { it.port })
        assertEquals("http://localhost:5173", state.servers[0].url)
        assertEquals(true, state.servers[0].left)
        assertEquals(2 to 3, state.tries)
        val none = ChatState(JSONObject("""{"goal":{"text":""},"cold":{},"goOn":{"at":9}}"""))
        assertNull(none.goal)
        assertNull(none.cold)
        assertNull(none.tries)
    }
}
