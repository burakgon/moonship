// The relay for the alerts to a phone whose Moonship is closed, as a worker
// at Cloudflare. A computer locks each alert with a key that only the phone
// has, and hands the box to this relay, which hands it on: Apple and Google
// take one from the maker of the app alone. It can read none of them. It has
// no accounts, no database and no log: README.md says what it sees.
import { counter, relay } from "./relay.mjs";
import { Fault, apple, google, unbase64 } from "./services.mjs";

/** What it needs to be told, each a secret of the worker: README.md says where each comes from. */
const APPLE = ["APPLE_KEY", "APPLE_KEY_ID", "APPLE_TEAM_ID", "APPLE_APP"];

/** What `read` makes of a setting; what it says of one it cannot read may hold some of it, and is told to nobody. */
function setting(says, read) {
    try {
        const value = read();
        if (value) return value;
    } catch {}
    throw new Fault(says);
}

/** The relay of these settings; `fetch` and `now` are the tests' own. */
export function made(env, fetch = globalThis.fetch.bind(globalThis), now = () => Math.floor(Date.now() / 1000)) {
    const bytes = name =>
        setting(`${name} is not 32 bytes in base64.`, () => {
            const key = unbase64(env[name].trim());
            return key.length === 32 && key;
        });
    const key = bytes("RELAY_KEY");
    const before = env.RELAY_KEY_BEFORE ? bytes("RELAY_KEY_BEFORE") : undefined;
    const services = {};
    if (APPLE.some(name => env[name])) {
        for (const name of APPLE) setting(`${name} is not set.`, () => env[name].trim());
        services.apple = apple({ key: env.APPLE_KEY, id: env.APPLE_KEY_ID.trim(), team: env.APPLE_TEAM_ID.trim(), app: env.APPLE_APP.trim(), fetch, now });
        services["apple-test"] = services.apple;
    }
    if (env.GOOGLE_ACCOUNT) {
        const account = setting("GOOGLE_ACCOUNT is not the file of a service account.", () => {
            const all = JSON.parse(env.GOOGLE_ACCOUNT);
            return all.project_id && all.client_email && all.private_key && all;
        });
        services.google = google({ account, fetch, now });
    }
    return relay({ key, before, services, now, networks: env.NETWORKS ?? counter(60, now), phones: env.PHONES ?? counter(10, now) });
}

let mine;

export default {
    async fetch(request, env) {
        try {
            mine ??= made(env);
        } catch (why) {
            // To whoever sets it up: which setting is wrong.
            return Response.json({ error: why.message }, { status: 503 });
        }
        return mine(request);
    }
};
