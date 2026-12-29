import Foundation
import Testing

@testable import Moonship

/// The scripts in a command, and how many lines of it stand there.
@Suite struct ScriptsWithinTests {
    /// Each as what its lines are and what the files of its language end in.
    private func within(_ command: String) -> [String] {
        let all = Array(command.utf16)
        return ScriptWithin.all(in: command).map { String(decoding: all[$0.at], as: UTF16.self) + " ." + $0.ending }
    }

    @Test func whatAProgramReadsBetweenTwoWordsIsInItsLanguage() {
        #expect(within("python3 - <<'PY'\nprint(1)\nPY\nls") == ["print(1) .py"])
        #expect(within("cat > a.ts <<EOF\nlet a = 1\nlet b = 2\nEOF") == ["let a = 1\nlet b = 2 .ts"])
        #expect(within("cat <<SQL | psql orbit\nselect 1;\nSQL") == ["select 1; .sql"])
        // Its end is still on the way, and one of no language.
        #expect(within("python3 <<EOF\nprint(\"🚀\")") == ["print(\"🚀\") .py"])
        #expect(within("cat <<EOF\nwords\nEOF").isEmpty)
    }

    @Test func whatStandsInQuotesBehindAnOptionIsOne() {
        #expect(within("node -e 'console.log(1)' && ls") == ["console.log(1) .js"])
        #expect(within("cd web && ruby -e \"puts 1\"; python3 -c 'print(2)'") == ["puts 1 .rb", "print(2) .py"])
        #expect(within("echo 'node -x' \"a\"").isEmpty && within("grep -e 'a' b.txt").isEmpty && within("ls -la").isEmpty)
    }

    @Test @MainActor func aLongLineCountsForAsManyAsItFills() {
        #expect(ChatRanCommand.rows("make\nmake test\n", letters: 40) == 3)
        #expect(ChatRanCommand.rows(String(repeating: "a", count: 81), letters: 40) == 3)
        #expect(ChatRanCommand.rows("", letters: 0) == 1)
    }
}
