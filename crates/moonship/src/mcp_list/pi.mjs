// The servers of a person's list for one start of Pi. No value of theirs
// stands here: Pi runs Moonship for a header as it asks an address.
export default function servers(pi) {
    // This names the file for this Pi alone, and for none that it starts.
    delete process.env.MOONSHIP_PI_SERVERS;
    if (typeof pi.registerMcpServer !== "function") return;
    for (const [name, server] of Object.entries("SERVERS")) {
        // One that Pi does not take keeps none of the others from it.
        try { pi.registerMcpServer(name, server); } catch {}
    }
}
