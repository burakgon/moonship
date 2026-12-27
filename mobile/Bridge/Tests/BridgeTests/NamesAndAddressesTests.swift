import Foundation
import MoonshipBridge
import Testing

/// The folder of a new project and what a person pastes for a repository are
/// read as `docs/cases/folders.txt` and `docs/cases/addresses.txt` say, which
/// the window's and Android's tests read too.
@Suite struct NamesAndAddresses {
    private static func lines(of name: String) throws -> [[String]] {
        var file = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { file.deleteLastPathComponent() }
        file.append(path: "docs/cases/" + name)
        return try String(contentsOf: file, encoding: .utf8).split(separator: "\n")
            .filter { !$0.isEmpty && !$0.hasPrefix("#") }
            .map { $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init) }
    }

    @Test func aFolderIsSpelledAsTheSharedCasesSay() throws {
        let lines = try Self.lines(of: "folders.txt")
        #expect(lines.count > 20)
        for line in lines {
            #expect(line[0] == "name")
            #expect((FolderName.spelled(line[1]) ?? "-").utf8.elementsEqual(line[2].utf8), "\(line[1])")
        }
    }

    @Test func anAddressIsReadAsTheSharedCasesSay() throws {
        let lines = try Self.lines(of: "addresses.txt")
        var seen = Set<String>()
        for line in lines {
            seen.insert(line[0])
            let text = line[1]
            switch line[0] {
            case "address", "short":
                let place = try #require(RepositoryPlace.sought(text), "\(text)")
                #expect([place.server, place.owner, place.name] == Array(line[2...4]), "\(text)")
                #expect(place.branch == (line[5] == "-" ? nil : line[5]), "\(text)")
                #expect(place.pull == Int(line[6]), "\(text)")
                // Where a name is written, owner/name alone is none.
                #expect(RepositoryPlace.pasted(text) == (line[0] == "short" ? nil : place), "\(text)")
                #expect(RepositoryPlace.isAddress(text) == (line[0] == "address"), "\(text)")
            case "not":
                #expect(RepositoryPlace.sought(text) == nil, "\(text)")
            case "same", "other":
                let two = try line[1...2].map { try #require(RepositoryPlace.sought($0)).origin }
                #expect(RepositoryPlace.same(two[0], two[1]) == (line[0] == "same"), "\(text)")
            default: Issue.record("\(line[0]) is no kind of case")
            }
        }
        #expect(seen == ["address", "short", "not", "same", "other"])
    }

    @Test func anAddressOfNothingIsNoNameEither() {
        #expect(RepositoryPlace.isAddress("https://example.com"))
        #expect(RepositoryPlace.isAddress("git@"))
        #expect(!RepositoryPlace.isAddress("Hava Durumu"))
        #expect(!RepositoryPlace.isAddress("ada/orbit"))
        #expect(!RepositoryPlace.isAddress("notes 2.0/3.0"))
    }

    @Test func aRepositoryIsShownWithItsServerWhereThatIsNotGitHub() throws {
        #expect(RepositoryPlace(origin: "github.com/ada/orbit")?.shown == "ada/orbit")
        let other = try #require(RepositoryPlace(origin: "gitlab.com/group/sub/app"))
        #expect(other.shown == "gitlab.com/group/sub/app")
        #expect(other.owner == "group/sub")
        #expect(other.address == "https://gitlab.com/group/sub/app.git")
        #expect(RepositoryPlace(origin: "orbit") == nil)
    }
}
