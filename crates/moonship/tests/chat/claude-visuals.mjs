// A stand-in for Claude Code around what Moonship's mod does for a page an
// agent draws into its answer (extensions/claude/hooks/visuals.js). `node
// claude-visuals.mjs FOLDER PAGES`: tries it as Claude Code would, with the
// lines of `tests/markdown/pages.json`, and ends with what is not so.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const [, , folder, pages] = process.argv;
const at = (file) => pathToFileURL(join(folder, file)).href;
const { visuals, named, told } = await import(at("hooks/visuals.js"));
const { lines, answers } = JSON.parse(readFileSync(pages, "utf8"));

// The line, as every client of Moonship reads it.
for (const { line, page } of lines) assert.deepEqual(named(line), page, JSON.stringify(line));
for (const { name, md, told: export_ } of answers) {
    const shown = told(md).replaceAll(/\\\[Page in the chat: (.*?)\\\]/g, "[Page: $1]").replaceAll(/\\(?=[^\n])/g, "");
    assert.equal(shown, export_.replaceAll(/(?<=\])\r/g, ""), name);
}
assert.equal(told('::moonship-visual{file="a.html" title="The *north* [one] <b>"}'), "\\[Page in the chat: The \\*north\\* \\[one\\] \\<b\\>\\]");

const hooks = new Map();
visuals((event, matcher, hook) => hooks.set(event, { matcher, hook }));
assert.deepEqual([...hooks.keys()], ["skill.prompt", "tool.check", "ui.render"]);
// Another mod has the same whole module's names: both files are one.
const module = await import(at("hooks/register.js"));
const all = [];
module.register((event, ...rest) => all.push([event, rest.length]));
assert.deepEqual(all.slice(-3), [["skill.prompt", 2], ["tool.check", 2], ["ui.render", 2]]);

const PLACE = "/state/visuals/claude-one";
let mode, moonship, ran, place, answersState;
function fresh() {
    [mode, moonship, ran, place, answersState] = ["default", "/opt/moonship", [], PLACE, true];
}
fresh();
const $ = {
    env: { get: async (name) => (name === "MOONSHIP_EXE" ? moonship : undefined) },
    session: { id: async () => "one" },
    state: {
        get: async ({ plugin, key }) => {
            if (!answersState || plugin !== "engine" || key !== "mode") throw new Error("not here");
            return { value: mode, version: 1 };
        },
    },
    process: {
        run: async (argv, { timeoutMs }) => {
            assert.ok(timeoutMs <= 5000);
            ran.push(argv);
            if (place === undefined) throw new Error("it could not be started");
            const [, , , , , file] = argv;
            const takes = place && (!file || (file.startsWith(`${place}/`) && !file.slice(place.length + 1).includes("/")));
            return { exitCode: takes ? 0 : 1, stdout: takes ? `${place}\n` : "", stderr: "" };
        },
    },
};

// The skill's words name the folder of this conversation.
const skill = async (text = "Save it in `MOONSHIP_VISUALS`. MOONSHIP_VISUALS it is.") => {
    const { matcher, hook } = hooks.get("skill.prompt");
    assert.deepEqual(matcher, { skill: "moonship:visuals" });
    return (await hook($, { skill: "moonship:visuals", text }, async (e) => ({ text: e.text }))).text;
};
assert.equal(await skill(), `Save it in \`${PLACE}\`. ${PLACE} it is.`);
assert.deepEqual(ran, [["/opt/moonship", "hook", "visuals", "claude", "one"]]);
// Its own words name it, and only there.
const words = readFileSync(join(folder, "skills/visuals/SKILL.md"), "utf8");
assert.match(words, /^---\nname: visuals\n/);
assert.ok(words.includes("`MOONSHIP_VISUALS`") && !(await skill(words)).includes("MOONSHIP_VISUALS"));
// The line it teaches is one.
assert.equal(words.split("\n").filter((line) => named(line)).length, 1);
// Without a folder, a Moonship or a way to ask, there is no page and no error.
for (const without of [() => (place = ""), () => (place = undefined), () => (moonship = undefined)]) {
    fresh();
    without();
    assert.match(await skill(), /^No page can be drawn .* say in words/);
}
fresh();
mode = "plan";
assert.match(await skill(), /^No page can be drawn in plan mode/);
fresh();
answersState = false;
assert.match(await skill(), new RegExp(PLACE));

// A file directly in it asks nobody.
const check = async (tool, file_path, verdict = { decision: "ask", reason: "asks" }) => {
    const { matcher, hook } = hooks.get("tool.check");
    assert.ok(matcher.tool.test(tool) || tool === "Bash");
    const got = await hook($, { tool, input: { file_path } }, async () => verdict);
    return got === verdict ? "as it was" : /^The folder .* is (\S+) now/.exec(got.reason)?.[1] ?? got.decision;
};
fresh();
for (const tool of ["Write", "Edit", "Read"]) assert.equal(await check(tool, `${PLACE}/a.html`), "allow", tool);
assert.ok(!hooks.get("tool.check").matcher.tool.test("Bash") && !hooks.get("tool.check").matcher.tool.test("NotebookEdit"));
for (const file of [`${PLACE}/below/a.html`, "/home/ada/notes/a.html", undefined, 7]) assert.equal(await check("Write", file), "as it was", String(file));
// Gone on with as a copy, it still says where the conversation it was has
// its pages: it is told where its own are, and nobody is asked.
const BEFORE = "/state/visuals/claude-two/a.html";
assert.deepEqual([await check("Write", BEFORE), await check("Edit", BEFORE), await check("Read", BEFORE)], [PLACE, PLACE, "as it was"]);
for (const file of ["/state/visuals/claude-two/below/a.html", "/other/visuals/claude-two/a.html", "/state/visuals/a.html"]) assert.equal(await check("Write", file), "as it was", file);
// Nobody is asked about files that are plainly elsewhere.
ran = [];
await check("Write", "/home/ada/notes/a.html");
assert.deepEqual(ran, []);
// What was settled stays so, and what the person's own rules, hooks and
// mods ask about is asked.
for (const verdict of [{ decision: "allow" }, { decision: "deny" }, { decision: "ask", rule: "Write" }, { decision: "ask", hook: "PreToolUse" }, { decision: "ask", plugin: "theirs" }, { decision: "ask", setting: "permissions.x" }]) assert.equal(await check("Write", `${PLACE}/a.html`, verdict), "as it was", JSON.stringify(verdict));
for (const without of [() => (place = ""), () => (place = undefined), () => (moonship = undefined)]) {
    fresh();
    without();
    assert.deepEqual([await check("Write", `${PLACE}/a.html`), await check("Write", BEFORE)], ["as it was", "as it was"]);
}
// In plan mode nothing is written, and nobody is asked about a page.
fresh();
mode = "plan";
assert.deepEqual([await check("Write", `${PLACE}/a.html`), await check("Edit", `${PLACE}/a.html`), await check("Read", `${PLACE}/a.html`), await check("Write", "/home/ada/a.html"), await check("Write", BEFORE)], ["deny", "deny", "allow", "as it was", "deny"]);

// In the Terminal the line says where the page is; the rest goes on as it came.
const drawn = async (props) => {
    const { matcher, hook } = hooks.get("ui.render");
    assert.deepEqual(matcher, { component: "AssistantMessage" });
    return hook($, { component: "AssistantMessage", props }, async (e) => e.props);
};
const props = { text: "Words.", isFirstOfReply: true, isSummary: true, onScreen: null };
assert.equal(await drawn(props), props);
// One that says no words goes on as it came too.
for (const none of [{ isSummary: true }, { text: null }, { text: ["Words."] }, undefined]) assert.equal(await drawn(none), none);
assert.deepEqual(await drawn({ ...props, text: 'Here:\n\n::moonship-visual{file="a.html" title="Latency"}' }), { ...props, text: "Here:\n\n\\[Page in the chat: Latency\\]" });
console.log("all as it should be");
