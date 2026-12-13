import Foundation

/// One recent local session. Counts are samples from the agent, never a
/// bill or an account total. No conversation identifiers leave the host.
public struct AgentUsage: Sendable {
    public enum Provider: String, CaseIterable, Sendable {
        case codex, claude
        public var name: String { self == .codex ? "Codex" : "Claude Code" }
    }

    public struct Sample: Decodable, Sendable {
        public let time: Int
        public let input: Int
        public let cached: Int
        public let output: Int
        public var total: Int { input + output }
    }

    public struct Window: Decodable, Sendable {
        public let time: Int
        public let minutes: Int
        public let percent: Double
        public let reset: Int?
    }

    public let samples: [Sample]
    public let windows: [Window]

    private struct Report: Decodable {
        let samples: [Sample]
        let windows: [Window]
    }

    init(decoding data: Data) throws {
        let time = 1_577_836_800...4_102_444_800
        let count = 0...1_000_000_000_000
        guard data.count <= 8192, let report = try? JSONDecoder().decode(Report.self, from: data),
            report.samples.count <= 12, report.windows.count <= 2,
            report.samples.allSatisfy({
                time.contains($0.time) && count.contains($0.input) && count.contains($0.output)
                    && (0...$0.input).contains($0.cached) && $0.total > 0
            }),
            report.windows.allSatisfy({
                time.contains($0.time) && (1...525600).contains($0.minutes)
                    && (0...100).contains($0.percent) && $0.reset.map(time.contains) != false
            })
        else { throw BridgeFailure.malformed }
        samples = report.samples
        windows = report.windows
    }

    public static func read(_ provider: Provider, on ssh: SSHSession) async throws -> Self {
        do {
            let data = try await ssh.run(command(provider), limit: 8192, seconds: 8)
            try Task.checkCancellation()
            return try Self(decoding: data)
        } catch BridgeFailure.remote {
            throw BridgeFailure.remote(
                String(localized: "Couldn’t read usage. Check Python 3 and the agent’s local files."))
        }
    }

    static func command(_ provider: Provider) -> String {
        "exec python3 -I -S -c " + Shell.quote(probe) + " " + provider.rawValue + " 2>/dev/null"
    }

    // Use only the Python standard library on the chosen computer. Read
    // bounded tails from regular files owned by the SSH user. Emit a fixed
    // numeric schema. File names, text, model names and IDs stay local.
    private static let probe =
        AgentFiles.discovery + #"""
            import datetime, math
            def tail(path, previous):
                with reader(path,previous) as f:
                    now = os.fstat(f.fileno())
                    start = max(0, now.st_size - (4 << 20))
                    f.seek(start)
                    lines = f.read(4 << 20).split(b"\n")
                    if start: lines = lines[1:]
                    return reversed(lines)

            def number(v):
                if type(v) is not int or not 0 <= v <= 10**12: raise ValueError
                return v

            def timestamp(s):
                dt = datetime.datetime.fromisoformat(s.replace("Z","+00:00"))
                if dt.tzinfo is None: raise ValueError
                t = int(dt.timestamp())
                if not 1577836800 <= t <= 4102444800: raise ValueError
                return t

            def quotas(data, t):
                if not isinstance(data,dict) or data.get("limit_id") not in (None,"codex"): return []
                rows = []
                for key in ("primary","secondary"):
                    window = data.get(key)
                    if not isinstance(window,dict): continue
                    m, u, r = (window.get(k) for k in ("window_minutes","used_percent","resets_at"))
                    if type(m) is not int or not 1 <= m <= 525600: continue
                    if type(u) not in (int,float) or not 0 <= u <= 100 or not math.isfinite(u): continue
                    if type(r) is not int or not 1577836800 <= r <= 4102444800: r = None
                    rows.append(dict(time=t,minutes=m,percent=u,reset=r))
                return rows

            def inspect(lines):
                records, windows, seen = [], [], set()
                marker = b'"token_count"' if codex else b'"usage"'
                for line in lines:
                    if len(line) > (1 << 20) or marker not in line: continue
                    try:
                        row = json.loads(line)
                        t = timestamp(row["timestamp"])
                        if codex:
                            event = row["payload"]
                            if row["type"] != "event_msg" or event["type"] != "token_count": continue
                            if not windows: windows = quotas(event.get("rate_limits"),t)
                            info = event["info"]
                            usage = info["last_token_usage"]
                            # A limits refresh may repeat the preceding sample.
                            identity = number(info["total_token_usage"]["total_tokens"])
                            cached = number(usage.get("cached_input_tokens",0))
                            inputs = number(usage["input_tokens"])
                        else:
                            if row["type"] != "assistant" or row.get("isSidechain"): continue
                            message = row["message"]
                            identity = message["id"]
                            if type(identity) is not str or not 1 <= len(identity) <= 512: continue
                            usage = message["usage"]
                            cached = number(usage.get("cache_read_input_tokens",0))
                            inputs = number(usage["input_tokens"]) + number(usage.get("cache_creation_input_tokens",0)) + cached
                        output = number(usage["output_tokens"])
                        if identity in seen or cached > number(inputs) or inputs + output == 0: continue
                        seen.add(identity)
                        records.append(dict(time=t,input=inputs,cached=cached,output=output))
                        if len(records) == 12: break
                    except (KeyError, IndexError, ValueError, TypeError, AttributeError, RecursionError, OverflowError, OSError):
                        continue
                return list(reversed(records)), windows

            samples, windows = [], []
            if os.path.isdir(root):
                for _, path, s in heapq.nlargest(6,candidates()):
                    try:
                        samples, windows = inspect(tail(path,s))
                    except OSError:
                        continue
                    if samples or windows: break
            print(json.dumps(dict(samples=samples,windows=windows),allow_nan=False))
            """#
}
