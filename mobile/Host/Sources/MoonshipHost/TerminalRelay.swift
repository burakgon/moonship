import Darwin
import Foundation
import MoonshipLink

/// A verified client can reach exactly the same local Bridge as the
/// desktop. No executable, arguments or environment come from the network.
struct TerminalRelay: Sendable {
    let executable: URL
    let environment: [String: String]
    let directory: URL

    static func installed() throws -> Self {
        #if DEBUG
            if let dir = HostStore.fixtureDirectory {
                let env = ProcessInfo.processInfo.environment
                guard let bin = env["MS_TEST_BIN"], !bin.isEmpty else { throw LinkFailure.invalid }
                return Self(
                    executable: URL(filePath: bin),
                    environment: env.merging(["HOME": dir.path, "SHELL": "/bin/sh"]) { _, new in new }, directory: dir)
            }
        #endif
        let home = FileManager.default.homeDirectoryForCurrentUser
        let bundled = Bundle.main.bundleIdentifier == "com.bgnresearch.moonship" ? Bundle.main.executableURL?.path : nil
        let candidates =
            [bundled].compactMap { $0 } + [
                "/Applications/Moonship.app/Contents/MacOS/moonship",
                home.appending(path: "Applications/Moonship.app/Contents/MacOS/moonship").path,
                home.appending(path: ".local/bin/moonship").path, "/usr/local/bin/moonship",
            ]
        guard let path = candidates.first(where: FileManager.default.isExecutableFile(atPath:)) else {
            throw LinkFailure.unavailable
        }
        return Self(
            executable: URL(fileURLWithPath: path), environment: environment(of: ProcessInfo.processInfo.environment),
            directory: home)
    }

    /// What the Bridge is told of where things are: as this window, which
    /// may have been opened from a shell that has them elsewhere, so that a
    /// phone reaches the Terminals the window shows and never others.
    static func environment(of window: [String: String]) -> [String: String] {
        let places = [
            "HOME", "USER", "LOGNAME", "LANG", "LC_CTYPE", "TMPDIR", "SHELL", "SSH_AUTH_SOCK",
            "MOONSHIP_RUNTIME_DIR", "MOONSHIP_RESTORE", "MOONSHIP_SETTINGS",
        ]
        var env = window.filter { places.contains($0.key) }
        env["PATH"] = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin"
        return env
    }

    func serve(_ stream: DirectStream, resume: Bool = false) async throws {
        let proof: Data?
        if resume {
            proof = try await stream.limited(to: .seconds(3)) { try await stream.read(count: 36) }
        } else {
            proof = nil
        }
        try await relay(stream, files: false, proof: proof)
    }

    /// The account's existing terminal grant includes file operations.
    /// Use the system SFTP implementation on binary pipes with no SSH
    /// daemon, network port, remote command, environment or path argument.
    func files(_ stream: DirectStream) async throws {
        try await relay(stream, files: true, proof: nil)
    }

    private func relay(_ stream: DirectStream, files: Bool, proof: Data?) async throws {
        let process = Process()
        let incoming = Pipe()
        let outgoing = Pipe()
        let input = incoming.fileHandleForWriting
        let output = outgoing.fileHandleForReading
        if files {
            process.executableURL = URL(filePath: "/usr/libexec/sftp-server")
            process.arguments = [
                "-u", "077", "-p",
                "open,close,read,write,lstat,fstat,fsetstat,opendir,readdir,remove,mkdir,realpath,stat,rename,posix-rename,fsync",
            ]
        } else {
            process.executableURL = executable
            process.arguments = ["bridge", "serve"]
        }
        process.standardInput = incoming
        process.standardOutput = outgoing
        process.standardError = FileHandle.nullDevice
        process.currentDirectoryURL = directory
        process.environment =
            files
            ? ["HOME": directory.path, "PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8"] : environment
        try process.run()
        defer {
            try? input.close()
            try? output.close()
            if process.isRunning { process.terminate() }
        }

        // A client may include only its two read subscriptions with a
        // resume. Verify the installation and Keeper *here*, before any
        // client data is copied into the process. The viewer checks again.
        if let proof {
            let greeting = try await Self.io { try Self.greeting(output) }
            if greeting.starts(with: "MOONKP01".utf8) {
                try await stream.send(Data([1]) + stream.terminalOutput(greeting))
                return
            }
            guard greeting == proof else {
                let code: UInt8 = greeting.prefix(24) == proof.prefix(24) ? 2 : 3
                try await stream.reply(Data([code]))
                return
            }
            try await stream.send(Data([1]) + stream.terminalOutput(greeting))
        } else {
            try await stream.confirm()
        }
        // Block on the pipe only on a dispatch worker, never on Swift's
        // cooperative executor. Await consumption before reading more.
        try await withThrowingTaskGroup(of: Void.self) { group in
            group.addTask {
                while !Task.isCancelled {
                    let packet = try await stream.receive()
                    try await Self.io { try input.write(contentsOf: packet) }
                }
            }
            group.addTask {
                while !Task.isCancelled {
                    let packet = try await Self.io {
                        try Self.readPacket(output, maximum: stream.terminalReadLimit)
                    }
                    guard !packet.isEmpty else { return }
                    try await stream.send(files ? packet : stream.terminalOutput(packet))
                }
            }
            defer {
                group.cancelAll()
                stream.close()
                if process.isRunning { process.terminate() }
            }
            try await withTaskCancellationHandler {
                _ = try await group.next()
            } onCancel: {
                stream.close()
                if process.isRunning { process.terminate() }
            }
        }
    }

    private static func greeting(_ file: FileHandle) throws -> Data {
        var answer = Data()
        let stop = ContinuousClock.now + .seconds(5)
        while answer.count < 36 && ContinuousClock.now < stop {
            var waiting = pollfd(fd: file.fileDescriptor, events: Int16(POLLIN), revents: 0)
            let ready = Darwin.poll(&waiting, 1, 200)
            if ready == 0 || (ready < 0 && errno == EINTR) { continue }
            guard ready > 0, waiting.revents & Int16(POLLIN) != 0 else { throw LinkFailure.disconnected }
            let bytes = try readPacket(file, maximum: 36 - answer.count)
            guard !bytes.isEmpty else { throw LinkFailure.disconnected }
            answer.append(bytes)
        }
        guard answer.count == 36, answer.starts(with: "MOONBR01".utf8) || answer.starts(with: "MOONKP01".utf8) else { throw LinkFailure.invalid }
        return answer
    }

    // FileHandle.read(upToCount:) may wait for the entire count on
    // a pipe. A Bridge can send just its 36-byte greeting and then wait.
    static func readPacket(_ file: FileHandle, maximum: Int = 128 << 10) throws -> Data {
        var bytes = Data(count: maximum)
        while true {
            let count = bytes.withUnsafeMutableBytes {
                Darwin.read(file.fileDescriptor, $0.baseAddress, $0.count)
            }
            if count == -1 && errno == EINTR { continue }
            guard count >= 0 else { throw LinkFailure.disconnected }
            bytes.count = count
            return bytes
        }
    }

    static func io<T: Sendable>(_ operation: @escaping @Sendable () throws -> T) async throws -> T {
        try await withCheckedThrowingContinuation { waiting in
            DispatchQueue.global(qos: .userInitiated).async { waiting.resume(with: Result(catching: operation)) }
        }
    }
}
