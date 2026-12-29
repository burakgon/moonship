// A signature that comes out the same wherever it is made: ECDSA on P-256
// with SHA-256, the number that each signature takes only once drawn from the
// key and the words as RFC 6979 has it, and not by chance.
//
// Apple takes a new key token of a team every 20 minutes at most. The relay
// runs in many copies that share no memory and keep nothing. So made, the
// same words give the very same token in each of them, and none has to ask
// another for it. The platform signs with a number drawn by chance, which
// would give another token from each. It does all the work on the curve here
// too: a secret shared with the curve's own point is what a signature needs
// of it.

/** How many points the curve has. */
const N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;

const bytesOf = hex => Uint8Array.from(hex.match(/../g), byte => parseInt(byte, 16));

/** The curve's own point, and what stands before a private number in PKCS #8. */
const POINT = bytesOf("046b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c2964fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5");
const BEFORE = bytesOf("3041020100301306072a8648ce3d020106082a8648ce3d030107042730250201010420");

const number = bytes => bytes.reduce((all, byte) => (all << 8n) | BigInt(byte), 0n);
const bytes = number => bytesOf(number.toString(16).padStart(64, "0"));

/** One divided by a number, by the count of points. */
function inverse(a) {
    let [low, high, x, y] = [a % N, N, 1n, 0n];
    while (low > 1n) {
        const times = high / low;
        [low, high, x, y] = [high - times * low, low, y - times * x, x];
    }
    return ((x % N) + N) % N;
}

async function hmac(key, ...parts) {
    const by = await crypto.subtle.importKey("raw", key, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    return new Uint8Array(await crypto.subtle.sign("HMAC", by, Uint8Array.from(parts.flatMap(part => [...part]))));
}

/** Where the curve's own point comes to, taken so many times: its x. */
async function across(once) {
    const curve = { name: "ECDH", namedCurve: "P-256" };
    const mine = await crypto.subtle.importKey("pkcs8", Uint8Array.from([...BEFORE, ...once]), curve, false, ["deriveBits"]);
    const theirs = await crypto.subtle.importKey("raw", POINT, curve, false, []);
    return number(new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: theirs }, mine, 256)));
}

/** The signature of `words` under the private key `d`, 32 bytes: 64 bytes. */
export async function sign(d, words) {
    const hash = number(new Uint8Array(await crypto.subtle.digest("SHA-256", words))) % N;
    let v = new Uint8Array(32).fill(1);
    let k = new Uint8Array(32);
    for (const step of [0, 1]) {
        k = await hmac(k, v, [step], d, bytes(hash));
        v = await hmac(k, v);
    }
    for (;;) {
        v = await hmac(k, v);
        const once = number(v);
        if (once > 0n && once < N) {
            const r = (await across(v)) % N;
            // Both sides times a number by chance, so that how long the sum
            // takes says nothing of the key.
            const blind = number(crypto.getRandomValues(new Uint8Array(31))) + 1n;
            const s = (inverse((once * blind) % N) * (((hash + r * number(d)) * blind) % N)) % N;
            if (r !== 0n && s !== 0n) return Uint8Array.from([...bytes(r), ...bytes(s)]);
        }
        k = await hmac(k, v, [0]);
        v = await hmac(k, v);
    }
}
