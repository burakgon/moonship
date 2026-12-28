package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import java.time.LocalDate
import java.time.ZoneId
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What a server of the agent's asks: a form with fields of every kind, a yes or no, and a page to open. */
class ChatFormTest {
    @get:Rule val folder = TemporaryFolder()
    private val ISTANBUL = ZoneId.of("Europe/Istanbul")

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    private fun told(item: JSONObject) = toldItem(item, JSONObject().put("phase", "asking").put("asks", JSONArray().put(item.getString("id"))))

    private fun form(vararg fields: String, id: String = "q1") = JSONObject().put("id", id).put("kind", "ask").put("at", id.drop(1).toInt()).put("of", "form").put("state", "open")
        .put("title", "Where should the report go?").put("server", "orbit").put("fields", JSONArray(fields.map(::JSONObject)))
    private fun fill(vararg fields: String, kept: JSONObject? = null) = FormFill(ChatAsk.Form(told(form(*fields))), kept)
    private fun FormFill.told() = form().let { said -> said.keys().asSequence().associateWith { said.get(it) } }
    private fun FormFill.field(id: String) = fields.first { it.id == id }
    private fun FormFill.write(id: String, words: String) = words(field(id)).setTextAndPlaceCursorAtEnd(words)
    private fun FormFill.pick(id: String, vararg value: String) = pick(field(id), value.toList())

    @Test fun eachKindGoesAsWhatItIs() {
        val form = fill("""{"id":"t","name":"Title","type":"text","needed":true}""", """{"id":"n","name":"Share","type":"number"}""", """{"id":"w","name":"Copies","type":"whole"}""",
            """{"id":"y","name":"Tell the team","type":"yes"}""", """{"id":"o","name":"Team","type":"one","choices":[{"id":"a","name":"Core"},{"id":"b","name":"Web"}]}""",
            """{"id":"m","name":"Parts","type":"many","choices":[{"id":"x","name":"Sums"},{"id":"z","name":"Pictures"}]}""", """{"id":"d","name":"Due","type":"date"}""", """{"id":"c","name":"At","type":"time"}""",
            """{"id":"e","name":"To","type":"email"}""", """{"id":"u","name":"Page","type":"address"}""", """{"id":"q","name":"New kind","type":"colour"}""")
        form.write("t", " The first week ")
        form.write("n", "2,5")
        form.write("w", "3")
        form.pick("y", "true")
        form.pick("o", "b")
        form.tick(form.field("m"), "z", true)
        form.tick(form.field("m"), "x", true)
        form.pick("d", "2027-01-04")
        form.pick("c", FormFill.told(LocalDate.of(2027, 1, 4), 9, 30, ISTANBUL))
        form.write("e", "ada@example.com")
        form.write("u", "https://example.com/reports")
        form.write("q", "blue")
        assertTrue(form.ready())
        val sent = form.form()
        assertEquals("The first week", sent.get("t"))
        assertEquals(2.5, sent.get("n"))
        assertEquals(3L, sent.get("w"))
        assertEquals(true, sent.get("y"))
        assertEquals("b", sent.get("o"))
        assertEquals("""["x","z"]""", sent.get("m").toString())
        assertEquals("2027-01-04" to "2027-01-04T09:30:00+03:00", sent.get("d") to sent.get("c"))
        assertEquals("ada@example.com" to "https://example.com/reports", sent.get("e") to sent.get("u"))
        assertEquals("a kind this app does not know is words", "blue", sent.get("q"))
    }

    @Test fun whatTheServerPutInIsSeenAndWhatWasLeftEmptyIsLeftOut() {
        val form = fill("""{"id":"t","name":"Title","type":"text","value":"Weekly"}""", """{"id":"n","name":"Copies","type":"whole","value":2.0}""", """{"id":"o","name":"Team","type":"one","value":"b","choices":[{"id":"a","name":"Core"},{"id":"b","name":"Web"}]}""",
            """{"id":"p","name":"Other","type":"one","value":"gone","choices":[{"id":"a","name":"Core"}]}""", """{"id":"y","name":"Tell","type":"yes","value":false}""", """{"id":"z","name":"Quiet","type":"yes"}""",
            """{"id":"k","name":"Keep","type":"yes","needed":true}""", """{"id":"e","name":"To","type":"email"}""", """{"id":"m","name":"Parts","type":"many","choices":[]}""")
        assertEquals("Weekly" to "2", form.words(form.field("t")).text.toString() to form.words(form.field("n")).text.toString())
        assertTrue(form.ready())
        // A switch that nobody touched is an answer only where one is needed.
        assertEquals(mapOf("t" to "Weekly", "n" to 2L, "o" to "b", "y" to false, "k" to false), form.told())
        form.pick("o")
        form.write("t", "  ")
        assertEquals(mapOf("n" to 2L, "y" to false, "k" to false), form.told())
    }

    @Test fun whatDoesNotFitIsSaidUnderItsField() {
        val form = fill("""{"id":"t","name":"Title","type":"text","needed":true,"least":3,"most":8}""", """{"id":"n","name":"Copies","type":"whole","min":1,"max":5}""", """{"id":"e","name":"To","type":"email"}""",
            """{"id":"u","name":"Page","type":"address"}""", """{"id":"m","name":"Parts","type":"many","least":2,"most":2,"choices":[{"id":"x","name":"X"},{"id":"y","name":"Y"},{"id":"z","name":"Z"}]}""")
        fun wrong(id: String) = form.wrong(form.field(id))
        assertFalse(form.tried)
        assertFalse("nothing is written where it is needed", form.ready())
        assertTrue(form.tried)
        assertEquals(Say.of(R.string.form_needed), wrong("t"))
        assertNull("the others may be left empty", wrong("n") ?: wrong("e") ?: wrong("u") ?: wrong("m"))
        for ((words, says) in listOf("ab" to Say.some(R.plurals.form_least, 3), "far too long" to Say.some(R.plurals.form_most, 8), "right" to null)) { form.write("t", words); assertEquals(words, says, wrong("t")) }
        for ((words, says) in listOf("many" to Say.of(R.string.form_no_number), "1.5" to Say.of(R.string.form_no_whole), "0" to Say.of(R.string.form_min, "1"), "9" to Say.of(R.string.form_max, "5"),
            "1,2,3" to Say.of(R.string.form_no_number), "4" to null)) { form.write("n", words); assertEquals(words, says, wrong("n")) }
        for ((words, says) in listOf("ada" to Say.of(R.string.form_no_email), "ada@" to Say.of(R.string.form_no_email), "ada@orbit" to null)) { form.write("e", words); assertEquals(words, says, wrong("e")) }
        for ((words, says) in listOf("orbit" to Say.of(R.string.form_no_address), "orbit://notes" to null, "http://orbit:8080" to null)) { form.write("u", words); assertEquals(words, says, wrong("u")) }
        form.tick(form.field("m"), "x", true)
        assertEquals(Say.some(R.plurals.form_few, 2), wrong("m"))
        form.pick("m", "x", "y", "z")
        assertEquals(Say.some(R.plurals.form_many, 2), wrong("m"))
        form.tick(form.field("m"), "x", false)
        assertTrue(form.ready())
    }

    /** "1,000" went as 1, and nobody was told. */
    @Test fun aSeparatorOfTheThousandsIsNoDecimalPoint() {
        for (text in listOf("1,000", "10,000", "100,000", "-1,000", "1.500", "12.500")) assertNull(text, FormFill.number(text, whole = true, decimal = '.'))
        assertEquals("as this phone writes a part of one", listOf(1.5, null), listOf("1.500", "1,500").map { FormFill.number(it, decimal = '.') })
        assertEquals(listOf(null, 1.5), listOf("1.500", "1,500").map { FormFill.number(it, decimal = ',') })
        assertEquals("nothing but a part of one", listOf(2.5, 2.5, 0.125, 0.125, 1.25, 1234.567, 1000.0), listOf("2,5", "2.5", "0,125", "0.125", "1,25", "1234,567", "1000").map { FormFill.number(it, decimal = '.') })
        val form = fill("""{"id":"n","name":"Limit","type":"whole"}""", """{"id":"p","name":"Price","type":"number","value":1.125}""")
        for ((text, plain) in listOf("1,000" to "1000", "1.500" to "1500", "1,000,000" to "1000000", "1 000" to "1000")) {
            form.write("n", text)
            assertEquals(text, Say.of(R.string.form_write_as, plain), form.wrong(form.field("n")))
            assertFalse(form.form().has("n"))
        }
        // How it is to be written is said as this phone writes one.
        assertEquals(Say.of(R.string.form_two_ways, "1500", "1.5"), FormFill.unclear("1,500", whole = false, decimal = '.'))
        assertEquals(Say.of(R.string.form_two_ways, "-1500", "-1,5"), FormFill.unclear("-1.500", whole = false, decimal = ','))
        assertEquals(Say.of(R.string.form_two_ways, "1000", "1"), FormFill.unclear("+1,000", whole = false, decimal = '.'))
        assertEquals(Say.of(R.string.form_write_as, "1000,50"), FormFill.unclear("1,000.50", whole = false, decimal = ','))
        assertEquals(Say.of(R.string.form_no_number), FormFill.unclear("many", whole = false, decimal = ','))
        form.write("n", "1000")
        assertTrue(form.ready())
        assertEquals("the server's own number is what it wrote, however this phone writes them", mapOf<String, Any>("n" to 1000L, "p" to 1.125), form.told())
    }

    @Test fun aFormIsKeptAsItWasLeftThroughTheAppsEndAndGoesOnce() = test {
        val fields = arrayOf("""{"id":"t","name":"Title","type":"text","needed":true}""", """{"id":"y","name":"Tell the team","type":"yes"}""")
        val before = phone()
        program.set(form(*fields))
        val card = before.asks.card as ChatAsk.Form
        before.asks.fills = card.item.id
        before.asks.form!!.apply { write("t", "Weekly"); pick("y", "true") }
        before.asks.keep(before.asks.form!!)
        // A message goes as one while it stands there.
        assertNull(before.asks.taking)
        program.lose()
        val phone = phone(before.store)
        val form = phone.asks.form!!
        assertEquals("""{"t":"Weekly","y":true}""", form.form().toString())
        program.refuses["answer"] = "Title is too short."
        phone.asks.fills = "q1"
        phone.asks.send(form)
        phone.asks.send(form)
        settled()
        assertEquals(1, program.did("answer").size)
        assertEquals("Title is too short.", phone.asks.notTaken["q1"])
        assertEquals("it stays open with all of it", "q1", phone.asks.fills)
        program.refuses.clear()
        phone.asks.send(form)
        settled()
        assertEquals("""{"t":"Weekly","y":true}""", program.did("answer").last().getJSONObject("form").toString())
        assertNull(phone.asks.fills)
        assertNull(phone.asks.form)
        assertNull("and nothing of it is kept", phone(phone.store).asks.form)
    }

    @Test fun aFormBehindAnotherCardKeepsWhatWasWritten() = test {
        val phone = phone()
        program.set(JSONObject("""{"id":"q1","kind":"ask","at":1,"of":"allow","title":"Run npm test?","state":"open","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Deny","no":true}]}"""))
        program.set(form("""{"id":"t","name":"Title","type":"text"}""", id = "q2"))
        assertTrue(phone.asks.card is ChatAsk.Allow)
        phone.asks.form!!.write("t", "Weekly")
        program.tellState()
        assertEquals("""{"t":"Weekly"}""", phone.asks.form!!.form().toString())
        program.over("q1", "answered", JSONObject("""{"by":"MacBook","choice":"allow"}"""))
        assertTrue(phone.asks.card is ChatAsk.Form)
        assertEquals("""{"t":"Weekly"}""", phone.asks.form!!.form().toString())
        // Withdrawn by the server, it is gone, and its sheet with it.
        phone.asks.fills = "q2"
        program.over("q2")
        assertNull(phone.asks.form)
        assertNull(phone.asks.fills)
    }

    @Test fun aTimeHasItsDayAndItsZone() {
        // Another's morning is this phone's noon; what the server put in without a zone reads as it was written.
        assertEquals("2027-01-04T12:30+03:00", FormFill.moment("2027-01-04T09:30:00Z", ISTANBUL)?.toOffsetDateTime().toString())
        assertEquals("2027-01-04T09:30+03:00", FormFill.moment("2027-01-04T09:30:00", ISTANBUL)?.toOffsetDateTime().toString())
        assertNull(FormFill.moment("09:30", ISTANBUL))
        assertEquals("2027-01-04T00:05:00Z", FormFill.told(LocalDate.of(2027, 1, 4), 0, 5, ZoneId.of("UTC")))
        // An hour that the clock leaves out in spring is the one after it.
        assertEquals("2027-03-28T03:30:00+02:00", FormFill.told(LocalDate.of(2027, 3, 28), 2, 30, ZoneId.of("Europe/Berlin")))
    }

    @Test fun aYesOrNoAndAPageAreAnsweredWithAWord() = test {
        val phone = phone()
        program.set(form())
        phone.asks.answer(phone.asks.card!!.item, ChatAsk.DECLINE)
        settled()
        assertEquals("decline", program.did("answer").last().getString("choice"))
        program.set(form(id = "q2"))
        phone.asks.send(phone.asks.form!!)
        settled()
        assertEquals("{}", program.did("answer").last().getJSONObject("form").toString())
        fun link(id: String, url: String) = JSONObject().put("id", id).put("kind", "ask").put("at", id.drop(1).toInt()).put("of", "link").put("state", "open").put("title", "Sign in to orbit").put("server", "orbit").put("url", url)
        program.set(link("q3", "https://xn--rbit-4qa.example/authorize?state=1"))
        assertEquals("xn--rbit-4qa.example", (phone.asks.card as ChatAsk.Link).site!!.authority)
        phone.asks.answer(phone.asks.card!!.item, ChatAsk.DONE)
        settled()
        assertEquals("done", program.did("answer").last().getString("choice"))
        // One signs in there, and the app is ended meanwhile: Done is there still, and opening it once more is not asked for.
        program.set(link("q6", "https://orbit.example/authorize"))
        phone.asks.opened = "q6"
        program.lose()
        val again = phone(phone.store)
        assertEquals("q6", again.asks.opened)
        program.over("q6")
        assertNull("gone with its card", again.asks.opened)
        assertNull(again.store["page.ada.9f"])
        // A name that only looks like another shows as what it is; and what is no page of the web cannot be opened.
        assertEquals("xn--rbit-4qa.example", ChatAsk.Link(told(link("q4", "https://örbit.example/"))).site?.authority)
        for (url in listOf("file:///etc/hosts", "javascript:alert(1)", "https://" + "a".repeat(9_000), "")) assertNull(url.take(20), ChatAsk.Link(told(link("q5", url))).site)
    }
}
