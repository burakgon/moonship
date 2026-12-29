// The relay itself: two requests, whoever runs it. An address is a phone's
// token locked with a key that only the relay has, so that the relay can keep
// nothing and still know where an alert goes, and nobody who holds an address
// can read the token in it or make up another.
import { Fault, base64url, unbase64 } from "./services.mjs";

/** How long an address is good for, in seconds: 90 days. */
const LASTS = 90 * 24 * 3600;
/** The largest request, in bytes. */
const LARGEST = 8 * 1024;
/** How long the three sizes of a box are in base64. */
const BOXES = [724, 1404, 2772];
const SERVICES = ["apple", "apple-test", "google"];
const VERSION = 1;

const say = (status, json) => new Response(JSON.stringify(json), { status, headers: { "content-type": "application/json", "cache-control": "no-store" } });
const refuse = error => say(400, { error });

/** Counts in the memory of this copy, by the minute. */
export function counter(most, now) {
    let minute;
    let counts;
    return {
        async limit({ key }) {
            const at = Math.floor(now() / 60);
            // It never grows without end, whoever asks.
            if (at !== minute || counts.size >= 10_000) [minute, counts] = [at, new Map()];
            counts.set(key, (counts.get(key) ?? 0) + 1);
            return { success: counts.get(key) <= most };
        }
    };
}

/** The network a request came from: of an IPv6 address its first half, as one house has the whole of the second. */
export function network(address) {
    if (!address.includes(":")) return address;
    if (address.includes(".")) return address.slice(address.lastIndexOf(":") + 1);
    const [first, last] = address.split("::").map(half => half.split(":").filter(Boolean));
    const all = last ? [...first, ...Array(Math.max(0, 8 - first.length - last.length)).fill("0"), ...last] : first;
    return all.slice(0, 4).map(part => parseInt(part, 16).toString(16)).join(":");
}

/** The JSON object of a request, if it is one and no larger than one may be. */
async function read(request) {
    const reader = request.body?.getReader();
    const parts = [];
    for (let size = 0; reader; ) {
        const { done, value } = await reader.read();
        if (done) break;
        size += value.length;
        if (size > LARGEST) return void (await reader.cancel());
        parts.push(...value);
    }
    try {
        const json = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(parts)));
        return json && typeof json === "object" ? json : undefined;
    } catch {
        return undefined;
    }
}

/**
 * A relay with its key of 32 bytes, the one it had `before` if that was
 * changed, the `services` it has keys for, and what counts the requests of a
 * network and the alerts to an address.
 */
export function relay({ key, before, services, now, networks, phones }) {
    const keys = [key, before].filter(Boolean).map(bytes => crypto.subtle.importKey("raw", bytes, "AES-GCM", false, ["encrypt", "decrypt"]));

    /** No answer, for a service this relay was given no key for. */
    const keyless = service => say(503, { error: `This relay has no key for ${service}.` });

    /** `slow down`, until the minute is over. */
    const slow = () => say(200, { answer: "slow down", after: 60 - (now() % 60) });

    async function address({ for: service, token }) {
        if (!SERVICES.includes(service)) return refuse("for: apple, apple-test or google");
        if (!services[service]) return keyless(service);
        const bytes = typeof token === "string" ? services[service].reads(token) : undefined;
        if (!bytes) return refuse("token: not one of theirs");
        const until = now() + LASTS;
        const text = new Uint8Array(5 + bytes.length);
        text[0] = SERVICES.indexOf(service);
        new DataView(text.buffer).setUint32(1, until);
        text.set(bytes, 5);
        const iv = crypto.getRandomValues(new Uint8Array(12));
        const locked = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: Uint8Array.of(VERSION) }, await keys[0], text);
        return say(200, { answer: "address", address: base64url([VERSION, ...iv, ...new Uint8Array(locked)]), until });
    }

    /**
     * Where an address leads to and until when, if a key of this relay opens
     * it; with the bytes it is, as letters say the same ones in several ways.
     */
    async function open(address) {
        // One letter more than whole bytes take is no address either.
        const bytes = address.length % 4 === 1 ? [] : unbase64(address);
        if (bytes[0] !== VERSION) return undefined;
        for (const key of keys) {
            const how = { name: "AES-GCM", iv: bytes.subarray(1, 13), additionalData: bytes.subarray(0, 1) };
            const text = await crypto.subtle.decrypt(how, await key, bytes.subarray(13)).catch(() => undefined);
            if (text) return { bytes, service: SERVICES[new Uint8Array(text)[0]], until: new DataView(text).getUint32(1), token: new Uint8Array(text, 5) };
        }
        return undefined;
    }

    async function send({ address, box, mark, how, keep }) {
        if (typeof address !== "string" || !/^[\w-]{16,6000}$/.test(address)) return refuse("address: a line of letters");
        if (typeof box !== "string" || !BOXES.includes(box.length) || !/^[A-Za-z0-9+/]+={0,2}$/.test(box)) return refuse("box: of one of the three sizes, in base64");
        if (typeof mark !== "string" || !/^[0-9a-f]{32}$/.test(mark)) return refuse("mark: 32 hex digits");
        if (!["loud", "quiet", "later"].includes(how)) return refuse("how: loud, quiet or later");
        if (!Number.isInteger(keep) || keep < 0 || keep > 28 * 24 * 3600) return refuse("keep: seconds, 28 days at most");
        const to = await open(address);
        // Not `ended`, at which a computer forgets the phone: with a wrong
        // key set here, every good address is one of these.
        if (!to) return say(503, { error: "No key of this relay opens that address." });
        if (now() >= to.until) return say(200, { answer: "ended" });
        const service = services[to.service];
        // The address is good: a computer that heard `ended` would forget it.
        if (!service) return keyless(to.service);
        const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", to.bytes));
        if (!(await phones.limit({ key: base64url(hash) })).success) return slow();
        return say(200, await service.send(to.service, service.writes(to.token), { box, mark, how, keep }));
    }

    return async function answer(request) {
        const ask = { "/v1/address": address, "/v1/send": send }[new URL(request.url).pathname];
        if (!ask || request.method !== "POST") return say(404, { error: "POST /v1/address or /v1/send" });
        if (!(await networks.limit({ key: network(request.headers.get("cf-connecting-ip") ?? "") })).success) return slow();
        const json = await read(request);
        if (!json) return refuse("a JSON object, 8 KiB at most");
        try {
            return await ask(json);
        } catch (why) {
            // Nobody writes it down: whoever sets the relay up reads here
            // what Apple or Google do not like of it.
            return say(502, { error: why instanceof Fault ? why.message : "Apple or Google did not answer." });
        }
    };
}
