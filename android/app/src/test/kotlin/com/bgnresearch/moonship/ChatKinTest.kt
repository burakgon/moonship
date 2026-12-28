package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatKin
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChatKinTest {
    @Test fun aConversationThatBeganHereIsReadAsTheComputerTellsIt() {
        val kin = ChatKin.of(JSONObject("""{"chat":"c-2","as":"side","agent":"claude","name":" Why the tide table? ","terminal":7,"when":12}"""))!!
        assertEquals(ChatKin.Way.Side, kin.way)
        assertEquals("Why the tide table?", kin.name)
        assertEquals(7, kin.terminal)
        assertEquals(false, kin.ended)
        assertNull(ChatKin.of(JSONObject("""{"chat":"c-2","as":"twin","agent":"claude"}""")))
        assertNull(ChatKin.of(JSONObject("""{"as":"side","agent":"claude"}""")))
        assertNull(ChatKin.of(JSONObject("""{"chat":"c-2","as":"fork","agent":"claude","terminal":0}"""))!!.terminal)
    }
}
