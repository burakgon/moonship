package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

/** Which pasted lines are keys and which are not. T3 Code's cases (`packages/client-runtime/src/secretRequest.test.ts`), under the MIT License (see LICENSE-T3CODE), and some more.
 * No key here is one: each is made of a row of letters that goes round. */
class KeyFormsTest {
    private fun hex(n: Int) = "0123456789abcdef".repeat(8).take(n)
    private fun base62(n: Int) = "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA".repeat(9).take(n)
    private fun name(line: String) = KeyForms.key(line)?.name

    @Test fun eachFormIsKnownByItsWholeLength() {
        fun openai(a: Int, b: Int) = base62(a) + "T3BlbkFJ" + base62(b)
        for ((begins, rest, name) in listOf(Triple("sk-or-v1-", hex(64), "OPENROUTER_API_KEY"), Triple("sk-ant-api03-", base62(93) + "AA", "ANTHROPIC_API_KEY"), Triple("sk-proj-", openai(74, 74), "OPENAI_API_KEY"),
            Triple("sk-svcacct-", openai(74, 58), "OPENAI_API_KEY"), Triple("sk-", openai(20, 20), "OPENAI_API_KEY"), Triple("ghp_", base62(36), "GITHUB_TOKEN"),
            Triple("github_pat_", base62(22) + "_" + base62(59), "GITHUB_TOKEN"), Triple("AIza", base62(35), "GOOGLE_API_KEY"), Triple("gsk_", base62(52), "GROQ_API_KEY"), Triple("xai-", base62(80), "XAI_API_KEY"),
            Triple("hf_", "aBCdefGH".repeat(5).take(34), "HF_TOKEN"), Triple("pplx-", base62(48), "PERPLEXITY_API_KEY"), Triple("r8_", base62(37), "REPLICATE_API_TOKEN"), Triple("npm_", base62(36), "NPM_TOKEN"),
            Triple("lin_api_", base62(40), "LINEAR_API_KEY"), Triple("SG.", base62(22) + "." + base62(43), "SENDGRID_API_KEY"))) {
            val whole = begins + rest
            assertEquals(begins, name, name(whole))
            assertNull("$begins without its last", name(whole.dropLast(1)))
            assertNull("$begins and one more", name(whole + "b"))
        }
        assertEquals("STRIPE_SECRET_KEY", name("sk_live_" + base62(24)))
        assertEquals("SLACK_TOKEN", name("xoxb-123456-123456-" + base62(24)))
        assertEquals("the shortest of all is long enough to be looked at", KeyForms.LEAST, ("sk_live_" + base62(24)).length)
    }

    @Test fun aLineThatGivesANameIsReadAsAShellDoes() {
        val key = "npm_" + base62(36)
        for (line in listOf("export TOKEN=$key", "  export\tTOKEN = '$key'  # of the robot", "TOKEN=$key#not said", "TOKEN=\"$key\"", "TOKEN=$key\n"))
            KeyForms.key(line).let { assertEquals(line, "TOKEN" to key, it?.name to it?.value) }
        assertEquals("export", name("export=$key"))
        for (line in listOf("TOKEN=\"$key'", "TOKEN=\"$key", "TOKEN=$key more", "9TOKEN=$key", "MY-TOKEN=$key", "A".repeat(65) + "=" + key)) assertNull(line, name(line))
        for (published in listOf("NEXT_PUBLIC_KEY", "VITE_KEY", "EXPO_PUBLIC_KEY", "vite_a")) assertNull(published, name("$published=$key"))
        assertFalse("nothing that is written down of it says it", key in KeyForms.key(key).toString())
    }

    @Test fun whatIsNoKeyStaysWords() {
        for (text in listOf("a7f3c9e1b2d4f6a8c0e2b4d6f8a0c2e4b6d8f0a2", "3f2b8c1e-9d4a-4b7e-8f6c-2a1d0e9b7c5f", "https://openrouter.ai/keys", "Here is my key: sk-or-v1-" + hex(64), "sk-or-v1-${hex(64)} sk-or-v1-${hex(64)}",
            "const key = process.env.OPENROUTER_API_KEY;", "sk-proj-this-is-the-name-of-a-very-long-project-slug", "sk_test_RunIntegrationSuiteV2Final", "ghp_" + "a".repeat(36), "API_KEY=" + hex(40), base62(48), "",
            "npm_${base62(36)}\nnpm_${base62(36)}", "npm_${base62(36)}${" ".repeat(500)}#")) assertNull(text, name(text))
    }
}
