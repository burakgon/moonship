import Foundation

/// The remote Core checks the source folder again and resolves the program.
/// A retry carries the entire original request including its receipt.
public struct AgentTab: Sendable {
    public let parent: TerminalID
    public let folder: String
    public let agent: AgentSetup.Program
    public let browser, questions, review: Bool
    public let key: String

    public init(
        parent: TerminalID, folder: String, agent: AgentSetup.Program,
        browser: Bool = false, questions: Bool = false, review: Bool = false,
        key: String = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
    ) {
        self.parent = parent
        self.folder = folder
        self.agent = agent
        self.browser = browser
        self.questions = questions
        self.review = review
        self.key = key
    }

    func encode(into writer: inout Writer) throws {
        guard parent > 0, folder.hasPrefix("/"), folder.utf8.count <= 16_384,
            folder.unicodeScalars.allSatisfy({
                !$0.properties.isBidiControl && $0.properties.generalCategory != .control
            }),
            !questions || agent != .opencode,
            key.utf8.count == 32, key.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) })
        else { throw BridgeFailure.malformed }
        writer.tag(54, parent)
        writer.string(folder)
        writer.string(agent.rawValue)
        let flags: UInt32 = (browser ? 1 : 0) | (questions ? 2 : 0) | (review ? 4 : 0)
        writer.u32(flags)
        writer.string(key)
    }

    public static func installed(_ text: String) throws -> [AgentSetup.Program] {
        var seen = Set<Substring>()
        var installed = Set<AgentSetup.Program>()
        for line in text.split(separator: "\n") {
            let pair = line.split(separator: "\t", omittingEmptySubsequences: false)
            guard pair.count == 2, !pair[0].isEmpty, seen.count < 1024, seen.insert(pair[0]).inserted,
                ["available", "missing", "config-only"].contains(pair[1])
            else { throw BridgeFailure.malformed }
            if pair[1] == "available", let program = AgentSetup.Program(rawValue: String(pair[0])) {
                installed.insert(program)
            }
        }
        return AgentSetup.Program.allCases.filter(installed.contains)
    }
}
