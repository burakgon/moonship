import Darwin
import Foundation
import MoonshipLink

@main
struct MoonshipHost {
    @MainActor static func main() async {
        umask(0o077)
        signal(SIGPIPE, SIG_IGN)
        do {
            let store = HostStore.standard
            let args = Array(CommandLine.arguments.dropFirst())
            if args.isEmpty || args.first?.hasPrefix("-psn_") == true || args.first == "start"
                || args.first == "settings"
            {
                HostApplication.run(store, autostart: args.first == "start")
            } else {
                try await run(args, store: store)
            }
        } catch {
            let message = (error as? LinkFailure).map { String(describing: $0) } ?? "unavailable"
            FileHandle.standardError.write(Data("Moonship Direct · \(message)\n".utf8))
            exit(1)
        }
    }

    static func run(_ args: [String], store: HostStore) async throws {
        guard let command = args.first else { throw LinkFailure.invalid }
        switch command {
        case "configure":
            let json = FileHandle.standardInput.readData(ofLength: 8193)
            guard json.count <= 8192 else { throw LinkFailure.invalid }
            try store.configure(JSONDecoder().decode(HostStore.Settings.self, from: json))
        case "serve":
            let runtime = HostRuntime(store: store)
            try await runtime.serve()
        case "status":
            try output(store.settings())
        case "authorize":
            guard args.count == 2, let data = Data(base64Encoded: args[1]), data.count == 65 else {
                throw LinkFailure.invalid
            }
            try output(store.grant(data))
        case "members":
            try output(store.members())
        case "revoke":
            guard args.count == 2, let data = Data(base64Encoded: args[1]), data.count == 32 else {
                throw LinkFailure.invalid
            }
            try store.revoke(data)
        case "revoke-all":
            try store.revoke(nil)
        default: throw LinkFailure.invalid
        }
    }

    private static func output(_ value: some Encodable) throws {
        try FileHandle.standardOutput.write(contentsOf: JSONEncoder().encode(value))
    }
}
