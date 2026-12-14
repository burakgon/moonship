// Explicitly loaded by moonship agent pi. Never install into the user's
// extensions directory. No question text is ever sent to Moonship.
import { createHash } from "node:crypto";
import { execFile } from "node:child_process";

export default function connect(pi) {
    const exe = process.env.MOONSHIP_EXE;
    if (!exe || !process.env.MOONSHIP_TERMINAL) return;
    const args = ["mcp"];
    if (process.env.MOONSHIP_TAB_BROWSER === "1") args.push("--browser");
    if (process.env.MOONSHIP_TAB_REVIEW === "1") args.push("--review");
    if (typeof pi.registerMcpServer === "function") {
        pi.registerMcpServer("moonship_tab", {
            command: exe, args, exposure: "direct",
            description: "Delegate visible work, handle questions and collect verified results in Moonship."
        });
    }
    if (process.env.MOONSHIP_TAB_QUESTIONS !== "1") return;
    const pending = new Map();
    let send = Promise.resolve();
    const report = (op, id, n) => {
        const args = ["signal", op, id];
        if (n) args.push(String(n));
        send = send.then(() => new Promise(resolve => {
            execFile(exe, args, {timeout: 850, maxBuffer: 4096}, () => resolve());
        }));
    };
    pi.on("tool_call", event => {
        if (!["ask_user", "ask_user_question", "request_user_input", "AskUserQuestion"].includes(event.toolName)) return;
        const key = event.toolCallId;
        if (!key || pending.has(key) || pending.size >= 128) return;
        const id = "pi-" + createHash("sha256").update(key).digest("hex");
        const count = Array.isArray(event.input?.questions) ? event.input.questions.length : 1;
        pending.set(key, id);
        report("open", id, Math.min(128, Math.max(1, count)));
    });
    pi.on("tool_result", event => {
        const id = pending.get(event.toolCallId);
        if (!id) return;
        pending.delete(event.toolCallId);
        report("resolve", id);
    });
    const clear = () => {
        for (const id of pending.values()) report("resolve", id);
        pending.clear();
    };
    pi.on("agent_settled", clear);
    pi.on("session_shutdown", clear);
}
