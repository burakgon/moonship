#if DEBUG && targetEnvironment(simulator)
    import Foundation
    import MoonshipBridge
    import MoonshipLink

    /// Adding a computer, for pictures and tests: a step of it as it stands at
    /// one moment. Apart from `lab`, none of them reaches anything.
    extension Fleet {
        /// The computer of the lab, as its file has it.
        private struct Lab: Decodable {
            let port: Int
            let user, key: String

            static var here: Lab? {
                let file = URL.temporaryDirectory.appending(path: "TestHost.json")
                return (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(Lab.self, from: $0) }
            }
        }

        /// `-MoonshipTestPairing STAND`: how a pairing goes once Connect is
        /// pressed (see ``Adding/standIn(_:)``); none: as in the app.
        /// `-MoonshipTestPassword WORDS`: a password the lab's computer takes.
        /// It takes keys alone, so these words stand for its key; any others
        /// it is asked with, and refuses.
        func prepareAdding() {
            let arguments = ProcessInfo.processInfo.arguments
            func value(_ name: String) -> String? {
                arguments.firstIndex(of: name).flatMap { arguments.dropFirst($0 + 1).first }
            }
            // What an earlier run was sent is not this one's.
            try? FileManager.default.removeItem(at: windows.delivery.file)
            if let stand = value("-MoonshipTestPairing") { adding.pair = Adding.standIn(stand) }
            if let words = value("-MoonshipTestPassword"), let lab = Lab.here,
                let key = try? Credential.importing(lab.key)
            {
                Computer.testPassword = (words, key)
            }
        }

        /// `sheet:STEP` of a route, also with `-MoonshipBlank`:
        /// - `pairing`, `code`, `discover`, `tailscale`, `address`: the first
        ///   step of a way. `-MoonshipTestCamera` and `-MoonshipTestNearby` say
        ///   what its camera and its network have;
        /// - `sent`: a computer that was sent to this phone. It opens by itself
        ///   where the app would open it; else it waits in the lists;
        /// - `review`, `review-ssh`: what a code says;
        /// - `connecting`, `digits`, `unanswered`, `refused`: its pairing;
        /// - `advanced`: how a new one is reached; `lab`: the lab's own, its
        ///   address written and nothing else done;
        /// - `signin`, `signin-refused`, `signin-silent`, `signin-stopped`,
        ///   `trust`: one that was added by its address; `asks` after it: that
        ///   one shows its key now, as it does once Connect was pressed;
        /// - `welcome`, `welcome-expired`: the same, its sheet closed again:
        ///   the first page, with that computer on it.
        ///
        /// `-MoonshipTestExample NAME,USER,ADDRESS`: the computer of them all;
        /// else sam's Studio.
        ///
        /// Nil once it is taken, else why not.
        func openAdding(_ step: String) -> String? {
            let name = String(step.prefix { $0 != "-" })
            switch step {
            case "pairing": addComputer(by: .scan)
            case "code": addComputer(by: .code)
            case "discover", "tailscale":
                guard step == "discover" || Nearby.names != nil else { return "-MoonshipTestNearby says who is there" }
                addComputer(by: .nearby)
                adding.tailscale = step == "tailscale"
            case "sent":
                // As it comes over the paired device service.
                do { try Adding.sample(ssh: true).write(to: windows.delivery.file) } catch {
                    return error.localizedDescription
                }
                lookForDelivered(starting: true)
            case "address": addComputer(by: .address)
            case "advanced":
                addComputer(by: .address)
                adding.path = [.advanced]
            case "lab":
                guard let lab = Lab.here else { return "the lab is not up" }
                addComputer(by: .address)
                adding.profile.endpoint = Endpoint(host: "127.0.0.1", user: lab.user)
                adding.port = String(lab.port)
            case "review", "review-ssh", "connecting", "digits", "unanswered", "refused":
                addComputer(by: .code)
                adding.pair = Adding.standIn(step)
                guard let code = try? Adding.sample(ssh: step == "review-ssh") else { return "no code" }
                adding.read(code, from: .text)
                if name != "review" { adding.agree(in: self) }
            case "signin", "signin-refused", "signin-silent", "signin-stopped", "trust", "welcome", "welcome-expired":
                addComputer(by: .address)
                let (name, user, address) = Adding.example
                adding.profile = Profile(name: name, endpoint: Endpoint(host: address ?? "studio.local", user: user))
                adding.add(in: self)
                guard let host = computers.first(where: { $0.id == adding.added }) else { return "it was not added" }
                switch step {
                case "signin-refused": host.detail = BridgeFailure.authentication.localizedDescription
                case "signin-silent":
                    host.detail = BridgeFailure.timeout.localizedDescription
                    host.state = .suspended
                case "signin-stopped": host.state = .stopped(BridgeFailure.incompatible.localizedDescription)
                case "trust": shows(host)
                case "welcome": panel = nil
                case "welcome-expired":
                    do { host.profile.direct = try DirectAccess.sample("expired", for: host) } catch {
                        return error.localizedDescription
                    }
                    panel = nil
                default: break
                }
            case "asks":
                guard let host = computers.first(where: { $0.id == adding.added }) else { return "none was added" }
                shows(host)
            default: return "no sheet \(step)"
            }
            return nil
        }

        /// It was reached for the first time, and shows its key.
        private func shows(_ host: Computer) {
            host.offeredKind = "ssh-ed25519"
            host.state = .verify("SHA256:Q7b2mVn0c1kX9uY4s8RtL3pA6dE5fGhJ2wZxCvBnM0")
        }

        /// The steps of a route on a phone that has no computer yet. What
        /// came of each stands in the app's tmp/MoonshipRoute.txt.
        func openAdding(_ steps: [String]) async {
            try? await Task.sleep(for: .milliseconds(600))
            var said = [String]()
            for step in steps {
                let parts = step.split(separator: ":", maxSplits: 1).map(String.init)
                var why: String?
                switch parts.first {
                case "wait": try? await Task.sleep(for: .milliseconds(parts.last.flatMap(Int.init) ?? 0))
                case "sheet": why = openAdding(parts.last ?? "")
                default: why = "a phone without a computer has only sheet: and wait:"
                }
                said.append("\(step): \(why ?? "done")")
            }
            let file = URL.temporaryDirectory.appending(path: "MoonshipRoute.txt")
            try? (said.joined(separator: "\n") + "\n").write(to: file, atomically: true, encoding: .utf8)
        }
    }

    extension Adding {
        /// A computer that answers as a picture or a test needs it: `digits`
        /// shows them and waits, `refused` lets go of them, `unanswered` says
        /// nothing at all, and any other is still being reached.
        static func standIn(_ stand: String) -> Pair {
            { _, show in
                switch stand {
                case "digits": await show("482913")
                case "refused":
                    await show("482913")
                    try await Task.sleep(for: .milliseconds(1500))
                    throw LinkFailure.disconnected
                case "unanswered": throw LinkFailure.timeout
                default: break
                }
                try await Task.sleep(for: .seconds(600))
                throw LinkFailure.timeout
            }
        }

        fileprivate static let example: (name: String, user: String, address: String?) = {
            let arguments = ProcessInfo.processInfo.arguments
            let said = arguments.firstIndex(of: "-MoonshipTestExample").flatMap { arguments.dropFirst($0 + 1).first }
            let parts = (said ?? "").split(separator: ",").map(String.init)
            return parts.count == 3 ? (parts[0], parts[1], parts[2]) : ("Studio", "sam", nil)
        }()

        /// A code as a computer shows it: of an address that no network has.
        static func sample(ssh: Bool) throws -> Data {
            let (name, user, address) = example
            guard ssh else {
                return try LinkInvitation(
                    name: name, user: user, host: address ?? "192.0.2.15", port: 7447,
                    server: Data(repeating: 9, count: 32), alternate: "100.64.0.12"
                ).encoded
            }
            let key = "SHA256:" + String(repeating: "A", count: 43)
            return try JSONEncoder().encode(
                Pairing(
                    name: name,
                    endpoint: Endpoint(
                        host: address ?? "studio.local", port: 2222, user: user, fingerprints: [key]),
                    alternate: "100.64.0.12"))
        }
    }
#endif
