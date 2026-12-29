// `node --test relay/relay.test.mjs`: the whole relay with Apple and Google
// played in this process. No test asks the network anything.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { beforeEach, test } from "node:test";
import { counter, network } from "./relay.mjs";
import { unbase64 } from "./services.mjs";
import { sign } from "./signature.mjs";
import { standIns } from "./stand-ins.mjs";
import worker, { made } from "./worker.mjs";

const TOKEN = "0fa1".repeat(16);
const DROID = `dRoid-token:${"APA91b_x-".repeat(15)}`;
const MARK = "5a".repeat(16);
const DAY = 24 * 3600;
const BOXES = JSON.parse(readFileSync(new URL("../crates/moonship/tests/alerts/boxes.json", import.meta.url))).boxes.map(({ box }) => box);
const [SMALL, , LARGE] = [724, 1404, 2772].map(length => BOXES.find(box => box.length === length));

let time;
let all;
// Nobody's word is written down, whatever happens: every test looks for it.
for (const name of ["log", "info", "warn", "error", "debug", "trace"]) console[name] = () => assert.fail("the relay wrote something down");
globalThis.fetch = () => assert.fail("a request left the computer");

beforeEach(async () => {
    time = 1_800_000_000;
    all = await standIns({ now: () => time });
});

/** Asks a relay: its status and its JSON. */
async function ask(path, json, { from = "192.0.2.7", relay = all.answer, ...more } = {}) {
    const answer = await relay(new Request(`https://relay.example${path}`, { method: "POST", headers: { "cf-connecting-ip": from }, body: typeof json === "string" ? json : JSON.stringify(json), ...more }));
    assert.equal(answer.headers.get("cache-control"), "no-store");
    return { status: answer.status, ...(await answer.json()) };
}

const address = async (service = "apple", token = service === "google" ? DROID : TOKEN) => (await ask("/v1/address", { for: service, token }, { from: `198.51.100.${Math.floor(Math.random() * 250)}` })).address;
const alert = (address, more) => ({ address, box: SMALL, mark: MARK, how: "loud", keep: DAY, ...more });

test("an address holds the token and shows nothing of it", async () => {
    const given = await ask("/v1/address", { for: "apple", token: TOKEN });
    assert.deepEqual([given.status, given.answer, given.until], [200, "address", time + 90 * DAY]);
    assert.match(given.address, /^[\w-]{16,6000}$/);
    const bytes = Buffer.from(given.address, "base64url");
    assert.ok(!bytes.includes(Buffer.from(TOKEN, "hex")) && !given.address.includes(TOKEN));
    // Another one each time, of the same phone too.
    assert.notEqual(given.address, await address());
    // The longest one that Google may give fits what a computer takes.
    const longest = await address("google", "x".repeat(4096));
    assert.ok(longest.length <= 6000, `${longest.length}`);
    for (const bad of [{}, { for: "apple" }, { for: "nobody", token: TOKEN }, { for: "apple", token: DROID }, { for: "apple", token: "0f" }, { for: "apple", token: TOKEN.toUpperCase() }, { for: "google", token: "two words, and a sign!" }, { for: "google", token: ["x"] }, { for: "constructor", token: TOKEN }]) {
        const refused = await ask("/v1/address", bad);
        assert.deepEqual([refused.status, typeof refused.error], [400, "string"], JSON.stringify(bad));
    }
});

test("Apple is given the box as it came, under words that say nothing", async () => {
    for (const service of ["apple", "apple-test"]) {
        const to = await address(service);
        for (const [how, sound, level, priority] of [["loud", "default", "active", "10"], ["quiet", undefined, "passive", "10"], ["later", undefined, "passive", "5"]]) {
            assert.deepEqual(await ask("/v1/send", alert(to, { how, box: LARGE })), { status: 200, answer: "sent" });
            const got = all.got.pop();
            assert.deepEqual([got.to, got.token], [service, TOKEN]);
            const { authorization, ...headers } = got.headers;
            assert.deepEqual(headers, {
                "apns-topic": "com.example.app",
                "apns-push-type": "alert",
                "apns-priority": priority,
                "apns-expiration": String(time + DAY),
                "apns-collapse-id": MARK
            });
            assert.deepEqual(got.body, {
                aps: { alert: { title: "Moonship", "loc-key": "News from an agent" }, "mutable-content": 1, ...(sound && { sound }), "interruption-level": level },
                box: LARGE
            });
            // Apple takes 4 KiB.
            assert.ok(JSON.stringify(got.body).length <= 4096);
        }
    }
});

test("Google is given the box as data that wakes the app", async () => {
    const to = await address("google");
    for (const [how, priority] of [["loud", "HIGH"], ["quiet", "HIGH"], ["later", "NORMAL"]]) {
        assert.equal((await ask("/v1/send", alert(to, { how, box: LARGE }))).answer, "sent");
        const { to: service, body } = all.got.pop();
        assert.equal(service, "google");
        assert.deepEqual(body, { token: DROID, data: { box: LARGE, mark: MARK, how }, android: { priority, ttl: "86400s" } });
        assert.ok(JSON.stringify(body).length <= 4096);
    }
    // One pass serves until it ends, and one taken back is asked for anew.
    assert.equal(all.passes, 1);
    time += 3400;
    assert.equal((await ask("/v1/send", alert(to))).answer, "sent");
    assert.equal(all.passes, 2);
    all.revoke();
    assert.deepEqual(await ask("/v1/send", alert(to)), { status: 502, error: "Google: 401 UNAUTHENTICATED" });
    assert.equal((await ask("/v1/send", alert(to))).answer, "sent");
});

test("every box that a computer locks goes through, and nothing of another size", async () => {
    const to = await address();
    for (const box of new Set(BOXES)) {
        time += 60;
        assert.equal((await ask("/v1/send", alert(to, { box }))).answer, "sent");
    }
    assert.equal(all.got.length, new Set(BOXES).size);
});

/** Every way to write an address: some bits of its last letter may say nothing. */
const spellings = address => Array.from("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", letter => address.slice(0, -1) + letter).filter(text => Buffer.compare(unbase64(text), unbase64(address)) === 0);

test("an address that no key of the relay opens is no answer, and nobody is asked", async () => {
    const real = await address();
    const other = await standIns({ now: () => time });
    const theirs = (await ask("/v1/address", { for: "apple", token: TOKEN }, { relay: other.answer })).address;
    const flipped = Array.from(real, (letter, at) => real.slice(0, at) + (letter === "A" ? "B" : "A") + real.slice(at + 1));
    const forged = [...flipped.filter(text => !unbase64(text).every((byte, at) => byte === unbase64(real)[at])), theirs, real.slice(0, -4), `${real}AAAA`, `${real}A`, "A".repeat(16), "A".repeat(6000)];
    assert.ok(forged.length > 80);
    // At `ended` a computer would forget the phone.
    for (const [at, address] of forged.entries()) {
        assert.deepEqual(await ask("/v1/send", alert(address), { from: `10.0.${at}.1` }), { status: 503, error: "No key of this relay opens that address." }, address);
    }
    assert.equal(all.got.length + other.got.length, 0);
});

test("an address ends after ninety days", async () => {
    const to = await address();
    time += 90 * DAY - 1;
    assert.equal((await ask("/v1/send", alert(to))).answer, "sent");
    time += 1;
    assert.equal((await ask("/v1/send", alert(to))).answer, "ended");
    assert.equal(all.got.length, 1);
});

test("the relay's key can be changed, and the addresses given before stay good until they end", async () => {
    const to = await address();
    const next = { ...all.env, RELAY_KEY: Buffer.alloc(32, 9).toString("base64") };
    const both = made({ ...next, RELAY_KEY_BEFORE: all.env.RELAY_KEY }, all.fetch, () => time);
    assert.equal((await ask("/v1/send", alert(to), { relay: both })).answer, "sent");
    const anew = (await ask("/v1/address", { for: "apple", token: TOKEN }, { relay: both })).address;
    const alone = made(next, all.fetch, () => time);
    assert.equal((await ask("/v1/send", alert(anew), { relay: alone })).answer, "sent");
    // One given before that is no ended one, also where the wrong key was
    // set: with the right one it is good again, until its days are over.
    const lost = await ask("/v1/send", alert(to), { relay: alone });
    assert.deepEqual([lost.status, lost.answer], [503, undefined]);
    assert.equal((await ask("/v1/send", alert(to), { relay: both })).answer, "sent");
    time += 90 * DAY;
    for (const address of [to, anew]) assert.equal((await ask("/v1/send", alert(address), { relay: both })).answer, "ended");
});

test("what Apple and Google say of a phone is one of four answers, and what they say of us is none", async () => {
    const [apple, google] = [await address(), await address("google")];
    const token = { code: 400, status: "INVALID_ARGUMENT", details: [{ fieldViolations: [{ field: "message.token", description: "x" }] }, { errorCode: "INVALID_ARGUMENT" }] };
    for (const [to, says, answer] of [
        [apple, "gone", { status: 200, answer: "gone" }],
        [apple, [410, { reason: "ExpiredToken" }], { status: 200, answer: "gone" }],
        [apple, [400, { reason: "BadDeviceToken" }], { status: 200, answer: "gone" }],
        [apple, "slow", { status: 200, answer: "slow down", after: 60 }],
        [apple, "fault", { status: 502, error: "Apple: 500 InternalServerError" }],
        // A fault of the relay's is no phone that went away.
        [apple, [403, { reason: "InvalidProviderToken" }], { status: 502, error: "Apple: 403 InvalidProviderToken" }],
        [apple, [429, { reason: "TooManyProviderTokenUpdates" }], { status: 502, error: "Apple: 429 TooManyProviderTokenUpdates" }],
        [apple, [400, { reason: "DeviceTokenNotForTopic" }], { status: 502, error: "Apple: 400 DeviceTokenNotForTopic" }],
        [apple, [302, "<html>"], { status: 502, error: "Apple: 302" }],
        [apple, "silent", { status: 502, error: "Apple or Google did not answer." }],
        [google, "gone", { status: 200, answer: "gone" }],
        [google, [400, { error: token }], { status: 200, answer: "gone" }],
        [google, "slow", { status: 200, answer: "slow down", after: 60 }],
        [google, "fault", { status: 502, error: "Google: 503 UNAVAILABLE" }],
        [google, [400, { error: { code: 400, status: "INVALID_ARGUMENT" } }], { status: 502, error: "Google: 400 INVALID_ARGUMENT" }],
        [google, [404, null], { status: 502, error: "Google: 404" }],
        [google, "silent", { status: 502, error: "Apple or Google did not answer." }]
    ]) {
        time += 60;
        all.says = says;
        assert.deepEqual(await ask("/v1/send", alert(to)), answer);
    }
});

test("an address is rung ten times a minute, and a network asks sixty times", async () => {
    const [to, other] = [await address(), await address()];
    for (let n = 0; n < 10; n++) assert.equal((await ask("/v1/send", alert(to))).answer, "sent");
    time += 17;
    const slow = await ask("/v1/send", alert(to), { from: "203.0.113.9" });
    assert.deepEqual([slow.answer, slow.after], ["slow down", 60 - (time % 60)]);
    assert.ok(slow.after >= 1 && slow.after <= 60);
    assert.equal(all.got.length, 10);
    assert.equal((await ask("/v1/send", alert(other))).answer, "sent", "another phone is not held up");
    time += slow.after;
    assert.equal((await ask("/v1/send", alert(to))).answer, "sent");
    // One house has more addresses than anyone can count.
    const house = n => `2001:db8:1:2:${n.toString(16)}::1`;
    for (let n = 0; n < 60; n++) assert.equal((await ask("/v1/address", { for: "apple", token: TOKEN }, { from: house(n) })).answer, "address");
    assert.equal((await ask("/v1/address", { for: "apple", token: TOKEN }, { from: house(61) })).answer, "slow down");
    assert.equal((await ask("/v1/send", alert(other), { from: house(62) })).answer, "slow down");
    assert.equal((await ask("/v1/address", { for: "apple", token: TOKEN }, { from: "2001:db8:1:3::1" })).answer, "address");
    for (const [from, is] of [["192.0.2.7", "192.0.2.7"], ["::ffff:192.0.2.7", "192.0.2.7"], ["2001:db8::1", "2001:db8:0:0"], ["2001:0DB8:0:0:1:2:3:4", "2001:db8:0:0"], ["::1", "0:0:0:0"], ["", ""]]) {
        assert.equal(network(from), is, from);
    }
    // What it counts is let go of by the minute, and never grows without end.
    const count = counter(1, () => time);
    for (let n = 0; n < 25_000; n++) assert.ok((await count.limit({ key: `${n}` })).success);
    assert.ok(!(await count.limit({ key: "24999" })).success);
});

test("an address is one, however its last letter is written", async () => {
    for (const [token, ways] of [[DROID, 16], [`${DROID}x`, 4], [`${DROID}xx`, 1]]) {
        time += 60;
        const all = spellings(await address("google", token));
        assert.equal(all.length, ways);
        for (let n = 0; n < 10; n++) assert.equal((await ask("/v1/send", alert(all[n % ways]))).answer, "sent");
        for (const address of all) assert.equal((await ask("/v1/send", alert(address))).answer, "slow down", address);
    }
});

test("what is no request of ours is refused, and nobody is asked", async () => {
    const to = await address();
    for (const more of [{ address: undefined }, { address: "short" }, { address: "a b c d e f g h i j" }, { address: 5 }, { box: undefined }, { box: SMALL.slice(4) }, { box: "!".repeat(724) }, { mark: "5A".repeat(16) }, { mark: "x" }, { how: "now" }, { keep: -1 }, { keep: 1.5 }, { keep: "60" }, { keep: 29 * DAY }]) {
        const refused = await ask("/v1/send", alert(to, more));
        assert.deepEqual([refused.status, typeof refused.error], [400, "string"], JSON.stringify(more).slice(0, 80));
    }
    for (const body of ["", "{", "null", "5", '"text"', "\u0000", JSON.stringify(alert(to, { more: "x".repeat(8192) }))]) {
        assert.equal((await ask("/v1/send", body)).status, 400, body.slice(0, 40));
    }
    for (const [path, more] of [["/", {}], ["/v1/send/", {}], ["/v1/constructor", {}], ["/v1/send", { method: "PUT" }], ["/v1/send", { method: "GET", body: undefined }]]) {
        assert.equal((await ask(path, alert(to), more)).status, 404, path);
    }
    assert.equal(all.got.length, 0);
});

test("a signature is the one of RFC 6979, and the platform takes each", async () => {
    // The key and the examples of its part A.2.5, with SHA-256.
    const d = Buffer.from("c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721", "hex");
    const words = text => new TextEncoder().encode(text);
    for (const [text, signature] of [
        ["sample", "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8"],
        ["test", "f1abb023518351cd71d881567b1ea663ed3efcf6c5132b354f28d3b0b7d38367019f4113742a2b14bd25926b49c649155f267e60d3814b4c0cc84250e46f0083"]
    ]) {
        assert.equal(Buffer.from(await sign(d, words(text))).toString("hex"), signature);
    }
    const point = Buffer.from("0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299", "hex");
    const key = await crypto.subtle.importKey("raw", point, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
    // Enough that some begin with a zero.
    for (let n = 0; n < 600; n++) {
        const signature = await sign(d, words(`${n}`));
        assert.ok(signature.length === 64 && (await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, key, signature, words(`${n}`))), `${n}`);
    }
});

test("every copy of the relay shows Apple the same key token, and a new one every forty minutes", async () => {
    const copies = [all.answer, made(all.env, all.fetch, () => time), made(all.env, all.fetch, () => time)];
    const to = await address();
    const shown = new Map();
    for (let minute = 0; minute < 200; minute++, time += 60) {
        assert.equal((await ask("/v1/send", alert(to), { relay: copies[minute % 3] })).answer, "sent", `minute ${minute}`);
        const token = all.got.pop().headers.authorization;
        const [first] = shown.get(token) ?? [minute];
        shown.set(token, [first, minute]);
    }
    assert.ok(shown.size <= 6, `${shown.size}`);
    // One that is over does not come again.
    const spans = [...shown.values()];
    assert.ok(spans.every(([first], at) => at === 0 || first === spans[at - 1][1] + 1));
});

test("a worker says which setting is wrong, and nothing of what it holds", async () => {
    const good = all.env;
    for (const [env, says] of [
        [{}, "RELAY_KEY is not 32 bytes in base64."],
        [{ RELAY_KEY: "secret words" }, "RELAY_KEY is not 32 bytes in base64."],
        [{ ...good, RELAY_KEY_BEFORE: "c2hvcnQ=" }, "RELAY_KEY_BEFORE is not 32 bytes in base64."],
        [{ ...good, APPLE_TEAM_ID: undefined }, "APPLE_TEAM_ID is not set."],
        [{ ...good, GOOGLE_ACCOUNT: "secret words" }, "GOOGLE_ACCOUNT is not the file of a service account."]
    ]) {
        const answer = await worker.fetch(new Request("https://relay.example/v1/send", { method: "POST", body: "{}" }), env);
        assert.deepEqual([answer.status, await answer.json()], [503, { error: says }]);
    }
    for (const [name, service] of [["APPLE_KEY", "apple"], ["GOOGLE_ACCOUNT", "google"]]) {
        const wrong = name === "APPLE_KEY" ? "secret words" : JSON.stringify({ ...JSON.parse(good[name]), private_key: "secret words" });
        const relay = made({ ...good, [name]: wrong }, all.fetch, () => time);
        assert.deepEqual(await ask("/v1/send", alert(await address(service)), { relay }), { status: 502, error: `${name} holds no key that can be read.` });
    }
    // With Apple's keys alone it has no address for a phone of Google's.
    const relay = made({ ...good, GOOGLE_ACCOUNT: undefined }, all.fetch, () => time);
    assert.deepEqual(await ask("/v1/address", { for: "google", token: DROID }, { relay }), { status: 503, error: "This relay has no key for google." });
    // An address given while it had one stays good: a computer that heard
    // `ended` would forget the phone.
    assert.deepEqual(await ask("/v1/send", alert(await address("google")), { relay }), { status: 503, error: "This relay has no key for google." });
    assert.equal((await ask("/v1/address", { for: "apple", token: TOKEN }, { relay })).answer, "address");
});

test("a worker counts with what Cloudflare counts with, which is told no address", async () => {
    const asked = { PHONES: [], NETWORKS: [] };
    const binding = name => ({ limit: async ({ key }) => (asked[name].push(key), { success: asked[name].length < 3 }) });
    const relay = made({ ...all.env, PHONES: binding("PHONES"), NETWORKS: binding("NETWORKS") }, all.fetch, () => time);
    const to = await address();
    for (const answer of ["sent", "sent", "slow down"]) assert.equal((await ask("/v1/send", alert(to), { relay })).answer, answer);
    assert.deepEqual(asked.NETWORKS, ["192.0.2.7", "192.0.2.7", "192.0.2.7"]);
    assert.ok(asked.PHONES.length === 2 && asked.PHONES.every(key => key.length === 43 && !to.includes(key)));
    // Its settings name both, with the numbers that the relay promises, and
    // nothing is written down there either.
    const settings = readFileSync(new URL("./wrangler.toml", import.meta.url), "utf8");
    for (const [name, limit] of [["PHONES", 10], ["NETWORKS", 60]]) {
        assert.match(settings, new RegExp(`\\[\\[ratelimits\\]\\]\\nname = "${name}"\\nnamespace_id = "\\d"\\nsimple = \\{ limit = ${limit}, period = 60 \\}`));
    }
    assert.match(settings, /\[observability\]\nenabled = false/);
    assert.doesNotMatch(settings, /account_id|route/);
    for (const file of ["worker.mjs", "relay.mjs", "services.mjs", "signature.mjs"]) {
        assert.doesNotMatch(readFileSync(new URL(file, import.meta.url), "utf8"), /console|waitUntil|\.put\(|caches/, file);
    }
});
