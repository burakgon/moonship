// Installed by "moonship skill setup". Remove it with "moonship skill remove".
//
// Moonship's part in Pi. In a Moonship Terminal, the chat of this conversation
// asks it for what Pi lets only an extension do: go back to before a message
// and undo that, begin a new conversation, compact this one, choose the model,
// take a picture. It tells that chat the model, the context and the cost, and
// has Moonship keep the files as they are before a message changes them: from
// then on it tells the Terminal that Pi works.
// They speak over a socket on this computer that only you can open. Outside a
// Moonship Terminal it does nothing.
import { execFile } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, watch } from "node:fs";
import { readFile } from "node:fs/promises";
import { createConnection } from "node:net";
import { join } from "node:path";

// The rows of this file's own in a conversation: Pi writes down no going back.
const ROW = "moonship";
// How long Pi may take, in milliseconds, to begin the turn of a message that
// is no longer held here: it says to no extension that it refused one.
const BEGINS = 2000;
// How long Pi is said to work after that where no turn begins: an extension
// that comes after this one may hold the message, too.
const REFUSES = 5000;
// How often what is waited for is looked at, and how long before the chat
// gives up on an answer it has it.
const [STEP, SPARE] = [20, 1000];

const wait = (time) => new Promise((done) => setTimeout(done, time));

export default function moonship(pi) {
    const runtime = process.env.MOONSHIP_RUNTIME_DIR;
    const terminal = process.env.MOONSHIP_TERMINAL;
    if (!runtime || !/^\d+$/.test(terminal ?? "")) return;
    const folder = join(runtime, "pi");
    const name = `${terminal}.sock`;
    const asked = new Map();
    let ctx, why, line, coming, watcher, command, begins, goes;
    let [over, gone, moves, count] = [false, false, false, 0];
    // Messages held here, when the last of them went on to its turn, and the
    // end of the one before.
    let [held, left, before] = [0, 0, Promise.resolve()];

    // A message is gone from Pi's field at once, and Pi tells its Terminal that
    // it works (OSC 7501) only as the turn begins: whoever put it to sleep in
    // between ended it without the message. So this tells it from the first
    // moment on, and takes it back where no turn comes.
    let told;
    const status = (state, name = "") => {
        const words = Buffer.from(name.replace(/\p{Cc}/gu, " ").slice(0, 200)).toString("base64");
        process.stdout.write(`\x1b]7501;state=${state}:app=pi${words && `:msg=${words}`}\x1b\\`);
    };
    const quiet = () => {
        clearInterval(told);
        told = undefined;
    };
    function works(now) {
        if (now.mode !== "tui") return;
        quiet();
        // The name of the conversation goes with it, as Pi has it.
        status("working", pi.getSessionName?.());
        told = setInterval(() => {
            if (held > 0 || Date.now() - left < REFUSES || !now.isIdle()) return;
            quiet();
            status("idle");
        }, 100);
        told.unref();
    }

    const say = (what) => {
        line?.write(`${JSON.stringify(what)}\n`);
    };

    const known = ({ provider, id, name, reasoning, thinkingLevelMap, input }) => ({ provider, id, name, reasoning, thinkingLevelMap, input });

    // What the chat shows of the conversation. The tokens and the cost are
    // counted as Pi does: every row, those of a way not taken too.
    function state() {
        const rows = ctx.sessionManager.getEntries();
        const tokens = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 };
        let cost = 0;
        for (const row of rows) {
            const used = row.type === "message" ? row.message?.usage : row.usage;
            if (!used) continue;
            for (const kind of Object.keys(tokens)) tokens[kind] += used[kind] ?? 0;
            cost += used.cost?.total ?? 0;
        }
        return {
            end: ctx.sessionManager.getLeafId(),
            rows: rows.length,
            model: ctx.model ? known(ctx.model) : null,
            thinkingLevel: pi.getThinkingLevel(),
            contextUsage: ctx.getContextUsage() ?? null,
            tokens,
            cost,
        };
    }

    const tell = () => {
        if (line && !moves) say({ state: state() });
    };

    // The chat's socket is there while someone looks at the chat.
    function connect(tries = 3) {
        if (over || line || coming || !ctx) return;
        const to = createConnection(join(folder, name));
        coming = to;
        to.unref();
        to.setEncoding("utf8");
        let text = "";
        to.on("connect", () => {
            [coming, line] = [undefined, to];
            const { sessionManager } = ctx;
            say({ hello: 1, session: sessionManager.getSessionId(), file: sessionManager.getSessionFile(), reason: why, state: state() });
        });
        to.on("data", (piece) => {
            const lines = (text + piece).split("\n");
            text = lines.pop();
            for (const one of lines) hear(one);
        });
        to.on("error", (error) => {
            // Made a moment ago, and not listened at yet.
            if (error.code === "ECONNREFUSED" && tries > 0) setTimeout(() => connect(tries - 1), 100).unref();
        });
        to.on("close", () => {
            if (coming === to) coming = undefined;
            if (line === to) line = undefined;
        });
    }

    function hear(text) {
        let ask;
        try {
            ask = JSON.parse(text);
        } catch {
            return;
        }
        if (ask.go) return goes?.();
        act(ask).then(
            (ok) => say({ n: ask.n, ok: ok ?? null }),
            (error) => say({ n: ask.n, error: String(error?.message ?? error) }),
        );
    }

    // What is asked for is done at once or not at all: a Pi that was stopped
    // for a while does nothing late.
    const late = (ask) => !(Date.now() < ask.until);

    // Whether a message is on its way to its turn: Pi would leave the
    // conversation without it.
    const underWay = (now) => held > 0 || (now.isIdle() && Date.now() - left < BEGINS);

    function may(ask, within) {
        if (late(ask)) throw new Error("late");
        if (!within.isIdle() || underWay(within)) throw new Error("working");
    }

    async function act(ask) {
        if (late(ask)) throw new Error("late");
        switch (ask.do) {
            case "models":
                return { models: ctx.modelRegistry.getAvailable().map(known) };
            case "model": {
                may(ask, ctx);
                const model = ctx.modelRegistry.find(ask.provider, ask.model);
                if (!model || !(await pi.setModel(model))) throw new Error("no such model");
                return state();
            }
            case "thinking":
                may(ask, ctx);
                pi.setThinkingLevel(ask.level);
                return state();
            case "send":
                return send(ask);
            case "compact":
                may(ask, ctx);
                return compact(ask);
            case "back":
            case "undo":
            case "new":
                return byCommand(ask);
            default:
                throw new Error("unknown");
        }
    }

    // A message with pictures: into the run, where one goes on; else answered
    // once its own does, for what the chat sends next to go into that.
    async function send(ask) {
        const pictures = await Promise.all(ask.pictures.map(async ({ path, type }) => ({ type: "image", data: (await readFile(path)).toString("base64"), mimeType: type })));
        if (late(ask)) throw new Error("late");
        if (!ctx.isIdle() && !ctx.signal) throw new Error("compacting");
        give(ask.text, pictures);
        do await wait(STEP);
        while (underWay(ctx) && Date.now() < ask.until - SPARE);
    }

    const give = (text, pictures) => pi.sendUserMessage([{ type: "text", text }, ...pictures], { deliverAs: "steer", expandPromptTemplates: true });

    // Answered as it begins: a summary takes its time, and Pi itself tells
    // the Terminal what becomes of it.
    function compact(ask) {
        return new Promise((done, fail) => {
            begins = done;
            ctx.compact({ customInstructions: ask.about || undefined, onComplete: done, onError: fail });
        });
    }

    // Pi lets only a command move in a conversation, or leave it. This one is
    // there once it is needed, under a name that is no one else's.
    function byCommand(ask) {
        if (!command) {
            command = `moonship-${randomBytes(6).toString("hex")}`;
            pi.registerCommand(command, {
                description: "Used by Moonship's chat of this Terminal",
                handler: async (key, within) => {
                    const one = asked.get(key);
                    asked.delete(key);
                    if (one) await move(one.ask, within).then(one.done, one.fail);
                },
            });
        }
        return new Promise((done, fail) => {
            const key = String(++count);
            asked.set(key, { ask, done, fail });
            pi.sendUserMessage(`/${command} ${key}`, { expandPromptTemplates: true });
        });
    }

    async function move(ask, within) {
        may(ask, within);
        if (ask.do === "new") {
            // The next conversation's hello tells of it, over a line of its own.
            if ((await within.newSession()).cancelled) throw new Error("cancelled");
            return;
        }
        const tree = within.sessionManager;
        const back = ask.do === "back";
        const to = back ? ask.message : wentBackFrom(tree);
        const target = to && tree.getEntry(to);
        if (!target || (back && !tree.getBranch().some((row) => row.id === to))) throw new Error("not there");
        moves = true;
        try {
            // Pi goes to before a message: a row of ours after it stands for it.
            if (back && written(tree.getEntry(tree.getLeafId()))) pi.appendEntry(ROW, { did: "stands" });
            const from = tree.getLeafId();
            await show(back ? above(tree, target) : target, within);
            if (late(ask)) {
                await show(tree.getEntry(from), within);
                throw new Error("late");
            }
            // Without this row a Pi begun again would open where it was before.
            pi.appendEntry(ROW, { did: ask.do, from, to });
        } finally {
            moves = false;
            tell();
        }
    }

    // Pi shows the conversation up to `target`, or up to before it where it is
    // a message, whose words it then puts into its prompt if that is empty:
    // they belong into the chat.
    async function show(target, within) {
        const prompt = within.ui.getEditorText();
        if ((await within.navigateTree(target.id, { summarize: false })).cancelled) throw new Error("cancelled");
        if (written(target) && !prompt.trim() && bare(within.ui.getEditorText()) === bare(words(target))) within.ui.setEditorText(prompt);
    }

    // What to show for the conversation up to before `message`: the row it
    // follows, or the message itself where that is one too, or none.
    function above(tree, message) {
        const row = message.parentId ? tree.getEntry(message.parentId) : undefined;
        return row && !written(row) ? row : message;
    }

    // Where the conversation stood before the last going back in it, if
    // nothing was said since.
    function wentBackFrom(tree) {
        for (const row of tree.getBranch().reverse()) {
            if (row.type === "message") return;
            if (row.type === "custom" && row.customType === ROW) return row.data?.did === "back" ? row.data.from : undefined;
        }
    }

    // A row that Pi takes for something written: it goes to before it.
    const written = (row) => row?.type === "custom_message" || (row?.type === "message" && row.message.role === "user");

    const bare = (text) => text.replace(/\s+/g, "");

    function words(row) {
        const content = row.type === "custom_message" ? row.content : row.message.content;
        return typeof content === "string" ? content : content.filter((part) => part.type === "text").map((part) => part.text).join("");
    }

    pi.on("session_start", (event, now) => {
        // Pi's own window alone: a chat of Moonship's own asks its Pi itself.
        if (now.mode !== "tui") return;
        ctx = now;
        why = event.reason;
        try {
            mkdirSync(folder, { mode: 0o700 });
        } catch {}
        try {
            watcher = watch(folder, { persistent: false }, (_, file) => {
                if (!file || file === name) connect();
            });
            watcher.on("error", () => {});
        } catch {}
        connect();
        // What is made while the watch only begins may go unseen by it.
        for (const later of [500, 3000]) setTimeout(connect, later).unref();
    });
    for (const event of ["agent_start", "agent_settled"]) {
        pi.on(event, () => {
            left = 0;
            // Pi tells it by itself from here on; of a turn's end only after this.
            quiet();
            if (held > 0) setTimeout(() => held > 0 && works(ctx), STEP);
            connect();
            tell();
        });
    }
    // Summed up before the turn, Pi has said since that it rests.
    pi.on("before_agent_start", (_, now) => works(now));
    for (const event of ["turn_end", "session_tree", "session_compact", "model_select", "thinking_level_select"]) pi.on(event, tell);
    pi.on("session_before_compact", () => {
        begins?.();
    });
    // Files go back with the conversation as they were before the message
    // that changed them: one that begins a turn waits until they are kept.
    const keep = (now) =>
        process.env.MOONSHIP_EXE &&
        new Promise((done) => {
            execFile(process.env.MOONSHIP_EXE, ["chat", "keep", "pi", now.sessionManager.getSessionId()], { cwd: now.cwd, timeout: 6000 }, () => done());
        });
    // One at a time: Pi takes a message in while it is quiet, looks again once
    // this is done with it, and throws it away where a turn has begun by then.
    // So one that comes meanwhile waits for that turn, and is given into it.
    pi.on("input", async (message, now) => {
        // Taken up as Pi leaves the conversation: its turn in the one that is
        // left would fail, for all to see in the next.
        if (gone) return { action: "handled" };
        // Pi knows of the turn already, or another extension sent it.
        if (now.mode !== "tui" || message.streamingBehavior || (!now.isIdle() && message.source !== "interactive")) return;
        const mine = before;
        let done;
        before = new Promise((through) => {
            done = through;
        });
        held += 1;
        works(now);
        try {
            await mine;
            while (!now.signal && (!now.isIdle() || Date.now() - left < BEGINS)) await wait(STEP);
            if (!now.signal) await keep(now);
            // Summed up by hand meanwhile: it comes after that.
            while (!now.signal && !now.isIdle()) await wait(STEP);
            if (now.signal) {
                give(message.text, message.images ?? []);
                return { action: "handled" };
            }
            left = Date.now();
        } catch {
            // Loaded anew meanwhile: Pi goes on with it by itself.
        } finally {
            held -= 1;
            done();
        }
        if (gone) return { action: "handled" };
    });
    // What was sent stays in its conversation: Pi leaves that once the turn
    // goes on.
    for (const event of ["session_before_switch", "session_before_fork"]) {
        pi.on(event, async (_, now) => {
            while (underWay(now)) await wait(STEP);
        });
    }
    pi.on("session_shutdown", async (event) => {
        [over, gone] = [true, event.reason !== "reload"];
        // Pi says what it said last only once.
        if (told) status("idle");
        quiet();
        watcher?.close();
        coming?.destroy();
        const to = line;
        if (!to) return;
        // Pi takes back what it told of this conversation, and tells of the
        // next once something is said in it: the chat hears of it before.
        if (event.targetSessionFile && event.reason !== "quit") {
            await new Promise((done) => {
                goes = done;
                to.once("close", done);
                setTimeout(done, 300);
                say({ leaves: event.reason, file: event.targetSessionFile });
            });
        }
        line = undefined;
        to.end();
    });
}
