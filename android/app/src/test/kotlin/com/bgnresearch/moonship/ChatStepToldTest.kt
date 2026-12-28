package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What a computer tells of a step beside its words. */
class ChatStepToldTest {
    @Test fun aSearchIsCountedByItsPlacesElseByItsFiles() {
        assertEquals(Found(17, files = false, more = true), Found.of(JSONObject("""{"found":{"files":4,"hits":17,"more":true}}""")))
        assertEquals(Found(4, files = true, more = false), Found.of(JSONObject("""{"found":{"files":4}}""")))
        assertEquals("nothing found is told, too", 0, Found.of(JSONObject("""{"found":{"files":0,"hits":0}}"""))!!.count)
        assertNull(Found.of(JSONObject("""{"out":"a.kt"}""")))
        assertNull(Found.of(JSONObject("""{"found":{}}""")))
    }

    @Test fun aListSaysWhatChangedInIt() {
        val list = ListStep.of(JSONObject("""{"list":{"done":3,"of":7,"changed":[{"how":"done","text":"Write the parser"},{"how":"later","text":"Try it"},{"how":"next"}],"more":12}}"""))!!
        assertEquals(listOf("done" to "Write the parser", "later" to "Try it"), list.changed)
        assertEquals(listOf(3, 7, 12), listOf(list.done, list.of, list.more))
        assertEquals(R.string.list_done to null, ListStep.word("done") to ListStep.word("later"))
    }
}
