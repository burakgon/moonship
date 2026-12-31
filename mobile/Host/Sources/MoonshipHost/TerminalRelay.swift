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
                // It looks for the phones that this Direct lets in where they are.
                let own = [
                    "HOME": dir.path, "SHELL": "/bin/sh", "MOONSHIP_TEST_DIRECT": HostStore.standard.home.path,
                ]
                return Self(
                    executable: URL(filePath: bin), environment: env.merging(own) { _, new in new }, directory: dir)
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
        // Whatever a phone asks its person asked: no program runs on it that
        // could. So it may ask what is a person's alone (`bridge::GATES`).
        env["MOONSHIP_BRIDGE_GATES"] = "5"
        return env
    }

    /// This one for the phone whose certificate the listener has verified.
    /// Each program of Moonship's is told which that is, and by that alone it
    /// knows the phone, whatever the phone says of itself.
    func serving(_ phone: Data) -> Self {
        let pin = phone.map { String(format: "%02x", $0) }.joined()
        return Self(
            executable: executable, environment: environment.merging(["MOONSHIP_PHONE_PIN": pin]) { _, new in new },
            directory: directory)
    }

    func serve(_ stream: DirectStream, resume: Bool = false) async throws {
        let proof: Data?
        if resume {
            proof = try await stream.limited(to: .seconds(3)) { try await stream.read(count: 36) }
        } else {
            proof = nil
        }
        try await relay(stream, .terminals, proof: proof)
    }

    /// The account's existing terminal grant includes file operations.
    /// Use the system SFTP implementation on binary pipes with no SSH
    /// daemon, network port, remote command, environment or path argument.
    func files(_ stream: DirectStream) async throws {
        try await relay(stream, .files, proof: nil)
    }

    /// This Mac's simulators and emulators: what they show, and what a hand
    /// does with them, as the window itself has them.
    func devices(_ stream: DirectStream) async throws {
        try await relay(stream, .devices, proof: nil)
    }

    /// Who the phone is, and which computers it reaches through this Mac: one
    /// message and one answer, both the command's to read and to decide.
    func network(_ stream: DirectStream) async throws {
        try await stream.confirm()
        let said = try await stream.limited(to: .seconds(5)) { try await Self.message(stream) }
        let command = try Command(executable, ["network", "phone"], environment: environment, in: directory)
        // Where the phone leaves with this, the command shuts it out once it
        // has the answer, which it knows by this end: it is not cut short.
        command.ends(after: 30)
        defer { command.close() }
        try await Self.io { try command.input.write(contentsOf: said) }
        try await stream.reply(await Self.io { try Self.message(command.output) })
    }

    /// The way to another computer that this Mac is connected with. What is
    /// wanted there is the command's to read; it says 1 where the way stands,
    /// and from then on hands on every byte, or 0 and why it does not.
    func through(_ stream: DirectStream) async throws {
        let wanted = try await stream.limited(to: .seconds(5)) { try await Self.message(stream) }
        let command = try Command(executable, ["bridge", "through"], environment: environment, in: directory)
        defer { command.end() }
        try await Self.io { try command.input.write(contentsOf: wanted) }
        let stands = try await Self.io { try Self.readPacket(command.output, maximum: 1) }
        guard stands == Data("1".utf8) else {
            guard !stands.isEmpty else { throw LinkFailure.unavailable }
            let why = try await Self.io { try Self.message(command.output) }
            try await stream.reply(Data([0]) + why)
            return
        }
        try await stream.confirm()
        try await withThrowingTaskGroup(of: Bool.self) { group in
            group.addTask {
                // What still comes once the way has ended is for nobody, but
                // its end says that the phone has all that was sent to it.
                var takes = true
                while let packet = try? await stream.receive() {
                    if takes { takes = (try? await Self.io { try command.input.write(contentsOf: packet) }) != nil }
                }
                guard stream.active else { throw LinkFailure.disconnected }
                try? command.input.close()
                return false
            }
            group.addTask {
                while true {
                    let packet = try await Self.io {
                        try Self.readPacket(command.output, maximum: stream.terminalReadLimit)
                    }
                    guard !packet.isEmpty else { break }
                    try await stream.send(stream.terminalOutput(packet))
                }
                try await stream.finish()
                return true
            }
            defer {
                group.cancelAll()
                stream.close()
                command.terminate()
            }
            try await withTaskCancellationHandler {
                // The phone may say its last first, and read on.
                while try await group.next() == false {}
                group.addTask {
                    for _ in 0..<80 where stream.active { try await Task.sleep(for: .milliseconds(100)) }
                    return true
                }
                _ = try await group.next()
            } onCancel: {
                stream.close()
                command.terminate()
            }
        }
    }

    /// A message with its length before it, as it came.
    private static func message(_ stream: DirectStream) async throws -> Data {
        let size = try await stream.read(count: 4)
        return size + (try await stream.read(count: LinkMessage.size(size, maximum: most)))
    }

    /// The same of a command.
    private static func message(_ file: FileHandle) throws -> Data {
        var message = Data()
        func read(_ count: Int) throws {
            while message.count < count {
                let packet = try readPacket(file, maximum: count - message.count)
                guard !packet.isEmpty else { throw LinkFailure.disconnected }
                message.append(packet)
            }
        }
        try read(4)
        try read(4 + LinkMessage.size(message, maximum: most))
        return message
    }

    /// The most that a phone and this Mac say in one.
    private static let most = 256 << 10

    /// A program that works for one stream, over its own pipes alone.
    private struct Command: Sendable {
        let process = Process()
        let input: FileHandle
        let output: FileHandle

        init(_ program: URL, _ arguments: [String], environment: [String: String], in directory: URL) throws {
            let incoming = Pipe()
            let outgoing = Pipe()
            input = incoming.fileHandleForWriting
            output = outgoing.fileHandleForReading
            process.executableURL = program
            process.arguments = arguments
            process.standardInput = incoming
            process.standardOutput = outgoing
            process.standardError = FileHandle.nullDevice
            process.currentDirectoryURL = directory
            process.environment = environment
            try process.run()
        }

        func terminate() { if process.isRunning { process.terminate() } }

        /// It has no longer than this.
        func ends(after seconds: Int) {
            DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + .seconds(seconds)) { terminate() }
        }

        /// Nothing more comes from here, and nobody hears it: it ends itself.
        func close() {
            try? input.close()
            try? output.close()
        }

        func end() {
            close()
            terminate()
        }
    }

    private enum Work { case terminals, files, devices }

    private func relay(_ stream: DirectStream, _ work: Work, proof: Data?) async throws {
        let command =
            work == .files
            ? try Command(
                URL(filePath: "/usr/libexec/sftp-server"),
                [
                    "-u", "077", "-p",
                    "open,close,read,write,lstat,fstat,fsetstat,opendir,readdir,remove,mkdir,realpath,stat,rename,posix-rename,fsync",
                ], environment: ["HOME": directory.path, "PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8"], in: directory)
            : try Command(
                executable, ["bridge", work == .devices ? "devices" : "serve"], environment: environment, in: directory)
        let (input, output) = (command.input, command.output)
        defer { command.end() }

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
                    try await stream.send(work == .terminals ? stream.terminalOutput(packet) : packet)
                }
            }
            defer {
                group.cancelAll()
                stream.close()
                command.terminate()
            }
            try await withTaskCancellationHandler {
                _ = try await group.next()
            } onCancel: {
                stream.close()
                command.terminate()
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
