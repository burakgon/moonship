import MoonshipBridge
import MoonshipLink
import SwiftUI

extension DirectDestination {
    func servers() async throws -> [DevelopmentServer] {
        let stream = try await open(.servers)
        defer { stream.close() }
        let rows = try await stream.limited(to: .seconds(6)) {
            try await stream.message([DevelopmentServer].self, maximum: 65536)
        }
        guard rows.count <= 128, Set(rows.map(\.id)).count == rows.count, rows.allSatisfy(\.valid)
        else { throw LinkFailure.invalid }
        return rows
    }
}

enum AppInventory {
    // Only the signed-in account's local LISTEN sockets. Do not collect
    // process arguments or initiate network requests to detect protocols.
    static let command = #"""
        for tool in /usr/sbin/lsof /usr/bin/lsof /sbin/lsof; do
          if test -x "$tool"; then
            "$tool" -nP -a -u "$(id -u)" -iTCP -sTCP:LISTEN -Fpcnt
            status=$?
            test "$status" = 1 && exit 0
            exit "$status"
          fi
        done
        exit 127
        """#

    struct Report: Sendable {
        let connection: UUID
        let rows: [DevelopmentServer]
        let route: DirectDestination?
    }

    @MainActor static func servers(_ host: Computer) async throws -> Report {
        guard host.canInspectServices else { throw BridgeFailure.disconnected }
        var route: DirectDestination?
        let connection = host.connectionID
        let apps: [DevelopmentServer]
        if host.directDestination?.byRoad != true, let ssh = host.ssh, ssh.active {
            var query = command
            #if DEBUG && targetEnvironment(simulator)
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                    query =
                        #"""
                        test "$MOONSHIP_RUNTIME_DIR" = "$HOME/run" || exit 1
                        test -e "$HOME/listeners" && exec cat "$HOME/listeners"
                        printf 'p1\ncPython\ntIPv4\nn127.0.0.1:%s\n' "$(cat "$HOME/preview-port")"
                        """#
                }
            #endif
            let report = try await ssh.run(query, limit: 256 << 10, seconds: 6)
            apps = try DevelopmentServer.localListeners(in: report)
        } else if let crossing = host.crossing {
            apps = try await crossing.way.servers()
        } else {
            let result = try await host.readPairedService { try await $0.servers() }
            apps = result.0
            route = result.1
        }
        try Task.checkCancellation()
        guard host.canInspectServices, host.connectionID == connection else { throw BridgeFailure.disconnected }
        return Report(connection: connection, rows: apps, route: route)
    }
}
