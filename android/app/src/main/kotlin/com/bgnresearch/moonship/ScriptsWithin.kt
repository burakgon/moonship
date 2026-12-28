package com.bgnresearch.moonship

// The scripts that stand in a command itself: what a program reads between two words, `python3 - <<'PY'`, and what stands in quotes behind its option, `node -e '…'`.

/** A script in the letters [from] … [to] of a command, whose language has files that end so. */
internal data class ScriptWithin(val from: Int, val to: Int, val ending: String)

internal object ScriptsWithin {
    private val HERE = Regex("<<-?[ \\t]*(['\"]?)([A-Za-z_]\\w*)\\1[^\\n]*\\n")
    private val INLINE = Regex("(?<![\\w./-])(?:[\\w./~-]*/)?(python[\\d.]*|node|bun|deno|ruby|perl|osascript|psql|mysql|sqlite3|bash|zsh|sh)((?:[ \\t]+(?!-(?:c|e|lc|pe)\\b)[\\w./:=@-]+)*?)[ \\t]+(-c|-e|-lc|-pe|--eval|--command|eval)[ \\t]+(['\"])")
    private val INTO = Regex("(?:>>?|\\btee(?:[ \\t]+-a)?)[ \\t]*['\"]?([^\\s'\"<>|;&]+)")
    private val PROGRAM = Regex("(?:^|[;|&(]|&&)[ \\t]*(?:[A-Z_]+=\\S*[ \\t]+|sudo[ \\t]+|env[ \\t]+)*(\\S+)")

    private fun ofProgram(word: String): String? = word.substringAfterLast('/').let { name ->
        when {
            name.startsWith("python") -> "py"
            name in setOf("node") -> "js"
            name == "bun" || name == "deno" -> "ts"
            name == "ruby" -> "rb"
            name == "perl" -> "pl"
            name in setOf("psql", "mysql", "sqlite3", "duckdb") -> "sql"
            name in setOf("sh", "bash", "zsh") -> "sh"
            else -> null
        }
    }

    /** What the word that ends the lines names, as in `<<'SQL'`. */
    private fun ofWord(word: String): String? = when (word.lowercase()) {
        "py", "python" -> "py"
        "js", "javascript" -> "js"
        "ts", "typescript" -> "ts"
        "sql" -> "sql"
        "json" -> "json"
        "yaml", "yml" -> "yaml"
        "toml" -> "toml"
        "sh", "bash", "shell" -> "sh"
        "rb", "ruby" -> "rb"
        "html" -> "html"
        "css" -> "css"
        "xml" -> "xml"
        "md", "markdown" -> "md"
        else -> null
    }

    /** All in [command], in their order and none in another. */
    fun of(command: String): List<ScriptWithin> {
        if ("<<" !in command && '\'' !in command && '"' !in command) return emptyList()
        val found = ArrayList<ScriptWithin>()
        var at = 0
        while (at < command.length) {
            val here = HERE.find(command, at)
            val inline = INLINE.find(command, at)
            val next = listOfNotNull(here, inline).minByOrNull { it.range.first } ?: break
            val from = next.range.last + 1
            if (next === here) {
                val until = here.groupValues[2]
                val ends = Regex("^\\t*${Regex.escape(until)}$", RegexOption.MULTILINE).find(command, from)
                val to = ends?.range?.first?.minus(1) ?: command.length
                val head = command.substring(command.lastIndexOf('\n', here.range.first) + 1, from - 1)
                val before = head.substringBefore("<<")
                val ending = PROGRAM.findAll(before).lastOrNull()?.groupValues?.get(1)?.let(::ofProgram)
                    ?: INTO.find(head.replace("<<", "  "))?.groupValues?.get(1)?.substringAfterLast('/')?.substringAfterLast('.', "")?.lowercase()?.ifEmpty { null } ?: ofWord(until)
                if (ending != null && to > from) found += ScriptWithin(from, to, ending)
                at = ends?.range?.last?.plus(1) ?: command.length
            } else {
                val quote = command[from - 1]
                var to = from
                while (to < command.length && command[to] != quote) to += if (quote == '"' && command[to] == '\\') 2 else 1
                if (to >= command.length) { at = from; continue }
                val ending = ofProgram(inline!!.groupValues[1])
                if (ending != null && to > from) found += ScriptWithin(from, to, ending)
                at = to + 1
            }
        }
        return found
    }

    /** The colours of a [command]: those of the shell, and in each script those of its own language. */
    fun tokens(command: String): List<CodeToken> {
        val shell = ProjectSyntax.tokens("x.sh", command)
        val scripts = of(command)
        if (scripts.isEmpty()) return shell
        val outside = shell.flatMap { token ->
            // The quotes round a script keep the colour that they have.
            var parts = listOf(token)
            for (one in scripts) parts = parts.flatMap { part ->
                if (part.end <= one.from || part.start >= one.to) listOf(part)
                else listOf(part.copy(end = one.from), part.copy(start = one.to)).filter { it.start < it.end }
            }
            parts
        }
        return outside + scripts.flatMap { one -> ProjectSyntax.tokens("x." + one.ending, command.substring(one.from, one.to)).map { it.copy(start = it.start + one.from, end = it.end + one.from) } }
    }
}
