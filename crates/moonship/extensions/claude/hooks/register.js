// Moonship's mod for Claude Code. It is loaded in the Terminals of Moonship
// alone, once a person said yes; "moonship skill remove" takes it away.
//
// The chat of a conversation here asks it for what Claude Code lets only a mod
// do without a key: open a copy of the conversation or the one it was, begin a
// new one, compact it, say what fills the context, and what stands unsent in
// the prompt, which can go on in the chat. What Claude Code proposes there to
// say next the chat shows, too. A message typed here, or that Claude Code was
// begun with, waits until Moonship has kept the files as they are, so that they
// can be taken back; the chat shows it at once. What Claude writes is shown
// there as it comes, which its own record has only once a part of it is whole.
// What Claude asks stands in both places, whole, and the first answer counts,
// wherever it is given; a plan is sent back with words from either. What it asks
// leave for the chat shows whole, too; that is given at the dialog in the
// Terminal alone, never here, as is the yes to a plan. What is said in the chat
// is written into the prompt here, as if typed; the Return that sends it is a
// key's. So are those that choose a model or a mode for the chat: no dialog
// comes up while they go in, since they would give leave there. They speak through a program of Moonship's that this holds open and
// that lets in Moonship's own reader of this Terminal alone. Outside Moonship it
// does nothing.
import { unchecked } from "./unchecked.js";
import { visuals } from "./visuals.js";

let line;
// What is said before that is open: the message Claude Code was begun with goes
// sooner. None once nobody will hear it.
let before = [];
// What waits for an answer, by the id of its call: what gives it the chat's.
const asked = new Map();
// The call whose dialog for leave was drawn last, and which sub-agent's each of
// the last calls is, by the call's id.
let drawn;
const callers = new Map();
// The calls leave is about to be asked for: their dialog comes any moment.
const comes = new Set();
// While keys go in for the chat, what would bring up a dialog waits for this.
let held;
// The turn the conversation itself has had last.
let turn;

export function register(on) {
    // Once for each Claude Code, however many conversations it shows. One
    // that a program runs has no Terminal to show them in.
    on("session.start", async ($, e, next) => {
        // A Claude Code that does not tell its mode is asked by its screen.
        try {
            on("state.set", { plugin: "engine", key: "mode" }, ($, e, next) => {
                say($, { mode: e.value });
                return next(e);
            });
        } catch {}
        // Nor one that does not tell its MCP servers.
        try {
            on("state.set", { plugin: "engine", key: "servers" }, ($, e, next) => {
                if (Array.isArray(e.value)) say($, { servers: e.value });
                return next(e);
            });
        } catch {}
        const started = await next(e);
        if (e.isInteractive !== false) void talk($).catch(() => {}).then(() => { before = undefined; });
        else before = undefined;
        return started;
    });
    // After each turn, and never asked for: the numbers alone.
    on("session.measure", ($, e, next) => {
        say($, { context: context(e) });
        return next(e);
    });
    // Typed by the person, to begin a turn: a message sent while one runs
    // changes no more than that one does. Without an answer it goes all the
    // same.
    on("prompt.submit", async ($, e, next) => {
        if (e.origin?.kind !== "composer" || e.turnId) return next(e);
        const at = await $.clock.now().catch(() => undefined);
        const files = e.attachments?.map(({ type, mediaType, filename }) => ({ name: filename ?? type, type: mediaType ?? type }));
        // Its words alone tell only half of one with pictures: a reader of
        // before 0.51 waits for the record then.
        say($, files?.length ? { "typed-with": files, words: e.text, at } : { typed: e.text, at });
        await keep($).catch(() => {});
        const entered = await next(e);
        if (entered?.drop !== undefined) say($, { untyped: e.text });
        return entered;
    });
    // Claude Code's guess at what comes next, where its empty prompt shows it.
    on("prompt.suggest", async ($, e, next) => {
        const proposed = await next(e);
        if (proposed?.isShown) say($, { proposes: e.text });
        return proposed;
    });
    // What the person is asked: the dialog stands in the Terminal as ever, and
    // the chat has the same questions.
    on("tool.call", { tool: "AskUserQuestion" }, ($, e, next) => both($, e, next, { questions: e.questions }));
    // A plan is sent back from here with what to change in it. A yes from here
    // would leave Claude Code planning: the dialog's own answers say what it may
    // do then.
    on("tool.call", { tool: "ExitPlanMode" }, ($, e, next) => both($, e, next, { plan: e.plan ?? "" }));
    // What leave is asked for, as its dialog comes to stand there. That does not
    // say whose call it is, and is not changed by this.
    on("ui.render", { component: "Ask" }, ($, e, next) => {
        void leave($, e.props).catch(() => {});
        return next(e);
    });
    // What each call may do is settled before any dialog, and is left as it is.
    on("tool.check", async ($, e, next) => {
        const id = e.tool_use_id;
        if (e.agentId !== undefined && id) {
            callers.set(id, e.agentId);
            if (callers.size > 64) callers.delete(callers.keys().next().value);
        }
        const settled = await next(e);
        await held?.over;
        if (id && settled?.decision === "ask") {
            comes.add(id);
            stands($, id, 3000);
        }
        return settled;
    });
    // Each request to the model, its answer in pieces. What a sub-agent
    // writes is told as it is in that one's own record.
    on("turn.step", async function* ($, e, next) {
        if (e.agentId === undefined) turn = e.turnId;
        if (!line && !before || e.agentId !== undefined) return yield* next(e);
        const tell = tells($, e);
        try {
            for await (const chunk of next(e)) {
                tell(chunk);
                yield chunk;
            }
        } finally {
            tell();
        }
    });
    unchecked(on);
    visuals(on);
}

// Asks in the Terminal and in the chat at once: the first answer counts, and
// the dialog goes where that was the chat's. As long as it stands there the
// person may take their time.
async function both($, e, next, what) {
    const id = e.tool_use_id;
    if (!line || !id) return next(e);
    const over = (how) => {
        if (asked.delete(id)) say($, { over: id, ...how });
    };
    const chat = new Promise((answer) => asked.set(id, answer));
    // Escape in the Terminal, or a Stop: nothing comes back from there.
    next.signal?.addEventListener("abort", () => over({ gone: true }), { once: true });
    say($, { question: id, ...what, agent: e.agentId });
    const terminal = next(e);
    const first = await Promise.race([chat, terminal.then(() => undefined, () => undefined)]);
    if (first) {
        over({ by: "chat" });
        return first;
    }
    const came = await terminal.catch((error) => {
        over({ gone: true });
        throw error;
    });
    const { answers, annotations } = came?.result ?? {};
    over(answers ? { answers, annotations } : { gone: true });
    return came;
}

// Tells what leave is asked for: the tool and all it is given, why Claude Code
// asks, and the folder a command of its own goes in. What is too long for a line
// is not told, and the chat has what the dialog shows.
async function leave($, { tool, input, tool_use_id: id, reason, plugin }) {
    drawn = id;
    stands($, id, 300);
    if (!line && !before) return;
    const agent = callers.get(id);
    // Asked for each of them, so that they are told in their order.
    const folder = await (async () => $.session.cwd())().catch(() => undefined);
    if (JSON.stringify(input ?? null).length > 2_000_000) return;
    say($, { asks: id, tool, input, reason, plugin, agent, folder: agent === undefined ? folder : undefined });
}

// The dialog of call `id` stands there in so many `ms`, or none comes: one that
// automatic mode or a hook settles has none.
function stands($, id, ms) {
    void $.clock.sleep(ms).then(() => comes.delete(id)).catch(() => {});
}

// Keeps every dialog from coming up until `go`, or for six seconds: the keys
// that choose a model or a mode would give leave at one. False where one stands
// there or is about to, and past `until`, when nobody presses any more.
async function hold($, until) {
    const late = (await $.clock.now()) >= until;
    if (late || asked.size || comes.size) return false;
    go();
    const mine = {};
    mine.over = new Promise((done) => (mine.go = done));
    held = mine;
    void $.clock.sleep(6000).catch(() => {}).then(() => go(mine));
    return true;
}

function go(which = held) {
    if (held === which) held = undefined;
    which?.go();
}

// What is told of answers and has not gone yet, a line each. One is under way
// at a time, also from one answer to the next, so that each comes in its order;
// what comes meanwhile goes with the next.
const waits = [];
let going = false;

async function flows($) {
    if (going) return;
    going = true;
    for (let told; (told = waits.shift()); ) await put($, { ...told, began: await told.began }).catch(() => {});
    going = false;
}

// Tells one answer: when it was asked for, by which its record is known for its
// own, and of which model; and its pieces. `[block, words]`, of a thought
// `[block, words, "thought"]`, of a tool `[block, { id, name, input }]`, as soon
// as what it is done to is known, and `[]` at the end.
function tells($, { turnId, index, model, effort }) {
    const at = `${turnId}.${index}`;
    const tools = new Map();
    waits.push({ begins: at, began: $.clock.now().catch(() => {}), model, effort });
    void flows($);
    const add = (...piece) => {
        if (waits.at(-1)?.flow !== at) waits.push({ flow: at, pieces: [] });
        const { pieces } = waits.at(-1);
        const last = pieces.at(-1);
        if (typeof piece[1] === "string" && last?.[0] === piece[0] && typeof last[1] === "string") last[1] += piece[1];
        else pieces.push(piece);
        void flows($);
    };
    return (chunk) => {
        switch (chunk?.kind) {
            case undefined: add(); break;
            case "text": add(chunk.index, chunk.text); break;
            case "thinking": add(chunk.index, chunk.text, "thought"); break;
            case "tool": tools.set(chunk.index, { id: chunk.id, name: chunk.name, json: "", known: 0 }); add(chunk.index, { id: chunk.id, name: chunk.name, input: {} }); break;
            case "input": {
                const tool = tools.get(chunk.index);
                if (!tool || tool.json.length > 8000) break;
                tool.json += chunk.json;
                const input = known(tool.json);
                if (Object.keys(input).length === tool.known) break;
                tool.known = Object.keys(input).length;
                add(chunk.index, { id: tool.id, name: tool.name, input });
                break;
            }
        }
    };
}

// What of a tool's arguments is there whole already, of those that say what
// it is done to.
function known(json) {
    const input = {};
    for (const [, name, value] of json.matchAll(/[{,]\s*"(file_path|notebook_path|path|command|description|pattern|query|url|skill|subagent_type)"\s*:\s*("(?:[^"\\]|\\.)*")/g)) {
        if (!(name in input)) input[name] = JSON.parse(value);
    }
    return input;
}

async function keep($) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    if (moonship) await $.process.run([moonship, "chat", "keep", "claude", await $.session.id()], { timeoutMs: 6000 });
}

async function talk($) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    if (!moonship) return;
    const { token } = await $.process.open({ argv: [moonship, "hook", "claude-line"] });
    const model = await (async () => $.session.model())().catch(() => undefined);
    const mode = await (async () => $.state.get({ plugin: "engine", key: "mode" }))().catch(() => undefined);
    const servers = await (async () => $.state.get({ plugin: "engine", key: "servers" }))().catch(() => undefined);
    const can = ["show", "compact", "context", "prompt", "type", "answer", "asks", "plan", "stop", "abort", "hold"];
    if (Array.isArray(servers?.value)) can.push("mcp");
    await tell($, token, { can, model, mode: mode?.value });
    if (Array.isArray(servers?.value)) await tell($, token, { servers: servers.value });
    // In its order, and what is said meanwhile behind it.
    for (let what; (what = before?.shift()); ) await tell($, token, what);
    line = token;
    for (let heard = ""; ; ) {
        const piece = await $.process.read({ token });
        if (piece.exit) break;
        if (piece.stream === "stdout") heard += piece.text;
        for (let end; (end = heard.indexOf("\n")) >= 0; heard = heard.slice(end + 1)) void answer($, heard.slice(0, end));
    }
    if (line === token) line = undefined;
}

// One line of JSON to whoever reads this conversation in Moonship.
function say($, what) {
    void put($, what).catch(() => {});
}

async function put($, what) {
    if (line) await tell($, line, what);
    else before?.push(what);
}

async function tell($, token, what) {
    await $.process.send({ token, text: `${JSON.stringify(what)}\n` });
}

async function answer($, heard) {
    const ask = JSON.parse(heard);
    try {
        say($, { n: ask.n, ok: (await act($, ask)) ?? null });
    } catch (error) {
        say($, { n: ask.n, error: String(error?.message ?? error) });
    }
}

async function act($, ask) {
    switch (ask.do) {
        // The conversation `id`, or a new one.
        case "show": return idle(ask, $, () => $.session.load(ask.id ? { id: ask.id } : { messages: [] }));
        case "compact": return idle(ask, $, () => begun($, $.session.compact(ask.words ? { instructions: ask.words } : {})));
        case "context": return context(await $.session.usage(ask.whole ? { breakdown: "summary" } : undefined));
        case "prompt": return prompt($, ask.takes);
        case "type": return type($, ask);
        case "answer": return answered($, ask);
        // Which dialog for leave came last.
        case "asks": return drawn;
        case "stop": return stop($, ask.task);
        // The turn that runs, where Escape was not heard. A command of it goes
        // on in the background then.
        case "abort": return void (await $.turn.abort({ turnId: turn }));
        // "enable", "disable" or "reconnect" and the name of a server: how it
        // stands then is told as that changes.
        case "mcp": return void (await $.command.run({ command: "mcp", args: ask.args }));
        case "hold": return hold($, ask.until);
        case "go": return go();
        default: throw new Error("unknown");
    }
}

// The chat's answer: what the tool gives back then, or the words Claude reads
// in its place. False where it is over already. Past `until` nobody waits for
// what became of it, as where Claude Code was stopped for a while.
async function answered($, { id, result, words, until }) {
    const late = (await $.clock.now()) >= until;
    const answer = asked.get(id);
    if (late || !answer) return false;
    answer(result ? { result } : { deny: words });
    return true;
}

// Ends one sub-agent or one command that runs in the background, and nothing
// else, by Claude's name for it.
async function stop($, task) {
    const { deny, isError, text } = await $.tool.call({ tool: "TaskStop", task_id: task });
    if (deny !== undefined || isError) throw new Error(deny ?? text ?? "it goes on");
}

// What stands in the prompt; without the words a chat took over, where they
// stand there as it has them.
async function prompt($, takes) {
    const { text } = await $.prompt.read();
    if (takes === undefined || text.trimEnd() !== takes) return { text };
    const { isFilled } = await $.prompt.fill({ text: "", mode: "replace" });
    return { text: isFilled ? "" : text };
}

// Writes `words` into the prompt, where `was` stands there and nothing else:
// they stand there whole then, or what stood there stands there still, and is
// told. Past `until` whoever asked types them itself.
async function type($, { words, was, until }) {
    const { text } = await $.prompt.read();
    if (text !== was || (await $.clock.now()) >= until) return { text };
    const { isFilled, text: now } = await $.prompt.fill({ text: words, mode: "replace" });
    if (isFilled && now === words) return { typed: true };
    if (isFilled) await $.prompt.fill({ text: was, mode: "replace" });
    return { text };
}

// The numbers, and of what fills it the kinds and the memory files: the rest
// is for a grid.
function context({ context: { tokens, window, breakdown } }) {
    if (!breakdown) return { tokens, window };
    const { categories, memoryFiles, totalTokens, rawMaxTokens, model, isAutoCompactEnabled, autoCompactThreshold, autocompactSource } = breakdown;
    return { tokens, window, breakdown: { categories, memoryFiles, totalTokens, rawMaxTokens, model, isAutoCompactEnabled, autoCompactThreshold, autocompactSource } };
}

// What is refused while a turn runs is tried again until `until`: the prompt
// is back a moment before the turn is over. Past it nobody waits any more, as
// where Claude Code was stopped for a while and hears of it only now.
async function idle(ask, $, act) {
    let why = new Error("late");
    while ((await $.clock.now()) < ask.until) {
        try {
            return await act();
        } catch (error) {
            if (!/turn is running/.test(String(error))) throw error;
            why = error;
        }
        await $.clock.sleep(50);
    }
    throw why;
}

// Compacting takes as long as an answer: whoever asked hears that it began, and
// that nothing came of it, where it is so. What stands in its way is said at
// once.
function begun($, compacting) {
    let under;
    compacting.catch((error) => under && say($, { uncompacted: String(error?.message ?? error) }));
    return Promise.race([compacting.then(({ skip }) => ({ skip })), $.clock.sleep(250).then(() => ((under = true), {}))]);
}
