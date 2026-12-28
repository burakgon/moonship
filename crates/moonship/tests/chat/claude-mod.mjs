// A stand-in for Claude Code around Moonship's mod for it
// (extensions/claude): what Claude Code 2.1.357 gives a mod, as far as that
// one uses it, and nothing of Claude Code itself. `node claude-mod.mjs
// FOLDER`: told what the person and Claude Code do as JSON lines on its
// input, it says what the mod does of itself, and what came of each.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const [, , folder] = process.argv;
const print = (what) => process.stdout.write(`${JSON.stringify(what)}\n`);
const hooks = new Map();
const matches = (matcher, e) => Object.entries(matcher).every(([name, is]) => (is instanceof RegExp ? is.test(e[name]) : [is].flat().includes(e[name])));
// What Claude Code does `beneath`, with every hook of that event around it
// that this one matches, and what it gives them with `next`.
const around = (name, e, beneath, more = {}) => {
    const all = (hooks.get(name) ?? []).filter(({ matcher }) => matches(matcher, e));
    const from = (at) => Object.assign((e) => (at < all.length ? all[at].hook($, e, from(at + 1)) : beneath(e)), more);
    return from(0)(e);
};
const { modules } = JSON.parse(readFileSync(join(folder, "hooks/hooks.json"), "utf8"));
for (const module of modules) {
    // Claude Code refuses a module that puts what it is given into an object,
    // whole and without a word in the Terminal.
    if (/\{\s*\$\s*[,}]|,\s*\$\s*\}/.test(readFileSync(join(folder, "hooks", module), "utf8"))) throw new Error("$ itself is put in an object");
    const { register } = await import(pathToFileURL(join(folder, "hooks", module)).href);
    register((name, ...more) => {
        const hook = more.pop();
        hooks.set(name, [...(hooks.get(name) ?? []), { matcher: more[0] ?? {}, hook }]);
    });
}

// `turn`: how long one runs still, in milliseconds. `dialog`: a list or a
// question is open. `heavy`: how long a compaction takes.
// `opens`: how long the program takes to begin. `behind`: what goes on in
// the background, by Claude's names, and `forbids` why none of it is ended.
const now = { session: "one", folder: "/w/orbit", turn: 0, dialog: false, skip: undefined, heavy: 0, tokens: undefined, keeps: 0, prompt: "", opens: 0, behind: [], forbids: undefined, mode: "default", prints: "" };
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const free = () => {
    if (now.turn > Date.now()) throw new Error("session.load: a turn is running; abort it first");
    if (now.dialog) throw new Error("a turn, a dialog or another machine holds the conversation");
};

// The one program it holds open: what it says is what the test says.
const child = { pieces: [], waits: undefined };
const says = (piece) => {
    child.pieces.push(piece);
    child.waits?.();
};
const breakdown = () => ({
    categories: [{ name: "System prompt", tokens: 3000, kind: "used", color: "promptBorder" }, { name: "Free space", tokens: 150000, kind: "free" }],
    memoryFiles: [{ path: "/home/lab/.claude/CLAUDE.md", type: "User", tokens: 40 }],
    gridRows: [[{ color: "x" }]],
    totalTokens: 50000,
    maxTokens: 200000,
    rawMaxTokens: 200000,
    percentage: 25,
    model: "claude-opus-5-6",
    isAutoCompactEnabled: true,
    autoCompactThreshold: 167000,
    autocompactSource: "settings",
    mcpTools: [{ name: "a", serverName: "b", tokens: 1 }],
});
const context = () => ({ ...(now.tokens === undefined ? {} : { tokens: now.tokens, percent: 1 }), window: 200000 });
const $ = {
    env: { get: async (name) => process.env[name] },
    clock: { now: async () => Date.now(), sleep },
    // What it says of itself, by its keys.
    state: { get: async ({ plugin, key }) => ({ value: plugin === "engine" ? now[key] : undefined, version: 1 }) },
    session: {
        id: async () => now.session,
        cwd: async () => now.folder,
        model: async () => "claude-opus-5-6",
        load: async (what) => {
            free();
            print({ loads: what });
            now.session = what.id ?? "new";
            return { id: now.session };
        },
        compact: async (what) => {
            free();
            if (now.skip) return { skip: now.skip };
            print({ compacts: what });
            await sleep(now.heavy);
            if (now.heavy > 1000) throw new Error("the summary failed");
            return { summary: "all of it" };
        },
        usage: async (what) => ({ startedAt: 0, context: { ...context(), ...(what?.breakdown ? { breakdown: breakdown() } : {}) }, rateLimits: [] }),
    },
    prompt: {
        read: async () => ({ text: now.prompt, cursor: now.prompt.length }),
        // `room`: how much of what is written it takes.
        fill: async ({ text, mode }) => {
            if (now.dialog) return { isFilled: false, refusal: "dialog", text: now.prompt };
            if (mode !== "replace") throw new Error("not asked for here");
            now.prompt = text.slice(0, now.room);
            return { isFilled: true, text: now.prompt };
        },
    },
    turn: { abort: async (what) => print({ aborts: what }) },
    tool: {
        call: async ({ tool, task_id: task }) => {
            if (tool !== "TaskStop") throw new Error("not asked for here");
            if (now.forbids) return { deny: now.forbids };
            if (!now.behind.includes(task)) return { isError: true, text: `No task found with ID: ${task}` };
            print({ stops: task });
            now.behind = now.behind.filter((other) => other !== task);
            return { result: { task_id: task }, text: `Successfully stopped task: ${task}` };
        },
    },
    process: {
        open: async ({ argv }) => {
            await sleep(now.opens);
            print({ opens: argv });
            if (now.refuses) throw new Error("an organization's hook refused it");
            return { token: "held" };
        },
        send: async ({ token, text }) => {
            if (token !== "held") throw new Error("no such child");
            print({ said: JSON.parse(text), whole: text.endsWith("\n") });
        },
        read: async ({ token }) => {
            if (token !== "held") throw new Error("no such child");
            while (!child.pieces.length) await new Promise((done) => (child.waits = done));
            return child.pieces.shift();
        },
        run: async (argv, { timeoutMs }) => {
            print({ runs: argv, most: timeoutMs });
            await sleep(now.keeps);
            if (now.keeps > 100) throw new Error("the command was still running");
            return { exitCode: 0, stdout: now.prints, stderr: "" };
        },
    },
};

// What stands in the Terminal and waits for the person, by its call.
const dialogs = new Map();
process.on("unhandledRejection", (error) => {
    print({ unhandled: String(error) });
});
for await (const line of createInterface({ input: process.stdin })) {
    const { does, ...what } = JSON.parse(line);
    switch (does) {
        case "is": Object.assign(now, what, "turn" in what ? { turn: Date.now() + what.turn } : {}); print({ did: does }); break;
        case "start": await around("session.start", { cwd: "/", surface: null, isInteractive: true, ...what }, async () => print({ started: true })); break;
        case "measure": await around("session.measure", { context: context(), changed: ["context"] }, async (e) => ({ changed: e.changed })); print({ did: does }); break;
        case "send": void around("prompt.submit", what, async (e) => (print({ sent: e.text }), now.drops ? { drop: "not now" } : { text: e.text })); break;
        case "suggest": print({ shown: await around("prompt.suggest", { text: what.text, origin: { kind: "suggestion" } }, async () => ({ isShown: !now.prompt })) }); break;
        // A tool that asks the person stands in the Terminal until it is
        // answered there, or left with Escape.
        case "call": {
            const { tool_use_id: id } = what;
            const stops = new AbortController();
            const answered = new Promise((answer, fail) => dialogs.set(id, { answer, fail, stops }));
            void around("tool.call", what, () => (print({ shows: id }), answered), { signal: stops.signal }).then(
                (came) => print({ called: id, came: came ?? null }),
                (error) => print({ called: id, failed: String(error?.message ?? error) }),
            );
            break;
        }
        // What each call may do is looked up before leave is asked for it.
        case "checks": void around("tool.check", what, async () => ({ decision: "ask" })).then((checked) => print({ checked })); break;
        // Something it says of itself is another from now on.
        case "sets": now[what.key] = what.value; print({ set: await around("state.set", { plugin: "engine", ...what }, async (e) => e.key) }); break;
        case "renders": print({ rendered: await around("ui.render", { component: "Ask", props: what }, async (e) => e.component) }); break;
        case "answers": dialogs.get(what.id).answer({ result: what.result }); break;
        case "escapes": dialogs.get(what.id).stops.abort(); break;
        case "fails": dialogs.get(what.id).fail(new Error("the tool ended")); break;
        case "step": {
            const { chunks, breaks, ...e } = what;
            const got = [];
            const beneath = async function* () { for (const chunk of chunks) { await sleep(0); yield chunk; } return { answer: "all" }; };
            const step = around("turn.step", e, beneath);
            for (let of = 0; ; of++) {
                const { done, value } = of === breaks ? await step.return() : await step.next();
                if (done) { print({ stepped: got, came: value ?? null }); break; }
                got.push(value);
            }
            break;
        }
        // Claude Code decides about a call: `beneath` is what it says itself.
        case "check": {
            const { beneath, ...e } = what;
            print({ checked: await around("tool.check", e, async () => beneath) });
            break;
        }
        case "line": says({ stream: "stdout", text: what.text }); break;
        case "complains": says({ stream: "stderr", text: what.text }); break;
        case "ends": says({ exit: { code: 0, signal: null } }); break;
    }
}
process.exit(0);
