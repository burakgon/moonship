// Moonship's mod for Claude Code. It is loaded in the Terminals of Moonship
// alone, once a person said yes; "moonship skill remove" takes it away.
//
// The chat of a conversation here asks it for what Claude Code lets only a mod
// do without a key: open a copy of the conversation or the one it was, begin a
// new one, compact it, and say what fills the context. A message typed here
// waits until Moonship has kept the files as they are, so that they can be
// taken back. They speak through a program of Moonship's that this holds open
// and that lets in Moonship's own reader of this Terminal alone. Outside
// Moonship it does nothing.
let line;

export function register(on) {
    // Once for each Claude Code, however many conversations it shows. One
    // that a program runs has no Terminal to show them in.
    on("session.start", async ($, e, next) => {
        const started = await next(e);
        if (e.isInteractive !== false) void talk($).catch(() => {});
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
        if (e.origin?.kind === "composer" && !e.turnId) await keep($).catch(() => {});
        return next(e);
    });
}

async function keep($) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    if (moonship) await $.process.run([moonship, "chat", "keep", "claude", await $.session.id()], { timeoutMs: 6000 });
}

async function talk($) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    if (!moonship) return;
    const { token } = await $.process.open({ argv: [moonship, "hook", "claude-line"] });
    line = token;
    say($, { can: ["show", "compact", "context"] });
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
    if (line) void $.process.send({ token: line, text: `${JSON.stringify(what)}\n` }).catch(() => {});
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
        default: throw new Error("unknown");
    }
}

// The numbers, and of what fills it the kinds and the memory files: the rest
// is for a grid.
function context({ context: { tokens, window, breakdown } }) {
    if (!breakdown) return { tokens, window };
    const { categories, memoryFiles, totalTokens, rawMaxTokens, model, isAutoCompactEnabled, autoCompactThreshold } = breakdown;
    return { tokens, window, breakdown: { categories, memoryFiles, totalTokens, rawMaxTokens, model, isAutoCompactEnabled, autoCompactThreshold } };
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

// Compacting takes as long as an answer: whoever asked hears that it began.
// What stands in its way is said at once.
function begun($, compacting) {
    compacting.catch(() => {});
    return Promise.race([compacting.then(({ skip }) => ({ skip })), $.clock.sleep(250).then(() => ({}))]);
}
