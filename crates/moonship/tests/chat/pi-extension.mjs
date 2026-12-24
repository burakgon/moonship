// A stand-in for Pi around Moonship's extension for it (extensions/pi-v2.js):
// what Pi 1.11 gives an extension, as far as that one uses it, and nothing of
// Pi itself. `node pi-extension.mjs EXTENSION SESSIONS`: told what the person
// and the model do as JSON lines on its input, it says what came of each.
import { randomBytes, randomUUID } from "node:crypto";
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const [, , extension, sessions] = process.argv;
const factory = (await import(pathToFileURL(extension).href)).default;
const write = process.stdout.write.bind(process.stdout);
const print = (what) => write(`${JSON.stringify(what)}\n`);
// What the extension tells its Terminal that Pi does (OSC 7501).
process.stdout.write = (text) => {
    const [, state, name] = /^\x1b\]7501;state=(\w+):app=pi(?::msg=([\w+/=]+))?\x1b\\$/.exec(text) ?? [, text];
    print({ status: name ? `${state} ${Buffer.from(name, "base64")}` : state });
    return true;
};
mkdirSync(sessions, { recursive: true });

const MODELS = [
    { provider: "lab", id: "one", name: "One", reasoning: true, input: ["text", "image"], contextWindow: 1000 },
    { provider: "lab", id: "two", name: "Two", reasoning: false, input: ["text"], contextWindow: 2000 },
    { provider: "lab", id: "locked", name: "Locked", reasoning: false, input: ["text"], contextWindow: 2000, locked: true },
];

// Pi's file of a conversation: rows that each name the one before, written
// once a message is said; a row added is where the conversation ends.
class Session {
    constructor() {
        this.id = randomUUID();
        this.file = join(sessions, `2026-12-23_${this.id}.jsonl`);
        this.rows = [];
        this.byId = new Map();
        this.leaf = null;
        this.there = false;
    }
    add(row) {
        const { type, ...rest } = row;
        const entry = { type, id: randomBytes(4).toString("hex"), parentId: this.leaf, timestamp: new Date().toISOString(), ...rest };
        this.rows.push(entry);
        this.byId.set(entry.id, entry);
        this.leaf = entry.id;
        if (this.there) appendFileSync(this.file, `${JSON.stringify(entry)}\n`);
        else if (type === "message") {
            this.there = true;
            const head = { type: "session", version: 3, id: this.id, timestamp: entry.timestamp, cwd: process.cwd() };
            writeFileSync(this.file, [head, ...this.rows].map((one) => `${JSON.stringify(one)}\n`).join(""), { flag: "wx" });
        }
        return entry.id;
    }
    branch() {
        const path = [];
        for (let row = this.byId.get(this.leaf); row; row = this.byId.get(row.parentId)) path.unshift(row);
        return path;
    }
}

const isUser = (row) => row.type === "message" && row.message.role === "user";
const wordsOf = (row) => row.message?.content.filter((part) => part.type === "text").map((part) => part.text).join("") ?? row.content;

let editor = "";
let session = new Session();
let model = MODELS[0];
let level = "medium";
let [running, compacting, holdsCompacting] = [false, false, undefined];
let [signedOut, loops] = [false, false];
const [typed, queued, ends] = [[], [], []];
let bound;

// Whether a turn goes on: what waited for its end goes on with it.
function runs(on) {
    running = on;
    if (!on) for (const done of ends.splice(0)) done();
}

const wait = (time) => new Promise((done) => setTimeout(done, time));
const show = (error) => print({ shown: error.message });
const textOf = (parts) => parts.filter((part) => part.type === "text").map((part) => part.text).join("\n");

// One round of the extension: a new session or a reload makes another, and
// nothing of the one before may be used any more.
function bind() {
    const handlers = new Map();
    const commands = new Map();
    const round = { over: false };
    const alive = () => {
        if (round.over) throw new Error("This extension ctx is stale after session replacement or reload.");
    };
    const ctx = {
        get mode() { alive(); return process.env.PI_MODE ?? "tui"; },
        get cwd() { alive(); return process.cwd(); },
        get model() { alive(); return model; },
        get signal() { alive(); return running ? new AbortController().signal : undefined; },
        isIdle: () => { alive(); return !running && !compacting; },
        getContextUsage: () => { alive(); return { tokens: 250, contextWindow: model.contextWindow, percent: 25 }; },
        modelRegistry: { getAvailable: () => MODELS.filter((one) => !one.locked), find: (provider, id) => MODELS.find((one) => one.provider === provider && one.id === id) },
        sessionManager: {
            getSessionId: () => session.id,
            getSessionFile: () => session.file,
            getLeafId: () => session.leaf,
            getEntry: (id) => session.byId.get(id),
            getEntries: () => [...session.rows],
            getBranch: () => session.branch(),
        },
        ui: { getEditorText: () => { alive(); return editor; }, setEditorText: (text) => { alive(); editor = text; } },
        compact: ({ customInstructions, onComplete, onError }) => {
            alive();
            void compact(customInstructions).then(onComplete, onError);
        },
    };
    const within = {
        ...Object.getOwnPropertyDescriptors(ctx),
        navigateTree: { value: navigate },
        newSession: { value: () => replace("new") },
    };
    const commandCtx = Object.defineProperties({}, within);
    const pi = {
        on: (name, handler) => handlers.set(name, [...(handlers.get(name) ?? []), handler]),
        registerCommand: (name, command) => { alive(); commands.set(name, command); },
        getThinkingLevel: () => { alive(); return level; },
        getSessionName: () => { alive(); return process.env.PI_NAMED; },
        setThinkingLevel: (to) => { alive(); level = to; session.add({ type: "thinking_level_change", thinkingLevel: to }); void emit("thinking_level_select", { level }); },
        setModel: async (to) => {
            alive();
            if (to.locked) return false;
            model = to;
            session.add({ type: "model_change", provider: to.provider, modelId: to.id });
            await emit("model_select", { model });
            return true;
        },
        appendEntry: (customType, data) => { alive(); session.add({ type: "custom", customType, data }); },
        sendUserMessage: (content, options) => {
            alive();
            void prompt(content, options).catch(show);
        },
    };
    factory(pi);
    return { handlers, commands, ctx, commandCtx, round };
}

async function emit(type, event = {}) {
    for (const handler of bound.handlers.get(type) ?? []) await handler({ type, ...event }, bound.ctx);
}

// What the extensions make of a message: whether it is still Pi's. Only one that
// came while a turn went on says what its sender gave it for that.
async function taken(parts, options) {
    const images = parts.filter((part) => part.type === "image");
    const event = { text: textOf(parts), images: images.length ? images : undefined, source: options.source ?? "extension", streamingBehavior: running ? options.deliverAs : undefined };
    const { handlers, ctx } = bound;
    for (const handler of handlers.get("input") ?? []) {
        try {
            if ((await handler({ type: "input", ...event }, ctx))?.action === "handled") return false;
        } catch (error) {
            show(error);
        }
    }
    return true;
}

function add(parts, into) {
    session.add({ type: "message", message: { role: "user", content: parts } });
    print({ message: textOf(parts), pictures: parts.filter((part) => part.type === "image").map((part) => `${part.mimeType} ${part.data}`), into });
}

// As Pi's own `prompt`: once the extensions are done with a message it looks
// whether a turn goes on, and throws away one without a way into that; in a
// conversation that was left it fails, and its stack stands in the next.
// Whether it began a turn.
async function prompt(content, options = {}) {
    const parts = typeof content === "string" ? [{ type: "text", text: content }] : content;
    const text = textOf(parts);
    if (options.expandPromptTemplates && text.startsWith("/")) {
        const [name, ...rest] = text.slice(1).split(" ");
        const command = bound.commands.get(name);
        if (command) {
            await command.handler(rest.join(" "), bound.commandCtx);
            return false;
        }
    }
    if (compacting) throw new Error("Cannot submit a prompt while compaction is in progress. Wait for compaction to finish and retry.");
    const its = session;
    if (!(await taken(parts, options))) return false;
    if (its !== session) {
        print({ lost: text });
        return false;
    }
    if (running) {
        if (!options.deliverAs) throw new Error("Agent is already processing. Specify streamingBehavior ('steer' or 'followUp') to queue the message.");
        add(parts, options.deliverAs);
        return false;
    }
    if (signedOut) throw new Error("No API key found for lab.");
    runs(true);
    await emit("before_agent_start");
    await emit("agent_start");
    add(parts);
    for (const one of queued.splice(0)) add(one, "steer");
    return true;
}

// Pi's main loop: one message at a time, and the turn it began to its end.
// What is typed meanwhile it gives on without a way into a turn.
async function mainLoop() {
    if (loops) return;
    loops = true;
    while (typed.length) {
        if (await prompt(typed.shift(), { source: "interactive" }).catch(show)) while (running) await new Promise((done) => ends.push(done));
    }
    loops = false;
}

async function navigate(id) {
    if (running) throw new Error("Wait for the current response to finish before navigating the session tree.");
    const row = session.byId.get(id);
    if (!row) throw new Error(`Entry ${id} not found`);
    if (process.env.PI_CANCELS) return { cancelled: true };
    if (process.env.PI_SLOW) await new Promise((done) => setTimeout(done, Number(process.env.PI_SLOW)));
    const old = session.leaf;
    const written = isUser(row) || row.type === "custom_message";
    session.leaf = written ? row.parentId : row.id;
    await emit("session_tree", { newLeafId: session.leaf, oldLeafId: old });
    if (written && !editor.trim()) editor = wordsOf(row);
    return { cancelled: false };
}

async function replace(reason, next = new Session()) {
    await emit("session_before_switch", { reason });
    if (running) {
        await emit("agent_settled");
        runs(false);
    }
    await emit("session_shutdown", { reason, targetSessionFile: next.file });
    bound.round.over = true;
    session = next;
    session.add({ type: "model_change", provider: model.provider, modelId: model.id });
    bound = bind();
    print({ begins: reason, session: session.id });
    await emit("session_start", { reason });
    return { cancelled: false };
}

async function compact(about) {
    if (session.rows.filter(isUser).length < 2) throw new Error("Nothing to compact (session too small)");
    compacting = true;
    await emit("session_before_compact");
    await new Promise((done) => { holdsCompacting = done; });
    compacting = false;
    if (about === "fail") throw new Error("the model is away");
    const compactionEntry = { type: "compaction", summary: about ?? "", tokensBefore: 900 };
    session.add(compactionEntry);
    await emit("session_compact", { compactionEntry });
}

const DOES = {
    // The person says something, and the model answers.
    async say({ text, open }) {
        const was = running;
        await prompt([{ type: "text", text }], { source: "interactive", deliverAs: "steer" });
        const user = session.leaf;
        runs(was);
        if (!open) {
            session.add({ type: "message", message: { role: "assistant", content: [{ type: "text", text: `${text}, done` }], stopReason: "stop", usage: { input: 10, output: 5, cacheRead: 100, cacheWrite: 1, cost: { total: 0.25 } } } });
            await emit("turn_end");
            await emit("agent_settled");
        }
        return { user };
    },
    async type({ text }) { editor = text; },
    // Return in Pi's prompt: into the turn that goes on, or to its main loop.
    async enter({ text }) {
        const parts = [{ type: "text", text }];
        if (running) return void prompt(parts, { source: "interactive", deliverAs: "steer" }).catch(show);
        typed.push(parts);
        void mainLoop();
    },
    // What was typed during a summary, as Pi gives it on after that: the first
    // begins a turn, and the others go beside it.
    async flush({ texts }) {
        const [first, ...rest] = texts.map((text) => [{ type: "text", text }]);
        const way = { source: "interactive", deliverAs: "steer" };
        void prompt(first, way).catch(show);
        void (async () => {
            for (const one of rest) {
                if (!(await taken(one, way))) continue;
                if (running) add(one, "steer");
                else queued.push(one);
            }
        })();
    },
    // A command, as one who has Pi in a pipe gives it.
    async command({ text }) {
        return prompt(text, { source: "rpc", expandPromptTemplates: true }).then(() => ({}), (error) => ({ error: error.message }));
    },
    async sign({ out }) { signedOut = out; },
    // /compact and /new, typed there.
    async summary() { void compact().catch(show); },
    async leave() { void replace("new"); },
    async run({ on }) { runs(on); if (on) await emit("agent_start"); else await emit("agent_settled"); },
    async tree({ id }) { await navigate(id); },
    async note({ text }) { return { id: session.add({ type: "custom_message", customType: "other", content: text, display: true }) }; },
    async compacted() { holdsCompacting(); },
    async quit() { await emit("session_shutdown", { reason: "quit" }); process.exit(0); },
};

bound = bind();
session.add({ type: "model_change", provider: model.provider, modelId: model.id });
await emit("session_start", { reason: "startup" });
print({ begins: "startup", session: session.id });
for await (const line of createInterface({ input: process.stdin })) {
    const { do: what, ...rest } = JSON.parse(line);
    const came = (await DOES[what]?.(rest)) ?? {};
    print({ did: what, ...came, editor, leaf: session.leaf, file: basename(session.file), path: session.branch().filter((row) => row.type === "message").map(wordsOf), rows: session.rows.length });
}
