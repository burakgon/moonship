// Apple and Google as the relay sees them, played in this process for its
// tests and for `try.mjs`: no request leaves the computer. They look at what
// they are given as the real ones do, with keys made up for the moment.
import { made } from "./worker.mjs";
import { base64url, unbase64 } from "./services.mjs";

const pem = async key => `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.exportKey("pkcs8", key)))).replace(/.{64}/g, "$&\n")}\n-----END PRIVATE KEY-----\n`;
const chance = length => crypto.getRandomValues(new Uint8Array(length));

/** What each of them says in place of taking an alert, as the relay is to read it. */
const SAYS = {
    gone: {
        apple: [410, { reason: "Unregistered", timestamp: 1 }],
        google: [404, { error: { code: 404, status: "NOT_FOUND", details: [{ errorCode: "UNREGISTERED" }] } }]
    },
    slow: {
        apple: [429, { reason: "TooManyRequests" }],
        google: [429, { error: { code: 429, status: "RESOURCE_EXHAUSTED", details: [{ errorCode: "QUOTA_EXCEEDED" }] } }]
    },
    fault: {
        apple: [500, { reason: "InternalServerError" }],
        google: [503, { error: { code: 503, status: "UNAVAILABLE", details: [{ errorCode: "UNAVAILABLE" }] } }]
    }
};

/**
 * A relay with made-up keys, `answer`; the alerts that Apple and Google `got`
 * from it; and `says`: what they say of the next ones, a word of `SAYS`,
 * "sent", "silent" for no answer, or a status with its JSON.
 */
export async function standIns({ now = () => Math.floor(Date.now() / 1000), env: more } = {}) {
    const apple = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
    const google = await crypto.subtle.generateKey({ name: "RSASSA-PKCS1-v1_5", hash: "SHA-256", modulusLength: 2048, publicExponent: Uint8Array.of(1, 0, 1) }, true, ["sign", "verify"]);
    const env = {
        RELAY_KEY: btoa(String.fromCharCode(...chance(32))),
        APPLE_KEY: await pem(apple.privateKey),
        APPLE_KEY_ID: "KEY1234567",
        APPLE_TEAM_ID: "TEAM123456",
        APPLE_APP: "com.example.app",
        GOOGLE_ACCOUNT: JSON.stringify({ project_id: "example", client_email: "relay@example.iam.gserviceaccount.com", private_key: await pem(google.privateKey) }),
        ...more
    };
    const all = { env, got: [], says: "sent", passes: 0 };
    let pass;

    /** What a signed token says, once its signature is seen to be right. */
    async function claims(token, how, key) {
        const [head, body, signature] = token.split(".");
        const right = await crypto.subtle.verify(how, key, unbase64(signature), new TextEncoder().encode(`${head}.${body}`));
        return right ? [head, body].map(part => JSON.parse(atob(part.replaceAll("-", "+").replaceAll("_", "/")))) : [{}, {}];
    }

    async function service(name, headers, token, body, takes) {
        if (!takes) return name === "google" ? [401, { error: { code: 401, status: "UNAUTHENTICATED" } }] : [403, { reason: "InvalidProviderToken" }];
        all.got.push({ to: name, token, headers, body });
        if (all.says === "silent") throw new TypeError(`no way to ${token}`);
        return Array.isArray(all.says) ? all.says : (SAYS[all.says]?.[name === "google" ? "google" : "apple"] ?? [200, {}]);
    }

    all.fetch = async (url, { method, headers, body }) => {
        const { host, pathname } = new URL(url);
        if (method !== "POST") throw new Error(method);
        const [status, json] = await (async () => {
            if (host === "api.push.apple.com" || host === "api.sandbox.push.apple.com") {
                const [head, words] = await claims(headers.authorization.replace(/^bearer /, ""), { name: "ECDSA", hash: "SHA-256" }, apple.publicKey);
                const age = now() - words.iat;
                const takes = head.alg === "ES256" && head.kid === "KEY1234567" && words.iss === "TEAM123456" && age >= 0 && age < 3600;
                return service(host === "api.push.apple.com" ? "apple" : "apple-test", headers, pathname.replace("/3/device/", ""), JSON.parse(body), takes);
            }
            if (host === "oauth2.googleapis.com") {
                const [, words] = await claims(new URLSearchParams(body).get("assertion"), "RSASSA-PKCS1-v1_5", google.publicKey);
                if (words.aud !== url || !words.scope.endsWith("firebase.messaging") || words.exp <= now()) return [400, { error: "invalid_grant" }];
                all.passes += 1;
                pass = { text: base64url(chance(24)), until: now() + 3600 };
                return [200, { access_token: pass.text, expires_in: 3599, token_type: "Bearer" }];
            }
            if (url === "https://fcm.googleapis.com/v1/projects/example/messages:send") {
                const { message } = JSON.parse(body);
                return service("google", headers, message.token, message, pass && headers.authorization === `Bearer ${pass.text}` && now() < pass.until);
            }
            // Nobody else is asked anything.
            throw new Error(`a request to ${host}`);
        })();
        return new Response(JSON.stringify(json), { status });
    };
    all.revoke = () => (pass = undefined);
    all.answer = made(env, all.fetch, now);
    return all;
}
