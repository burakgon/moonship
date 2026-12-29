// What Moonship does beside a page that stands in a chat, from before the page
// is there, in a world of its own: the page is the same, and nothing of the
// page's scripts reaches it. It keeps the page in the colors of the window, and
// tells how high the page is, that it changed, when it has come to rest, which
// way what is under the pointer can be scrolled, whether something in it takes
// what is typed, and which link somebody pressed. Of a page an MCP server
// brought (`calls`) it hands on what that asks of its server, and gives back
// what came of it (`chat/visuals/apps.js`).
((theme, calls) => {
    // The view's own document has the page in its one frame. Where no script
    // may run, it has it in the words of its body instead (`large::around`),
    // and the frame is made of them here.
    if (self === top) addEventListener("DOMContentLoaded", () => {
        const page = document.body.dataset.page;
        if (page === undefined) return;
        const frame = document.createElement("iframe");
        frame.sandbox = "allow-scripts";
        frame.srcdoc = page;
        delete document.body.dataset.page;
        document.body.append(frame);
    }, { once: true });

    // It is said in every frame there is. The page stands in the one frame of
    // the view's own document, and what it has frames for is its own matter.
    if (self === top || parent !== top) return;
    const say = what => webkit.messageHandlers.moonship.postMessage(JSON.stringify(what));

    // The style the colors stand in is there before anything of the page's
    // own, so that a script which draws with them has them from the start.
    // A page that changes that style later may.
    const paint = () => {
        const style = document.getElementById("moonship-theme");
        if (style && style.textContent !== theme) style.textContent = theme;
        return !!style;
    };
    if (!paint()) {
        const waits = new MutationObserver(() => paint() && waits.disconnect());
        waits.observe(document, { childList: true, subtree: true });
    }

    // Does `what` soon, but once in so many milliseconds at most.
    const paced = (what, every) => {
        let last = -every, waits = 0;
        return () => {
            waits ||= setTimeout(() => {
                waits = 0;
                last = performance.now();
                what();
            }, Math.max(0, last + every - performance.now()));
        };
    };

    // What of the page is higher than its view makes that scroll, and is its
    // height then. Where all of it has room, the page may be lower.
    let told = 0;
    const measure = () => {
        const html = document.documentElement, body = document.body;
        if (!html || !body) return;
        const own = Math.ceil(Math.max(html.offsetHeight, body.offsetTop + body.scrollHeight));
        const bar = innerHeight - html.clientHeight;
        // A pixel that is lost to rounding is no bar to scroll by.
        const high = (html.scrollHeight > html.clientHeight ? html.scrollHeight : own) + (bar > 4 ? bar : 0);
        if (high === told) return;
        told = high;
        say({ high, wide: innerWidth });
    };
    const measures = paced(measure, 100);

    // It rests once all of it is there and nothing changed for a moment: one
    // that never does is taken as it is a second later.
    let loaded = false, rests = 0, since = 0;
    const stirs = () => {
        if (!loaded) return;
        const now = performance.now();
        if (!rests) since = now;
        clearTimeout(rests);
        rests = setTimeout(() => {
            rests = 0;
            measure();
            say({ still: true });
        }, Math.max(0, Math.min(120, since + 1000 - now)));
    };

    // Somebody used it, or it changed by itself: a script can scroll it, too.
    const USES = ["pointerdown", "click", "input", "change", "wheel"];
    let used = false;
    const changed = paced(() => {
        say({ changed: true, used });
        used = false;
    }, 150);
    const changes = event => {
        used ||= !!event.isTrusted && USES.includes(event.type);
        changed();
        measures();
        stirs();
    };
    const hears = (types, does) => types.forEach(type => addEventListener(type, does, { capture: true, passive: true }));
    new MutationObserver(changes).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    hears([...USES, "scroll", "resize", "toggle", "load", "transitionend", "animationend"], changes);

    const begins = () => {
        measure();
        // Where the window is not on a screen nothing observes: later is told
        // by the clock.
        const sizes = new ResizeObserver(measures);
        sizes.observe(document.documentElement);
        if (document.body) sizes.observe(document.body);
        [50, 300].forEach(later => setTimeout(measure, later));
    };
    if (document.readyState === "loading") addEventListener("DOMContentLoaded", begins, { once: true });
    else begins();
    addEventListener("load", () => {
        measure();
        document.fonts.ready.then(() => {
            loaded = true;
            measure();
            stirs();
        });
    }, { once: true });

    // Up 1, down 2, left 4, right 8: what is around the place the pointer is
    // at can be scrolled that way by hand.
    const UP = 1, DOWN = 2, LEFT = 4, RIGHT = 8;
    let under = [], ways = 0;
    const scrolls = () => {
        const root = document.documentElement;
        let now = 0;
        for (const at of under) {
            if (!(at instanceof Element)) continue;
            // The view itself is scrolled by what the root says, or the body
            // for it, and unless one of them forbids that.
            const by = which => {
                const own = getComputedStyle(at)[which];
                if (at !== root) return /^(auto|scroll)$/.test(own);
                const all = own === "visible" && document.body ? getComputedStyle(document.body)[which] : own;
                return !/^(hidden|clip)$/.test(all);
            };
            if (at.scrollHeight - at.clientHeight > 1 && by("overflowY")) {
                if (at.scrollTop > 0) now |= UP;
                if (at.scrollTop + at.clientHeight < at.scrollHeight - 1) now |= DOWN;
            }
            if (at.scrollWidth - at.clientWidth > 1 && by("overflowX")) {
                if (at.scrollLeft > 0) now |= LEFT;
                if (at.scrollLeft + at.clientWidth < at.scrollWidth - 1) now |= RIGHT;
            }
        }
        if (now === ways) return;
        ways = now;
        say({ ways });
    };
    hears(["pointermove", "pointerdown"], event => {
        under = event.composedPath();
        scrolls();
    });
    hears(["scroll"], scrolls);

    const PRESSED = "button checkbox color file hidden image radio range reset submit".split(" ");
    const types = at => at instanceof Element && (at.isContentEditable || at.matches("textarea, select") || at.matches("input") && !PRESSED.includes(at.type));
    hears(["focusin"], event => say({ types: types(event.composedPath()[0]) }));
    hears(["focusout"], () => say({ types: false }));

    // How far down the page the part stands that `#name` leads to, none where
    // there is no such part. The page is as high as it is and has nothing to
    // scroll: whoever draws it goes there.
    const part = name => {
        const at = document.getElementById(name) ?? document.getElementsByName(name)[0];
        if (at) return at.getBoundingClientRect().top + scrollY;
        return /^(top)?$/i.test(name) ? 0 : null;
    };

    // A link is opened by whoever draws the page, where nothing in the page
    // took the press for itself. That is known once all have heard of it.
    hears(["click"], event => {
        const link = event.isTrusted && event.composedPath().find(at => at instanceof Element && (at.localName === "a" || at.localName === "area"));
        if (!link) return;
        const to = link.getAttribute("href") ?? link.getAttribute("xlink:href");
        setTimeout(() => {
            if (to === null || event.defaultPrevented || !URL.canParse(to, document.baseURI)) return;
            const { protocol, href, hash } = new URL(to, document.baseURI);
            if (to.startsWith("#")) {
                let name = hash.slice(1);
                try { name = decodeURIComponent(name); } catch { /* As it is written. */ }
                const at = part(name);
                return at === null ? undefined : say({ part: at });
            }
            if (protocol === "http:" || protocol === "https:") say({ open: href });
        });
    });

    // Taking it says that it is handed on. The words are the page's own: who
    // hears them looks at each.
    if (calls) document.addEventListener("moonship-asks", event => {
        const asks = typeof event.detail === "string" ? JSON.parse(event.detail) : null;
        if (!asks) return;
        event.preventDefault();
        if (!asks.hello) say({ asks });
    }, true);

    globalThis.moonship = {
        // What came of a call.
        answers(told) {
            document.dispatchEvent(new CustomEvent("moonship-answers", { detail: told }));
        },
        // The window has other colors now.
        theme(next) {
            theme = next;
            paint();
            stirs();
        },
        // What the window's own Select All asks of it.
        all() {
            document.execCommand("selectAll");
        },
    };
})
