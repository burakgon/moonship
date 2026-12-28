// What a page of an MCP server finds around it, from before anything of its
// own: it speaks with whatever holds it by messages to its parent, and this
// answers in the parent's place, in the page itself. It gives the page what
// its tool was given and what that gave. One thing goes out of the page: that
// it calls a tool of its server, said in an event that whoever draws the page
// takes, or does not. Then it can do no more than look, and is told so.
((name, version, call) => {
    const PROTOCOL = "2026-01-26";
    const NOT_HERE = "This page shows what its tool gave. It cannot reach its server from here: ask the agent.";
    const tell = message => setTimeout(() => {
        const event = new MessageEvent("message", { data: structuredClone(message), origin: "null" });
        // Pages hear their parent alone.
        Object.defineProperty(event, "source", { value: host });
        window.dispatchEvent(event);
    });
    const told = (method, params) => tell({ jsonrpc: "2.0", method, params });
    const COLORS = {
        "--color-background-primary": "background", "--color-background-secondary": "card", "--color-background-tertiary": "muted", "--color-background-inverse": "foreground",
        "--color-text-primary": "foreground", "--color-text-secondary": "muted-foreground", "--color-text-tertiary": "muted-foreground", "--color-text-inverse": "background",
        "--color-text-info": "info", "--color-text-danger": "destructive", "--color-text-success": "success", "--color-text-warning": "warning",
        "--color-border-primary": "border", "--color-border-secondary": "input", "--color-ring-primary": "ring",
        "--font-sans": "font-sans", "--font-mono": "font-mono", "--border-radius-md": "radius",
    };
    const around = () => {
        const style = getComputedStyle(document.documentElement);
        const variables = {};
        for (const [its, ours] of Object.entries(COLORS)) {
            const value = style.getPropertyValue(`--${ours}`).trim();
            if (value) variables[its] = value;
        }
        const scheme = style.colorScheme;
        const dark = /dark/.test(scheme) !== /light/.test(scheme) ? /dark/.test(scheme) : matchMedia("(prefers-color-scheme: dark)").matches;
        return {
            theme: dark ? "dark" : "light",
            styles: { variables },
            displayMode: "inline",
            availableDisplayModes: ["inline"],
            containerDimensions: { width: innerWidth, maxHeight: 4000 },
            platform: matchMedia("(pointer: coarse)").matches ? "mobile" : "desktop",
            locale: navigator.language,
            timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
            toolInfo: { tool: { name, inputSchema: { type: "object" } } },
        };
    };
    let begun = false, given = "", last = 0;
    // Asks whoever draws the page. False where nobody does that.
    const outside = asks => {
        const event = new CustomEvent("moonship-asks", { cancelable: true, detail: JSON.stringify(asks) });
        document.dispatchEvent(event);
        return event.defaultPrevented;
    };
    const waits = new Map();
    document.addEventListener("moonship-answers", event => {
        const { id, result, error } = JSON.parse(event.detail);
        const does = waits.get(id);
        waits.delete(id);
        does?.(result, error);
    });
    const looks = () => JSON.stringify([around().theme, around().styles]);
    const asks = (id, method, params) => {
        const answer = result => tell({ jsonrpc: "2.0", id, result });
        const refuse = (code, message) => tell({ jsonrpc: "2.0", id, error: { code, message } });
        switch (method) {
            case "ui/initialize":
                given = looks();
                return answer({ protocolVersion: PROTOCOL, hostInfo: { name: "moonship", version }, hostCapabilities: { logging: {}, sandbox: {}, ...(outside({ hello: true }) ? { serverTools: {} } : {}) }, hostContext: around() });
            case "ping": return answer({});
            case "ui/request-display-mode": return answer({ mode: "inline" });
            case "tools/call": {
                const its = ++last;
                waits.set(its, (result, error) => result ? answer(result) : refuse(-32000, error || "The tool gave nothing."));
                if (typeof params?.name === "string" && outside({ id: its, tool: params.name, given: params.arguments ?? {} })) return;
                waits.delete(its);
                return refuse(-32000, NOT_HERE);
            }
            case "resources/read": case "resources/list": case "tools/list":
                return refuse(-32000, NOT_HERE);
            case "ui/open-link": return refuse(-32000, "Nothing is opened from here but a link that is pressed itself.");
            default: return refuse(-32601, `Method not found: ${method}`);
        }
    };
    const host = {
        postMessage(data) {
            if (data?.jsonrpc !== "2.0" || typeof data.method !== "string") return;
            if (data.id !== undefined && data.id !== null) return asks(data.id, data.method, data.params);
            if (data.method !== "ui/notifications/initialized" || begun) return;
            begun = true;
            told("ui/notifications/tool-input", { arguments: call.given });
            told("ui/notifications/tool-result", call.result);
        },
    };
    Object.defineProperty(window, "parent", { configurable: true, value: host });
    // The window's colors are written into this style as they change.
    const colors = document.getElementById("moonship-theme");
    const changed = () => {
        const now = looks();
        if (!begun || now === given) return;
        given = now;
        const { theme, styles } = around();
        told("ui/notifications/host-context-changed", { theme, styles });
    };
    if (colors) new MutationObserver(changed).observe(colors, { childList: true, characterData: true, subtree: true });
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", changed);
})
