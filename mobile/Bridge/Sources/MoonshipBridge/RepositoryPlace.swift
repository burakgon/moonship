import Foundation

/// A repository by the server that has it, whichever way its address is
/// written, and what of it the address of one of its pages leads to.
/// `docs/cases/addresses.txt` has the rules, and the window and Android read
/// the same.
public struct RepositoryPlace: Codable, Hashable, Sendable {
    /// What `owner/name` alone stands for.
    public static let gitHub = "github.com"

    /// In small letters, without a login and without a port.
    public let server: String
    /// With a slash in it where the server has groups in groups.
    public let owner: String
    public let name: String
    /// All that stands behind `/tree/`: a branch, or one and a folder in it.
    public var branch: String?
    /// The number of a pull request.
    public var pull: Int?

    public init(server: String = gitHub, owner: String, name: String, branch: String? = nil, pull: Int? = nil) {
        (self.server, self.owner, self.name, self.branch, self.pull) = (server, owner, name, branch, pull)
    }

    /// `server/owner/name`, as a computer tells a project's.
    public init?(origin: String) {
        let parts = origin.split(separator: "/", omittingEmptySubsequences: true).map(String.init)
        guard parts.count > 2, let name = parts.last else { return nil }
        self.init(server: parts[0].lowercased(), owner: parts[1..<(parts.count - 1)].joined(separator: "/"), name: name)
    }

    public var origin: String { "\(server)/\(owner)/\(name)" }

    /// As a person reads it: with its server only where that is not GitHub.
    public var shown: String { server == Self.gitHub ? "\(owner)/\(name)" : origin }

    /// What Git is given for one that nobody typed an address of.
    public var address: String { "https://\(origin).git" }

    /// Whether two of `origin` are one repository: capital and small letters
    /// are alike.
    public static func same(_ one: String, _ other: String) -> Bool { one.lowercased() == other.lowercased() }

    /// The repository that a text a person pasted names, where it is an address
    /// and no name: `://` or `git@` makes it one, and so does the name of a
    /// server with two parts after it.
    public static func pasted(_ text: String) -> RepositoryPlace? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.contains("://") || text.contains("git@") { return read(text) }
        guard let slash = text.firstIndex(of: "/") else { return nil }
        let (server, rest) = (text[..<slash], text[text.index(after: slash)...])
        let named =
            server.contains(".") && !server.hasPrefix(".")
            && server.unicodeScalars.allSatisfy { plain($0) || ".-:".unicodeScalars.contains($0) }
        guard named, rest.split(separator: "/").count > 1 else { return nil }
        return read("https://" + text)
    }

    /// The same where a repository is looked for: `owner/name` alone is
    /// GitHub's there.
    public static func sought(_ text: String) -> RepositoryPlace? {
        pasted(text) ?? short(text.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// Whether a text is meant as an address, also as one of nothing that could
    /// be cloned: it is never a name then.
    public static func isAddress(_ text: String) -> Bool {
        text.contains("://") || text.contains("git@") || pasted(text) != nil
    }

    private static func plain(_ scalar: Unicode.Scalar) -> Bool {
        ("a"..."z").contains(scalar) || ("A"..."Z").contains(scalar) || ("0"..."9").contains(scalar)
    }

    /// `owner/name`, as GitHub names one: the owner of up to 39 letters, digits
    /// and `-`, not beginning with `-`.
    private static func short(_ text: String) -> RepositoryPlace? {
        let parts = text.split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2, let first = parts[0].unicodeScalars.first, plain(first), parts[0].utf8.count <= 39,
            parts[0].unicodeScalars.allSatisfy({ plain($0) || $0 == "-" }), !parts[1].isEmpty,
            parts[1].utf8.count <= 100, parts[1] != ".", parts[1] != "..",
            parts[1].unicodeScalars.allSatisfy({ plain($0) || "._-".unicodeScalars.contains($0) })
        else { return nil }
        let name = parts[1].hasSuffix(".git") ? parts[1].dropLast(4) : parts[1]
        return name.isEmpty ? nil : RepositoryPlace(owner: String(parts[0]), name: String(name))
    }

    /// The host and the path of what Git reaches over SSH or HTTPS.
    private static func parts(of url: String) -> (host: Substring, path: Substring)? {
        for scheme in ["ssh://", "git+ssh://", "https://", "http://"]
        where url.prefix(scheme.count).lowercased() == scheme {
            let rest = url.dropFirst(scheme.count)
            guard let slash = rest.firstIndex(of: "/") else { return nil }
            // A login may hold an "@": the last one before the first slash ends it.
            let host = rest[..<slash].split(separator: "@", omittingEmptySubsequences: false).last ?? ""
            let path = rest[rest.index(after: slash)...]
            // A number of the sixth version has colons of its own.
            let bare = host.hasPrefix("[") ? host.prefix { $0 != "]" } + "]" : host.prefix { $0 != ":" }
            guard !bare.isEmpty, !path.isEmpty, !bare.contains(where: \.isWhitespace) else { return nil }
            return (bare, path)
        }
        // `[user@]host:path`, as scp writes it.
        guard !url.contains("://"), !["/", ".", "~"].contains(where: url.hasPrefix),
            let colon = url.firstIndex(of: ":")
        else { return nil }
        let (before, path) = (url[..<colon], url[url.index(after: colon)...])
        guard !path.isEmpty, !path.hasPrefix("//"), !before.contains("/"), !before.contains(where: \.isWhitespace)
        else { return nil }
        let host = before.split(separator: "@", omittingEmptySubsequences: false).last ?? ""
        return host.isEmpty ? nil : (host, path)
    }

    /// What the address of Git's or of a page names: nil where it has no owner
    /// or no name.
    private static func read(_ url: String) -> RepositoryPlace? {
        guard url.utf8.count <= 2048,
            !url.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }),
            let (host, rest) = parts(of: url)
        else { return nil }
        var server = host.lowercased()
        if server.hasPrefix("www.") { server.removeFirst(4) }
        // What a server is called where port 22 is closed, or for SSH alone.
        server =
            [
                "ssh.github.com": gitHub, "altssh.gitlab.com": "gitlab.com", "ssh.bitbucket.org": "bitbucket.org",
                "altssh.bitbucket.org": "bitbucket.org",
            ][server] ?? server
        func whole(_ path: some StringProtocol) -> [String] {
            path.split(separator: "/").map { $0.removingPercentEncoding ?? String($0) }
        }
        // GitLab puts the page's own words after `/-/`.
        let path = String(rest.prefix { $0 != "?" && $0 != "#" })
        var parts = whole(path)
        var page = [String]()
        if let cut = path.range(of: "/-/") {
            (parts, page) = (whole(path[..<cut.lowerBound]), whole(path[cut.upperBound...]))
        } else if parts.count > 2,
            [gitHub, "bitbucket.org", "codeberg.org"].contains(server)
                || parts.count > 3 && ["tree", "blob", "pull", "pull-requests"].contains(parts[2])
        {
            (parts, page) = (Array(parts[..<2]), Array(parts[2...]))
        }
        guard var name = parts.popLast() else { return nil }
        if name.hasSuffix(".git") { name.removeLast(4) }
        guard !name.isEmpty, !parts.isEmpty,
            !(parts + [name]).contains(where: { part in
                part == "." || part == ".."
                    || part.unicodeScalars.contains { $0.properties.generalCategory == .control }
            })
        else { return nil }
        var place = RepositoryPlace(server: server, owner: parts.joined(separator: "/"), name: name)
        switch page.first {
        case "tree" where page.count > 1: place.branch = page.dropFirst().joined(separator: "/")
        case "pull", "pull-requests", "merge_requests": place.pull = page.dropFirst().first.flatMap { Int($0) }
        default: break
        }
        return place
    }
}
