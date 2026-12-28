package com.bgnresearch.moonship

/** Keys known by their form, for one that is pasted among a person's words: each service gives its own a beginning and a length. Only a whole word of a form listed here counts,
 * alone on its line or as `NAME=value`: a wrong guess would take words out of a message.
 *
 * The forms, the names that builds publish and what looks random are T3 Code's (`packages/client-runtime/src/secretRequest.ts`), under the MIT License: see LICENSE-T3CODE. */
internal object KeyForms {
    /** Fewer letters than these are no key of any form here. */
    const val LEAST = 32
    private const val MOST = 512
    private const val NAME_MAX = 64

    /** A key that was found, by its own `NAME=` or by its form. It says which it is, and never the key. */
    class Found(val name: String, val value: String) { override fun toString() = "Found($name, ${value.length} letters)" }

    private enum class Looks { Random, Letters, Any }
    /** [body] has in its first group what follows the beginning, without an end that every key of the service has. */
    private class Form(val name: String, body: String, val looks: Looks = Looks.Random) { val whole = Regex(body) }

    private const val WIDE = "[A-Za-z0-9_-]"
    private const val WORD = "[A-Za-z0-9]"
    private val forms = listOf(
        Form("OPENROUTER_API_KEY", "sk-or-v1-([0-9a-f]{64})", Looks.Any),
        Form("ANTHROPIC_API_KEY", "sk-ant-(?:api03|admin01)-($WIDE{93})AA"),
        Form("CLAUDE_CODE_OAUTH_TOKEN", "sk-ant-oat01-($WIDE{80,120})"),
        Form("OPENAI_API_KEY", "sk-(?:proj|svcacct|admin)-((?:$WIDE{74}|$WIDE{58})T3BlbkFJ(?:$WIDE{74}|$WIDE{58}))"),
        Form("OPENAI_API_KEY", "sk-($WORD{20}T3BlbkFJ$WORD{20})"),
        Form("GITHUB_TOKEN", "gh[pousr]_($WORD{36})"),
        Form("GITHUB_TOKEN", "github_pat_($WORD{22}_$WORD{59})"),
        Form("GOOGLE_API_KEY", "AIza($WIDE{35})"),
        Form("GROQ_API_KEY", "gsk_($WORD{52})"),
        Form("XAI_API_KEY", "xai-($WORD{80})"),
        Form("HF_TOKEN", "hf_([A-Za-z]{34})", Looks.Letters),
        Form("PERPLEXITY_API_KEY", "pplx-($WORD{48})"),
        Form("REPLICATE_API_TOKEN", "r8_($WORD{37})"),
        Form("STRIPE_SECRET_KEY", "[sr]k_(?:live|test)_($WORD{24,247})"),
        Form("NPM_TOKEN", "npm_($WORD{36})"),
        Form("LINEAR_API_KEY", "lin_api_($WORD{40})"),
        Form("SENDGRID_API_KEY", "SG\\.($WIDE{22}\\.$WIDE{43})"),
        Form("SLACK_TOKEN", "xox[bp]-([0-9]{6,}-[0-9]{6,}-(?:[0-9]{6,}-)?$WORD{24,64})", Looks.Any),
    )

    /** What builds put into the pages they make: the value of such a name is one its owner publishes anyway. */
    private val published = listOf("NEXT_PUBLIC_", "NUXT_PUBLIC_", "EXPO_PUBLIC_", "PUBLIC_", "VITE_", "REACT_APP_", "VUE_APP_", "GATSBY_", "STORYBOOK_")

    /** `NAME=value` as a shell reads it, with `export`, quotes and what is said behind a `#`. */
    private val assigned = Regex("(?:export[ \\t]+)?([A-Za-z_][A-Za-z0-9_]{0,${NAME_MAX - 1}})[ \\t]*=[ \\t]*(?:\"([^\\s\"'#]+)\"|'([^\\s\"'#]+)'|([^\\s\"'#]+))[ \\t]*(?:#.*)?")

    /** A random text has small letters, two capitals side by side and a digit somewhere; a name in camel case and a slug of words almost never do. */
    private fun random(text: String, digits: Boolean) = text.any { it in 'a'..'z' } && text.zipWithNext().any { (one, two) -> one in 'A'..'Z' && two in 'A'..'Z' } && (!digits || text.any { it in '0'..'9' })

    private fun formOf(value: String): String? {
        val (form, body) = forms.firstNotNullOfOrNull { form -> form.whole.matchEntire(value)?.let { form to it.groupValues[1] } } ?: return null
        return form.name.takeIf { form.looks == Looks.Any || random(body, form.looks == Looks.Random) }
    }

    /** The key that [line] is, where that is all it says. */
    fun key(line: String): Found? {
        val said = line.trim()
        if (said.isEmpty() || said.length > MOST) return null
        val given = assigned.matchEntire(said)
        val name = given?.groupValues?.get(1)
        if (name != null && published.any { name.uppercase(java.util.Locale.ROOT).startsWith(it) }) return null
        val value = given?.groupValues?.drop(2)?.first { it.isNotEmpty() } ?: said
        return formOf(value)?.let { Found(name ?: it, value) }
    }
}
