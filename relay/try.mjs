// The relay on this computer, with Apple and Google played by `stand-ins.mjs`:
// to see what a phone would be given, and what the relay says, with no
// account and no request to anyone. `node relay/try.mjs [PORT]`.
//
// Typed into it, "gone", "slow", "fault" and "silent" are what Apple and
// Google say from then on, and "sent" that they take them again.
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { standIns } from "./stand-ins.mjs";

const all = await standIns();

const server = createServer(async (request, response) => {
    const parts = [];
    for await (const part of request) parts.push(part);
    const before = all.got.length;
    const answer = await all.answer(
        new Request(`http://localhost${request.url}`, {
            method: request.method,
            headers: { "cf-connecting-ip": request.socket.remoteAddress },
            body: parts.length ? Buffer.concat(parts) : undefined
        })
    );
    const said = await answer.text();
    console.log(`${request.method} ${request.url} ${answer.status} ${said}`);
    for (const { to, token, headers, body } of all.got.slice(before)) {
        console.log(`${to} ${token}${headers["apns-collapse-id"] ? ` in place of ${headers["apns-collapse-id"]}` : ""}`);
        console.log(JSON.stringify(body));
    }
    response.writeHead(answer.status, Object.fromEntries(answer.headers)).end(said);
});

server.listen(Number(process.argv[2]) || 0, "127.0.0.1", () => console.log(`relay http://127.0.0.1:${server.address().port}`));
createInterface({ input: process.stdin }).on("line", line => {
    all.says = line.trim() || "sent";
    console.log(`Apple and Google: ${all.says}`);
});
