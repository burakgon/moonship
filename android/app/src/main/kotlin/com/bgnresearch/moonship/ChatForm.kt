package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.net.URI
import java.text.DecimalFormatSymbols
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import org.json.JSONArray
import org.json.JSONObject

/** One field of the form that a server of an agent's asks a person to fill in (0.51). One of a kind this app does not know is words. */
internal class FormField(told: JSONObject) {
    enum class Of(val told: String) {
        Text("text"), Number("number"), Whole("whole"), Yes("yes"), One("one"), Many("many"), Date("date"), Time("time"), Email("email"), Address("address");

        /** It is written, on the keyboard. */
        val written get() = this in setOf(Text, Number, Whole, Email, Address)
    }

    val id: String = told.optString("id")
    val name: String = visible(told.optString("name").trim(), breaks = false).ifEmpty { id }
    val about: String? = (told.opt("about") as? String)?.trim()?.ifEmpty { null }?.let { visible(it, breaks = false) }
    val of: Of = Of.entries.firstOrNull { it.told == told.optString("type") } ?: Of.Text
    val needed: Boolean = told.optBoolean("needed")
    /** The least and the most a number may be. */
    val min: Double? = (told.opt("min") as? Number)?.toDouble()
    val max: Double? = (told.opt("max") as? Number)?.toDouble()
    /** How many letters it has, or how many choices, at the least and at the most. */
    val least: Int? = (told.opt("least") as? Number)?.toInt()
    val most: Int? = (told.opt("most") as? Number)?.toInt()
    /** What there is to choose from: each by its id, with its name. */
    val choices: List<Pair<String, String>> = told.optJSONArray("choices").objects().map { it.optString("id") to visible(it.optString("name"), breaks = false).ifEmpty { it.optString("id") } }
    /** What the server put in, as a person sees and changes it. */
    val value: List<String> = when (val value = told.opt("value")) {
        null, JSONObject.NULL -> emptyList()
        is JSONArray -> (0 until value.length()).map { value.optString(it) }
        is Double -> listOf(plain(value))
        else -> listOf(value.toString())
    }.let { given -> if (of == Of.One || of == Of.Many) given.filter { one -> choices.any { it.first == one } } else given }

    private fun plain(value: Double) = if (value % 1.0 == 0.0 && kotlin.math.abs(value) < 1e15) value.toLong().toString() else value.toString()
}

/** The form over a chat's field as far as it is filled in on this phone: what stands in each field is what is sent, and is there to be seen before. [kept]: as it was left as the app
 * ended. */
@Stable
internal class FormFill(val ask: ChatAsk.Form, kept: JSONObject? = null) {
    val fields: List<FormField> = ask.fields
    private val was = kept?.takeIf { it.optString("print") == ask.print }?.optJSONObject("values").lists()
    private val words: Map<String, TextFieldState> = fields.filter { it.of.written }.associate { it.id to TextFieldState((was[it.id] ?: it.value).firstOrNull().orEmpty()) }
    private val picked = mutableStateMapOf<String, List<String>>().apply { for (field in fields) if (!field.of.written) (was[field.id] ?: field.value).let { if (it.isNotEmpty()) put(field.id, it) } }
    /** Send was pressed: from then on each field says what is wrong with it. */
    var tried by mutableStateOf(false)
        private set

    fun words(field: FormField): TextFieldState = words.getValue(field.id)
    fun picked(field: FormField): List<String> = picked[field.id].orEmpty()
    fun pick(field: FormField, value: List<String>) { if (value.isEmpty()) picked.remove(field.id) else picked[field.id] = value }
    /** [choice] is taken along, or left out again. */
    fun tick(field: FormField, choice: String, on: Boolean) = picked(field).let { was -> pick(field, field.choices.map { it.first }.filter { if (it == choice) on else it in was }) }

    private fun given(field: FormField): List<String> = if (field.of.written) listOfNotNull(words(field).text.toString().trim().ifEmpty { null }) else picked(field)

    /** The number in [field], as it is sent. One that the server put there reads as it wrote it. */
    private fun number(field: FormField, one: String): Double? =
        if (one == field.value.firstOrNull()) one.toDoubleOrNull()?.takeIf { it.isFinite() } else number(one, whole = field.of == FormField.Of.Whole)

    /** What is wrong with [field] as it stands; nothing with one that may be left empty and is. */
    fun wrong(field: FormField): Say? {
        val given = given(field)
        // A switch shows how it stands: off is an answer.
        if (given.isEmpty()) return if (field.needed && field.of != FormField.Of.Yes) Say.of(R.string.form_needed) else null
        val one = given.first()
        return when (field.of) {
            FormField.Of.Number, FormField.Of.Whole -> {
                val number = number(field, one)
                val (min, max) = field.min to field.max
                when {
                    number == null -> unclear(one, whole = field.of == FormField.Of.Whole)
                    field.of == FormField.Of.Whole && number % 1.0 != 0.0 -> Say.of(R.string.form_no_whole)
                    min != null && number < min -> Say.of(R.string.form_min, shown(min))
                    max != null && number > max -> Say.of(R.string.form_max, shown(max))
                    else -> null
                }
            }
            FormField.Of.Text -> when {
                field.least != null && one.length < field.least -> Say.some(R.plurals.form_least, field.least)
                field.most != null && one.length > field.most -> Say.some(R.plurals.form_most, field.most)
                else -> null
            }
            FormField.Of.Email -> Say.of(R.string.form_no_email).takeIf { !MAIL.matches(one) }
            FormField.Of.Address -> Say.of(R.string.form_no_address).takeIf { WebAddress.parse(one, typed = false) == null && scheme(one) == null }
            FormField.Of.Many -> when {
                field.least != null && given.size < field.least -> Say.some(R.plurals.form_few, field.least)
                field.most != null && given.size > field.most -> Say.some(R.plurals.form_many, field.most)
                else -> null
            }
            else -> null
        }
    }

    /** Send was pressed: whether all fits. */
    fun ready(): Boolean {
        tried = true
        return fields.all { wrong(it) == null }
    }

    /** What is sent: each field with its value as its kind has it, and none that was left empty. */
    fun form(): JSONObject = JSONObject().apply {
        for (field in fields) {
            val given = given(field)
            val one = given.firstOrNull()
            when (field.of) {
                FormField.Of.Yes -> if (one != null || field.needed) put(field.id, one == "true")
                FormField.Of.Many -> if (given.isNotEmpty() || field.needed) put(field.id, JSONArray(given))
                FormField.Of.Number, FormField.Of.Whole -> one?.let { number(field, it) }?.let { put(field.id, if (it % 1.0 == 0.0 && kotlin.math.abs(it) < 1e15) it.toLong() else it) }
                else -> one?.let { put(field.id, it) }
            }
        }
    }

    /** As it stands, to be kept while the app is away. */
    fun json(): JSONObject = JSONObject().put("print", ask.print).put("values", JSONObject().apply {
        for (field in fields) put(field.id, JSONArray(if (field.of.written) listOf(words(field).text.toString()) else picked(field)))
    })

    companion object {
        /** A day as it is told. */
        fun day(told: String): LocalDate? = try { LocalDate.parse(told) } catch (_: DateTimeParseException) { null }
        /** A day with a time of it as it is told, by this phone's clock; one without a zone is meant as it reads. */
        fun moment(told: String, zone: ZoneId = ZoneId.systemDefault()): ZonedDateTime? =
            try { OffsetDateTime.parse(told).atZoneSameInstant(zone) } catch (_: DateTimeParseException) { try { LocalDateTime.parse(told).atZone(zone) } catch (_: DateTimeParseException) { null } }
        /** As a time is told: with its day, and with the zone of this phone, for whoever asks may be in another. */
        fun told(day: LocalDate, hour: Int, minute: Int, zone: ZoneId = ZoneId.systemDefault()): String = ZonedDateTime.of(day, LocalTime.of(hour, minute), zone).format(DateTimeFormatter.ISO_OFFSET_DATE_TIME)

        private val MAIL = Regex("[^\\s@]+@[^\\s@]+")
        private fun scheme(text: String): String? = try { URI(text).scheme } catch (_: java.net.URISyntaxException) { null }
        /** As it is written anywhere: "2,5" is one too. "1,000" is none: a thousand to one person and a one to another, and nobody would see which of them went. With three digits behind it only the
         * phone's own [decimal] separator is taken for one, and not even that where a [whole] number is asked for. */
        fun number(text: String, whole: Boolean = false, decimal: Char = DecimalFormatSymbols.getInstance().decimalSeparator): Double? = when {
            THOUSAND.matches(text) && (whole || decimal !in text) -> null
            else -> text.replace(',', '.').takeIf { it.count { c -> c == '.' } <= 1 }?.toDoubleOrNull()?.takeIf { it.isFinite() }
        }
        private val THOUSAND = Regex("[+-]?[1-9]\\d{0,2}[.,]\\d{3}")
        /** Its thousands are set apart, or seem to be: before what is less than one. */
        private val THOUSANDS = Regex("([+-]?[1-9]\\d{0,2}(?:[.,'’ \\u00a0\\u202f]\\d{3})+)([.,]\\d+)?")
        /** Why [text] is not taken for a number, and how it is to be written, as this phone writes them. */
        fun unclear(text: String, whole: Boolean, decimal: Char = DecimalFormatSymbols.getInstance().decimalSeparator): Say {
            val (all, part) = THOUSANDS.matchEntire(text)?.destructured ?: return Say.of(R.string.form_no_number)
            val plain = all.filter { it.isDigit() || it == '-' } + part.replaceFirst('.', decimal).replaceFirst(',', decimal)
            return if (whole || !THOUSAND.matches(text)) Say.of(R.string.form_write_as, plain)
                else Say.of(R.string.form_two_ways, plain, text.trimStart('+').replace(',', decimal).replace('.', decimal).trimEnd('0').trimEnd(decimal))
        }
        private fun shown(number: Double) = if (number % 1.0 == 0.0 && kotlin.math.abs(number) < 1e15) number.toLong().toString() else number.toString()
    }
}
