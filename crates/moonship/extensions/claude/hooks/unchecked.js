// A deletion Claude Code cannot check, such as `rm -rf "$DIR"/*`. In Full
// Access and in Auto it still asks the person about one, and says no by itself
// after two minutes without an answer. Where Moonship's settings have it
// refused, Claude is told so at once, in words that let it go on with the
// rest. What a rule, a hook or a mod of the person's own asks about is asked
// as before, and so is everything where Claude asks before it runs a command.
// Nothing is ever allowed here.
export function unchecked(on) {
    on("tool.check", { tool: /^(Bash|Monitor)$/ }, async ($, e, next) => {
        const verdict = await next(e);
        const { decision, reason, rule, hook, plugin, setting } = verdict;
        if (decision !== "ask" || rule || hook || plugin || setting || e.op || !/\bdangerous\b|shell -c script/i.test(reason ?? "")) return verdict;
        const words = await refused($, reason).catch(() => "");
        return words ? { decision: "deny", reason: words } : verdict;
    });
}

// What Claude is told, or nothing where the person is asked.
async function refused($, reason) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    const mode = (await $.state.get({ plugin: "engine", key: "mode" })).value;
    if (!moonship || (mode !== "bypassPermissions" && mode !== "auto")) return "";
    const said = await $.process.run([moonship, "hook", "unchecked", mode, reason], { timeoutMs: 4000 });
    return said.exitCode === 0 ? said.stdout.trim() : "";
}
