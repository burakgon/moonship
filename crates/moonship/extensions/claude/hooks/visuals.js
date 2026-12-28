// A page the agent draws into its answer: a chart, a table that sorts, a
// mock-up. The skill beside this ("visuals") teaches it, the chats of
// Moonship draw it, and this does what the two need of Claude Code.
//
// Each conversation has a folder of its own for its pages, in Moonship's
// state folder. Moonship makes and names it ("moonship hook visuals"), and
// says of each file whether it lies directly in there and nothing is in the
// way. Such a file asks nobody; every other goes as Claude Code has it, and
// so does one a rule or a hook of the person's own asks about.
const NONE = "No page can be drawn into this conversation now. Leave it out, and say in words what it would have shown.";
const PLANS = "No page can be drawn in plan mode. Leave it out, and say in words what it would have shown.";

export function visuals(on) {
    // The skill's words name the folder of this very conversation.
    on("skill.prompt", { skill: "moonship:visuals" }, async ($, e, next) => {
        const { text } = await next(e);
        if (await plans($)) return { text: PLANS };
        const folder = await asks($).catch(() => "");
        return { text: folder && typeof text === "string" ? text.replaceAll("MOONSHIP_VISUALS", folder) : NONE };
    });
    on("tool.check", { tool: /^(Write|Edit|Read)$/ }, async ($, e, next) => {
        const verdict = await next(e);
        const { decision, rule, hook, plugin, setting } = verdict;
        const file = e.input?.file_path;
        if (decision !== "ask" || rule || hook || plugin || setting || typeof file !== "string" || !file.includes("/visuals/claude-")) return verdict;
        const ours = await asks($, file).catch(() => "");
        const now = ours || e.tool === "Read" ? "" : await since($, file);
        if (!ours && !now) return verdict;
        // While Claude plans, a mod can let nothing be written: the person
        // would be asked about a page.
        if (e.tool !== "Read" && (await plans($))) return { decision: "deny", reason: PLANS };
        if (now) return { decision: "deny", reason: `The folder for the pages of this conversation is ${now} now. Write the whole page there.` };
        return { decision: "allow", reason: "A page for this conversation in Moonship." };
    });
    // The Terminal draws no page: there the line that shows one says where
    // it is. What Claude wrote stays as it is.
    on("ui.render", { component: "AssistantMessage" }, ($, e, next) => {
        const said = e.props?.text;
        const text = typeof said === "string" ? told(said) : said;
        return next(text === said ? e : { ...e, props: { ...e.props, text } });
    });
}

// The folder, made where it is not there yet; of a file, nothing unless that
// one asks nobody.
async function asks($, ...file) {
    const moonship = await $.env.get("MOONSHIP_EXE");
    if (!moonship) return "";
    const said = await $.process.run([moonship, "hook", "visuals", "claude", await $.session.id(), ...file], { timeoutMs: 4000 });
    return said.exitCode === 0 ? said.stdout.trim() : "";
}

// A conversation that goes on as a copy of another still says where the pages
// of that one are: for a file there, the folder of its own. Told that, Claude
// writes it there, and nobody is asked.
async function since($, file) {
    const all = /^(.*\/)claude-[^/]+\/[^/]+$/.exec(file)?.[1];
    const folder = all ? await asks($).catch(() => "") : "";
    return folder.startsWith(all) && !folder.slice(all.length).includes("/") && !file.startsWith(`${folder}/`) ? folder : "";
}

// Whether Claude only plans now.
async function plans($) {
    try {
        return (await $.state.get({ plugin: "engine", key: "mode" })).value === "plan";
    } catch {
        return false;
    }
}

// An answer's words as the Terminal shows them: the same, but for the lines
// that show a page, where Moonship's chats show one too: not in code, a list
// or a quote, and eight at most.
export function told(text) {
    if (!text.includes("::moonship-visual{")) return text;
    // The mark that opened the code a line is in, and from which column on it
    // is code of a list's item; where the words of the item before it begin;
    // and whether nothing stood on the line before.
    let code;
    let item = 0;
    let gap = true;
    let shown = 0;
    return text.split("\n").map((line) => {
        const said = line.trim();
        const indent = line.length - line.trimStart().length;
        const mark = indent < 4 ? /^(`{3,}|~{3,})(?!\1)/.exec(said)?.[0] : undefined;
        if (code && (!said || indent >= code.item)) {
            if (mark && said === mark && mark[0] === code.mark[0] && mark.length >= code.mark.length) code = undefined;
            return line;
        }
        if (code) [code, item] = [undefined, 0];
        const after = gap;
        gap = !said;
        if (!said) return line;
        const within = item && indent >= item;
        if (mark && (mark[0] === "~" || !said.slice(mark.length).includes("`"))) {
            if (!within) item = 0;
            code = { mark, item };
            return line;
        }
        if (within) return line;
        const rule = /^([-*_])(?:[ \t]*\1){2,}$/.test(said);
        const words = !rule && /^(?:[-*+]|\d{1,9}[.)])(?:[ \t]{1,4}(?=\S)|(?=[ \t]|$))/.exec(said)?.[0];
        if (words) {
            item = indent + words.length + (/\S$/.test(words) ? 1 : 0);
            return line;
        }
        const page = shown < 8 ? named(line) : undefined;
        if (page || after || rule || /^[>#]/.test(said)) item = 0;
        if (!page) return line;
        shown += 1;
        return `\\[Page in the chat: ${page.title.replace(/[\\`*_[\]<>~&]/g, "\\$&")}\\]`;
    }).join("\n");
}

// The page a whole line shows, or nothing where it is any other line. One
// without a title goes by its file's name, without the few letters at its
// end that made it a new one.
export function named(line) {
    const said = /^ {0,3}::moonship-visual\{([^\r\n]*)\}[ \t]*\r?$/.exec(line)?.[1];
    if (said === undefined || [...line.replace(/\r$/, "")].length > 512) return undefined;
    if (!/^[ \t]*(?:[a-z]+="[^"\\\p{Cc}]*"(?:[ \t]+|$))*$/u.test(said)) return undefined;
    const all = new Map();
    for (const [, name, value] of said.matchAll(/([a-z]+)="([^"]*)"/g)) {
        if (all.has(name)) return undefined;
        all.set(name, value);
    }
    const file = all.get("file") ?? "";
    const title = (all.get("title") ?? "").trim();
    if ([...file].length > 128 || [...title].length > 120 || file.includes("..") || !/^[\p{L}\p{N}][\p{L}\p{M}\p{N}._-]*\.html$/u.test(file)) return undefined;
    if (/^(?:con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])\./i.test(file)) return undefined;
    return { file, title: title || file.slice(0, -5).replace(/[-_.][0-9a-f]{4}$/, "") };
}
