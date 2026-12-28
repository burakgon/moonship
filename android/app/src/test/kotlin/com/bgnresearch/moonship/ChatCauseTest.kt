package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** Why a command failed is found in what it printed. The cases are the window's (app/talk/cause.rs): both read the same. */
class ChatCauseTest {
    private fun shown(out: String): List<String> = out.removeSuffix("\n").split('\n').let { lines -> causeOf(lines)?.let(lines::slice) ?: emptyList() }

    @Test fun aFailedTestIsToldWithItsNameAndWhatWasFound() {
        var out: String
        // Vitest.
        out = " RUN  v3.2.4 /orbit\n\n ✓ src/list.test.ts (12 tests) 31ms\n\n⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯\n\n FAIL  src/search.test.ts > finds a city by its second name\nAssertionError: expected 'Van' to be 'Muş' // Object.is equality\n\n- Expected\n+ Received\n\n- Muş\n+ Van\n\n ❯ src/search.test.ts:18:24\n\n Test Files  1 failed | 1 passed (2)\n      Tests  1 failed | 47 passed (48)\n"
        assertEquals(listOf(" FAIL  src/search.test.ts > finds a city by its second name", "AssertionError: expected 'Van' to be 'Muş' // Object.is equality", "", "- Expected", "+ Received", "", "- Muş", "+ Van"), shown(out))
        // Cargo.
        out = "running 2 tests\ntest list::sorts ... ok\ntest search::finds ... FAILED\n\nfailures:\n\n---- search::finds stdout ----\n\nthread 'search::finds' (41) panicked at src/search.rs:41:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n\nfailures:\n    search::finds\n\ntest result: FAILED. 1 passed; 1 failed\n\nerror: test failed, to rerun pass `--lib`\n"
        assertEquals(listOf("---- search::finds stdout ----", "", "thread 'search::finds' (41) panicked at src/search.rs:41:9:", "assertion `left == right` failed", "  left: 1", " right: 2"), shown(out))
        // Pytest.
        out = "=== FAILURES ===\n___ test_parse ___\n\n    def test_parse():\n        text = read()\n>       assert parse(text) == 1\nE       assert 2 == 1\nE        +  where 2 = parse('a')\n\ntests/test_parse.py:5: AssertionError\n=== short test summary info ===\n"
        assertEquals(listOf(">       assert parse(text) == 1", "E       assert 2 == 1", "E        +  where 2 = parse('a')", "", "tests/test_parse.py:5: AssertionError"), shown(out))
        // Go, Jest.
        assertEquals(listOf("    retry_test.go:12: got 3, want 2"), shown("=== RUN   TestRetry\n    retry_test.go:12: got 3, want 2\n--- FAIL: TestRetry (0.00s)\nFAIL\n"))
        assertEquals("  ● search › finds", shown("  ● Console\n\n    console.log\n      hi\n\n  ● search › finds\n\n    expect(received).toBe(expected)\n\n    Expected: 2\n    Received: 1\n")[0])
    }

    @Test fun aBuildOrAScriptThatFailedTellsItsFirstError() {
        var out: String
        out = "   Compiling orbit v0.1.0\nwarning: unused variable: `a`\n\nerror[E0425]: cannot find value `cty` in this scope\n  --> src/search.rs:12:9\n   |\n12 |         cty\n   |         ^^^ help: a local variable with a similar name exists: `city`\n\nerror[E0308]: mismatched types\n  --> src/list.rs:3:5\n\nerror: could not compile `orbit` (lib) due to 2 previous errors\n"
        assertEquals(listOf("error[E0425]: cannot find value `cty` in this scope", "  --> src/search.rs:12:9", "   |", "12 |         cty", "   |         ^^^ help: a local variable with a similar name exists: `city`"), shown(out))
        out = "> orbit@1.0.0 build\n> tsc\n\nsrc/a.ts(3,5): error TS2322: Type 'string' is not assignable to type 'number'.\nsrc/b.ts(9,1): error TS1005: ';' expected.\nnpm error code 2\n"
        assertEquals(listOf("src/a.ts(3,5): error TS2322: Type 'string' is not assignable to type 'number'."), shown(out))
        out = "/orbit/run.js:3\n    throw new Error(\"no city\");\n    ^\n\nError: no city\n    at Object.<anonymous> (/orbit/run.js:3:9)\n    at Module._compile (node:internal/modules/cjs/loader:1554:14)\n\nNode.js v24.1.0\n"
        assertEquals(listOf("/orbit/run.js:3", "    throw new Error(\"no city\");", "    ^", "", "Error: no city"), shown(out))
        out = "Traceback (most recent call last):\n  File \"/orbit/run.py\", line 10, in <module>\n    main()\n  File \"/orbit/run.py\", line 5, in main\n    return 1 / 0\n           ~~^~~\nZeroDivisionError: division by zero\n"
        assertEquals(listOf("  File \"/orbit/run.py\", line 5, in main", "    return 1 / 0", "           ~~^~~", "ZeroDivisionError: division by zero"), shown(out))
        out = "\n/orbit/src/a.js\n  3:5  warning  Unexpected console statement  no-console\n  9:7  error    'city' is not defined         no-undef\n\n✖ 2 problems (1 error, 1 warning)\n"
        assertEquals(listOf("/orbit/src/a.js", "  3:5  warning  Unexpected console statement  no-console", "  9:7  error    'city' is not defined         no-undef"), shown(out))
        assertEquals(listOf("src/main.c:3:5: error: expected ';' before '}' token", "    3 | }", "make: *** [main.o] Error 1"), shown("src/main.c:3:5: error: expected ';' before '}' token\n    3 | }\nmake: *** [main.o] Error 1\n"))
        assertEquals(listOf("fatal: couldn't find remote ref orbit"), shown("fetching\nfatal: couldn't find remote ref orbit\n"))
        assertEquals(listOf("bash: line 1: jqq: command not found"), shown("bash: line 1: jqq: command not found\n"))
    }

    @Test fun whatTellsNothingOfItIsNotTakenForTheReason() {
        for (out in listOf("", "0 errors, 3 warnings\n", "test a_parse_error_is_told ... ok\ntest result: ok. 1 passed\n", "error: test failed, to rerun pass `--lib`\n", "make: *** [all] Error 1\n", "npm ERR! code 1\n", "checking errors: none\n", "a: b\n10:20 done\n")) assertEquals(out, emptyList<String>(), shown(out))
    }
}
