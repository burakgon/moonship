// Apple and Google, as the relay talks to them. Each takes an alert for a
// phone's token and answers with what the relay says of it. What is no word
// about the phone, as a key they refuse or a fault of theirs, is a `Fault`.
import { sign } from "./signature.mjs";

/** How long each is waited for, in milliseconds: a computer waits 15 s. */
const PATIENCE = 6000;

const APPLE = { apple: "https://api.push.apple.com", "apple-test": "https://api.sandbox.push.apple.com" };
const GOOGLE = { token: "https://oauth2.googleapis.com/token", send: "https://fcm.googleapis.com/v1/projects/" };

const utf8 = new TextEncoder();

/** What went wrong, in words that hold nothing of a phone or a key: they are told to whoever asks. */
export class Fault extends Error {}

export function base64url(bytes) {
    return btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

export function unbase64(text) {
    return Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), letter => letter.charCodeAt(0));
}

/** The private key of a PEM file, its line ends real or written as \n. */
async function read(name, text, how) {
    try {
        const bytes = unbase64(text.replaceAll("\\n", "").replace(/-----[^-]+-----/g, "").replace(/\s/g, ""));
        return await crypto.subtle.importKey("pkcs8", bytes, how, true, ["sign"]);
    } catch {
        throw new Fault(`${name} holds no key that can be read.`);
    }
}

/** The words of a token that a signature follows. */
const claims = (head, body) => [head, body].map(part => base64url(utf8.encode(JSON.stringify(part)))).join(".");

/** Asks one of them, and follows it nowhere else. */
async function ask(fetch, url, request) {
    const answer = await fetch(url, { method: "POST", redirect: "manual", signal: AbortSignal.timeout(PATIENCE), ...request });
    const said = await answer.text();
    let json = {};
    try {
        json = JSON.parse(said) ?? {};
    } catch {}
    return { status: answer.status, after: Number(answer.headers.get("retry-after")) || undefined, json };
}

/**
 * Apple's service, with the push key of the team that signs the app: `key` as
 * the .p8 file has it, its `id`, the `team`, and the app's identifier.
 */
export function apple({ key, id, team, app, fetch, now }) {
    let secret;
    let token = { at: 0, text: "" };
    async function bearer() {
        // The same for each copy of the relay, and a new one every 40 minutes:
        // Apple takes one that is an hour old at most, and a new one every 20
        // minutes at most. A minute back, for a clock that is behind ours.
        const at = Math.floor((now() - 60) / 2400) * 2400;
        if (token.at !== at) {
            secret ??= read("APPLE_KEY", key, { name: "ECDSA", namedCurve: "P-256" })
                .then(key => crypto.subtle.exportKey("jwk", key))
                .then(key => unbase64(key.d));
            const words = claims({ alg: "ES256", kid: id }, { iss: team, iat: at });
            token = { at, text: `${words}.${base64url(await sign(await secret, utf8.encode(words)))}` };
        }
        return token.text;
    }
    return {
        // Its tokens are bytes: an address holds them as such.
        reads: token => (/^([0-9a-f]{2}){32,128}$/.test(token) ? Uint8Array.from(token.match(/../g), byte => parseInt(byte, 16)) : undefined),
        writes: bytes => Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join(""),
        async send(service, token, { box, mark, how, keep }) {
            const loud = how === "loud";
            const aps = {
                // What stands there if the phone cannot open the box.
                alert: { title: "Moonship", "loc-key": "News from an agent" },
                "mutable-content": 1,
                ...(loud && { sound: "default" }),
                "interruption-level": loud ? "active" : "passive"
            };
            const { status, after, json } = await ask(fetch, `${APPLE[service]}/3/device/${token}`, {
                headers: {
                    authorization: `bearer ${await bearer()}`,
                    "apns-topic": app,
                    "apns-push-type": "alert",
                    "apns-priority": how === "later" ? "5" : "10",
                    "apns-expiration": String(now() + keep),
                    "apns-collapse-id": mark
                },
                body: JSON.stringify({ aps, box })
            });
            if (status === 200) return { answer: "sent" };
            // The app is no longer there, or the token never was one.
            if (status === 410 || json.reason === "BadDeviceToken") return { answer: "gone" };
            if (json.reason === "TooManyRequests") return { answer: "slow down", after: after ?? 60 };
            throw new Fault(`Apple: ${status} ${json.reason ?? ""}`.trim());
        }
    };
}

/** Google's service, with the account of the project the Android app is in: `account` as its JSON file has it. */
export function google({ account, fetch, now }) {
    const { project_id: project, client_email: email, private_key: key } = account;
    let secret;
    let pass = { until: 0, text: "" };
    async function bearer() {
        if (pass.until <= now()) {
            secret ??= read("GOOGLE_ACCOUNT", key, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" });
            const words = claims(
                { alg: "RS256", typ: "JWT" },
                { iss: email, scope: "https://www.googleapis.com/auth/firebase.messaging", aud: GOOGLE.token, iat: now(), exp: now() + 3600 }
            );
            const signed = new Uint8Array(await crypto.subtle.sign("RSASSA-PKCS1-v1_5", await secret, utf8.encode(words)));
            const { status, json } = await ask(fetch, GOOGLE.token, {
                headers: { "content-type": "application/x-www-form-urlencoded" },
                body: new URLSearchParams({ grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion: `${words}.${base64url(signed)}` }).toString()
            });
            if (status !== 200 || typeof json.access_token !== "string") throw new Fault(`Google: ${status} ${json.error ?? ""}`.trim());
            // A new one five minutes before this one ends.
            pass = { until: now() + (Number(json.expires_in) || 0) - 300, text: json.access_token };
        }
        return pass.text;
    }
    return {
        reads: token => (/^[\w:.-]{20,4096}$/.test(token) ? utf8.encode(token) : undefined),
        writes: bytes => new TextDecoder().decode(bytes),
        async send(service, token, { box, mark, how, keep }) {
            const { status, after, json } = await ask(fetch, `${GOOGLE.send}${project}/messages:send`, {
                headers: { authorization: `Bearer ${await bearer()}`, "content-type": "application/json" },
                // Data alone, which wakes the app to open the box itself.
                body: JSON.stringify({ message: { token, data: { box, mark, how }, android: { priority: how === "later" ? "NORMAL" : "HIGH", ttl: `${keep}s` } } })
            });
            if (status === 200) return { answer: "sent" };
            const details = json.error?.details ?? [];
            const code = details.find(detail => detail.errorCode)?.errorCode;
            const never = details.some(detail => detail.fieldViolations?.some(({ field }) => field === "message.token"));
            if (code === "UNREGISTERED" || never) return { answer: "gone" };
            if (status === 429) return { answer: "slow down", after: after ?? 60 };
            // Taken back before its hour was over.
            if (status === 401) pass = { until: 0, text: "" };
            throw new Fault(`Google: ${status} ${code ?? json.error?.status ?? ""}`.trim());
        }
    };
}
