import Foundation
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

private final class WhatRanMarker {}

/// What ran in a turn, as its computer tells it (`ran`): the words of the
/// button under the answer and the rows of What Ran, in both languages, where
/// they stand in the conversation and what a press on them opens.
@MainActor @Suite(.serialized) struct WhatRanTests {
    private let english = Bundle(for: WhatRanMarker.self)
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }

    /// What a turn tells, by the members of its `ran` as they are written.
    private func ran(_ members: String) -> Any {
        (try? JSONSerialization.jsonObject(with: Data("{\(members)}".utf8))) ?? [String: Any]()
    }
    private func turn(_ members: String?, _ more: [String: Any] = [:]) -> ChatItem {
        var fields: [String: Any] = ["id": "t", "kind": "turn", "at": 2, "began": 0, "ms": 72_000, "end": "done"]
        fields["ran"] = members.map(ran)
        return ChatItem(json: fields.merging(more) { $1 })!
    }
    private func line(_ members: String, _ bundle: Bundle) -> ChatRan.Line? {
        ChatRan(turn(members), bundle: bundle)?.line
    }

    // MARK: The button

    private struct Said {
        let members: String
        let sign: ChatRan.Sign
        let words: (String, String)
        /// Where they are others than those.
        var short: (String, String)?
        var alone = false
    }

    /// Every row of the table, English and Turkish. What is wrong with it, or
    /// not known, has a line of its own.
    private let table: [Said] = [
        Said(
            members: #""line":"failed","about":"tests","n":1,"of":43"#, sign: .failed,
            words: ("1 of 43 tests failed", "43 testten 1’i başarısız"), alone: true),
        Said(
            members: #""line":"failed","about":"tests""#, sign: .failed,
            words: ("Tests failed", "Testler başarısız"), alone: true),
        Said(
            members: #""line":"failed","about":"build""#, sign: .failed,
            words: ("Build failed", "Derleme başarısız"), alone: true),
        Said(
            members: #""line":"failed","about":"types""#, sign: .failed,
            words: ("Type check failed", "Tip denetimi başarısız"), alone: true),
        Said(
            members: #""line":"failed","about":"lint""#, sign: .failed,
            words: ("Lint failed", "Lint başarısız"), alone: true),
        Said(
            members: #""line":"failed","about":"format""#, sign: .failed,
            words: ("Format check failed", "Biçim denetimi başarısız"), alone: true),
        Said(
            members: #""line":"stale","was":"failed","about":"tests""#, sign: .before,
            words: ("Tests failed before the last change", "Testler son değişiklikten önce başarısızdı"), alone: true),
        Said(
            members: #""line":"stale","was":"failed","about":"lint""#, sign: .before,
            words: ("Lint failed before the last change", "Lint son değişiklikten önce başarısızdı"), alone: true),
        Said(
            members: #""line":"running","about":"tests""#, sign: .running,
            words: ("Tests still running", "Testler sürüyor"), short: ("Tests running", "Testler sürüyor")),
        Said(
            members: #""line":"stale","was":"passed","about":"tests""#, sign: .before,
            words: ("Tests passed before the last change", "Testler son değişiklikten önce geçti"), alone: true),
        Said(
            members: #""line":"stale","was":"passed","about":"build""#, sign: .before,
            words: ("Build passed before the last change", "Derleme son değişiklikten önce geçti"), alone: true),
        Said(
            members: #""line":"stale","was":"passed","about":"checks""#, sign: .before,
            words: ("Checks passed before the last change", "Denetimler son değişiklikten önce geçti"), alone: true),
        Said(
            members: #""line":"then","about":"tests","then":"cargo fmt""#, sign: .before,
            words: ("Tests passed, then cargo fmt ran", "Testler geçti, sonra cargo fmt çalıştı"), alone: true),
        Said(
            members: #""line":"then","about":"checks","then":"git restore""#, sign: .before,
            words: ("Checks passed, then git restore ran", "Denetimler geçti, sonra git restore çalıştı"), alone: true),
        Said(
            members: #""line":"none","about":"tests""#, sign: .before, words: ("0 tests ran", "0 test çalıştı"),
            short: ("0 tests", "0 test")),
        Said(
            members: #""line":"unfinished","about":"tests""#, sign: .unfinished,
            words: ("Tests did not finish", "Testler bitmedi"), alone: true),
        Said(
            members: #""line":"unknown","about":"tests""#, sign: .unknown,
            words: ("Tests ran, result not known", "Testler çalıştı, sonuç bilinmiyor"), alone: true),
        Said(
            members: #""line":"passed","about":"tests","n":42"#, sign: .passed,
            words: ("42 tests passed", "42 test geçti"), short: ("42 tests", "42 test")),
        Said(
            members: #""line":"passed","about":"tests","n":1"#, sign: .passed,
            words: ("1 test passed", "1 test geçti"), short: ("1 test", "1 test")),
        Said(
            members: #""line":"passed","about":"tests""#, sign: .passed, words: ("Tests passed", "Testler geçti"),
            short: ("Tests", "Testler")),
        Said(
            members: #""line":"untested""#, sign: .unfinished, words: ("No tests ran", "Test çalışmadı"),
            short: ("No tests", "Test yok")),
        Said(
            members: #""line":"passed","about":"build""#, sign: .passed, words: ("Build passed", "Derleme geçti"),
            short: ("Build", "Derleme")),
        Said(
            members: #""line":"passed","about":"types""#, sign: .passed,
            words: ("Type check passed", "Tip denetimi geçti"), short: ("Types", "Tipler")),
        Said(
            members: #""line":"passed","about":"lint""#, sign: .passed, words: ("Lint passed", "Lint geçti"),
            short: ("Lint", "Lint")),
        Said(
            members: #""line":"passed","about":"format""#, sign: .passed,
            words: ("Format check passed", "Biçim denetimi geçti"), short: ("Format", "Biçim")),
        Said(
            members: #""line":"passed","about":"checks""#, sign: .passed,
            words: ("Checks passed", "Denetimler geçti"), short: ("Checks", "Denetimler")),
        Said(
            members: #""line":"commands","n":6"#, sign: .commands, words: ("Ran 6 commands", "6 komut çalıştı"),
            short: ("6 commands", "6 komut")),
        Said(
            members: #""line":"commands","n":1"#, sign: .commands, words: ("Ran 1 command", "1 komut çalıştı"),
            short: ("1 command", "1 komut")),
        Said(members: #""line":"pictures","pictures":3"#, sign: .pictures, words: ("3 pictures", "3 resim")),
        Said(members: #""line":"pictures","pictures":1"#, sign: .pictures, words: ("1 picture", "1 resim")),
        Said(
            members: #""line":"pictures","clips":[{"step":"s","path":"/w/a.mp4"}]"#, sign: .pictures,
            words: ("1 recording", "1 kayıt")),
        Said(
            members: #""line":"pictures","clips":[{"step":"s","path":"/w/a.mp4"},{"step":"s","path":"/w/b.mp4"}]"#,
            sign: .pictures, words: ("2 recordings", "2 kayıt")),
        Said(
            members: #""line":"pictures","pictures":3,"clips":[{"step":"s","path":"/w/a.mp4"}]"#, sign: .pictures,
            words: ("3 pictures, 1 recording", "3 resim, 1 kayıt"), short: ("3 pictures", "3 resim")),
        Said(members: #""line":"answers","allowed":2"#, sign: .allowed, words: ("2 allowed", "2 izin")),
        Said(members: #""line":"answers","refused":1"#, sign: .allowed, words: ("1 not allowed", "1 ret")),
        Said(
            members: #""line":"answers","allowed":2,"refused":1"#, sign: .allowed,
            words: ("2 allowed, 1 not", "2 izin, 1 ret")),
    ]

    @Test func theButtonSaysEachWayATurnCanComeOut() throws {
        for row in table {
            let short = row.short ?? row.words
            #expect(
                line(row.members, english)
                    == ChatRan.Line(sign: row.sign, words: row.words.0, short: short.0, alone: row.alone),
                "\(row.members)")
            #expect(
                try line(row.members, turkish)
                    == ChatRan.Line(sign: row.sign, words: row.words.1, short: short.1, alone: row.alone),
                "\(row.members)")
        }
    }

    /// Of a newer computer this app may hear a word it does not know. It says
    /// less then: never that something passed.
    @Test func aWordThatIsNotKnownIsNeverSaidAsOneThatIs() throws {
        for members in [
            #""line":"sorted","about":"tests","n":42"#, #""line":"passed","about":"proofs","n":42"#,
            #""line":"passed""#, #""line":"failed","about":"proofs""#, #""line":"stale","about":"tests""#,
            #""line":"stale","was":"skipped","about":"tests""#, #""line":"then","about":"tests""#,
            #""line":"running""#, #""line":"commands""#, #""line":"pictures""#, #""line":"answers""#,
        ] {
            #expect(
                line(members, english) == ChatRan.Line(sign: .commands, words: "What Ran", short: "What Ran"),
                "\(members)")
            #expect(try line(members, turkish)?.words == "Neler Çalıştı", "\(members)")
        }
        // How a run ended: the same.
        #expect(run(#""how":"sorted","passed":42"#, english)?.ended == "result not known")
        #expect(run(#""how":"sorted","passed":42"#, english)?.sign == .unknown)
        #expect(run(#""passed":42"#, english)?.sign == .unknown)
    }

    /// An older computer, an older turn, or one with nothing to tell.
    @Test func aTurnThatTellsNothingSaysNothing() {
        #expect(ChatRan(turn(nil)) == nil && ChatRan(turn("")) == nil && ChatRan(turn(#""line":"""#)) == nil)
        #expect(ChatRan(turn(#""runs":[{"step":"s","kind":"tests","what":"x","how":"passed"}]"#)) == nil)
    }

    // MARK: A run

    private func run(_ members: String, _ bundle: Bundle) -> ChatRan.Run? {
        let told =
            #""line":"passed","about":"tests","runs":[{"step":"s","kind":"tests","what":"make check",\#(members)}]"#
        return ChatRan(turn(told), bundle: bundle)?.runs.first
    }

    @Test func aRunSaysHowItEndedAndForHowLongItRan() throws {
        let rows: [(String, ChatRan.Sign, String, String)] = [
            (#""how":"passed","passed":42"#, .passed, "42 passed", "42 geçti"),
            (#""how":"passed","passed":42,"skipped":3"#, .passed, "42 passed, 3 skipped", "42 geçti, 3 atlandı"),
            (#""how":"passed","passed":42,"skipped":0"#, .passed, "42 passed", "42 geçti"),
            (#""how":"passed","exit":0"#, .passed, "passed", "geçti"),
            (#""how":"passed","passed":42,"stale":true"#, .before, "42 passed", "42 geçti"),
            (#""how":"passed","then":"cargo fmt""#, .before, "passed", "geçti"),
            (
                #""how":"failed","failed":1,"passed":41,"exit":101"#, .failed, "1 failed, 41 passed",
                "1 başarısız, 41 geçti"
            ),
            (#""how":"failed","failed":1"#, .failed, "1 failed", "1 başarısız"),
            (#""how":"failed","exit":101"#, .failed, "exit 101", "çıkış 101"),
            (#""how":"failed""#, .failed, "failed", "başarısız"),
            (#""how":"failed","failed":2,"stale":true"#, .before, "2 failed", "2 başarısız"),
            (#""how":"none""#, .before, "0 tests ran", "0 test çalıştı"),
            (#""how":"running""#, .running, "running", "sürüyor"),
            (#""how":"unfinished""#, .unfinished, "did not finish", "bitmedi"),
            (#""how":"refused""#, .unfinished, "not allowed", "izin verilmedi"),
            (#""how":"unknown""#, .unknown, "result not known", "sonuç bilinmiyor"),
            // How long, from a second on, and only of one that came to its end.
            (#""how":"passed","passed":96,"ms":8200"#, .passed, "96 passed · 8 s", "96 geçti · 8 sn"),
            (#""how":"passed","ms":72000"#, .passed, "passed · 1 m 12 s", "geçti · 1 dk 12 sn"),
            (#""how":"failed","exit":2,"ms":3000"#, .failed, "exit 2 · 3 s", "çıkış 2 · 3 sn"),
            (#""how":"none","ms":1000"#, .before, "0 tests ran · 1 s", "0 test çalıştı · 1 sn"),
            (#""how":"passed","passed":96,"ms":999"#, .passed, "96 passed", "96 geçti"),
            (#""how":"unfinished","ms":90000"#, .unfinished, "did not finish", "bitmedi"),
        ]
        for (members, sign, words, local) in rows {
            let told = try #require(run(members, english))
            #expect(told.sign == sign && told.ended == words, "\(members): \(told.ended)")
            let here = try #require(try run(members, turkish))
            #expect(here.sign == sign && here.ended == local, "\(members): \(here.ended)")
        }
        // One that goes on is told for how long it has by now.
        let goes = try #require(run(#""how":"running","began":1797000000000"#, english))
        #expect(goes.ended(at: Date(timeIntervalSince1970: 1_797_000_048), bundle: english) == "running · 48 s")
        #expect(goes.ended(at: Date(timeIntervalSince1970: 1_797_000_000), bundle: english) == "running")
    }

    @Test func aRunSaysWhatMoreThereIsToKnowOfIt() throws {
        let rows: [(String, String, String)] = [
            (#""how":"passed""#, "", ""),
            (
                #""how":"unknown","why":"piped","hid":"tail""#,
                "Its output went through tail, which hides how it ended.",
                "Çıktısı tail’den geçti, nasıl bittiği görünmüyor."
            ),
            (
                #""how":"unknown","why":"piped""#,
                "Its output went through another command, which hides how it ended.",
                "Çıktısı başka bir komuttan geçti, nasıl bittiği görünmüyor."
            ),
            (
                #""how":"unknown","why":"joined""#,
                "It ran in one line with other commands, which hides how it ended.",
                "Başka komutlarla tek satırda çalıştı, nasıl bittiği görünmüyor."
            ),
            (#""how":"unknown","why":"untold""#, "The agent tells no exit status.", "Ajan çıkış kodunu söylemiyor."),
            (#""how":"unknown","why":"sorted""#, "", ""),
            (#""how":"passed","stale":true"#, "Files changed after this.", "Bundan sonra dosyalar değişti."),
            (
                #""how":"passed","then":"cargo fmt""#,
                "cargo fmt ran after this. Whether it changed files is not known here.",
                "Bundan sonra cargo fmt çalıştı. Dosya değiştirip değiştirmediği burada bilinmiyor."
            ),
            (#""how":"passed","times":3"#, "Passed on the 3rd run.", "3. çalıştırmada geçti."),
            (#""how":"passed","times":1"#, "", ""),
            (#""how":"failed","times":3"#, "", ""),
            (#""how":"passed","in":"a1""#, "By a sub-agent.", "Bir alt ajan çalıştırdı."),
            // In this order, one after the other.
            (
                #""how":"passed","stale":true,"times":2,"in":"a1""#,
                "Files changed after this. Passed on the 2nd run. By a sub-agent.",
                "Bundan sonra dosyalar değişti. 2. çalıştırmada geçti. Bir alt ajan çalıştırdı."
            ),
        ]
        for (members, words, local) in rows {
            #expect(run(members, english)?.more == words, "\(members)")
            #expect(try run(members, turkish)?.more == local, "\(members)")
        }
    }

    /// Where the work has several repositories each run says which it was in,
    /// and its command goes without the way there.
    @Test func aRunInOneOfSeveralRepositoriesSaysWhich() throws {
        let members = #"""
            "line":"passed","about":"tests","n":59,"runs":[
              {"step":"s1","kind":"tests","what":"cargo test","how":"passed","passed":42,
               "at":{"id":"01","name":"web","what":"cargo test"}},
              {"step":"s2","kind":"tests","what":"cd \"/home/dev/Acme Work/server\" && cargo test","how":"passed",
               "passed":17,"ms":8200,"at":{"id":"02","name":"server","what":"cargo test"}},
              {"step":"s3","kind":"build","what":"cd /home/dev && npm run build","how":"passed"},
              {"step":"s4","kind":"lint","what":"cd ../docs && make lint","how":"passed",
               "at":{"id":"03","name":"documentation-and-handbook","what":"make lint"}}]
            """#
        #expect(
            rows(turn(members), [], english) == [
                "cargo test in web | 42 passed", "cargo test in server | 17 passed · 8 s",
                "cd /home/dev && npm run build | passed", "make lint in documenta…handbook | passed",
            ])
        #expect(
            try rows(turn(members), [], turkish) == [
                "cargo test · web | 42 geçti", "cargo test · server | 17 geçti · 8 sn",
                "cd /home/dev && npm run build | geçti", "make lint · documenta…handbook | geçti",
            ])
        // The button says what it did.
        #expect(line(members, english)?.words == "59 tests passed")
        let runs = try #require(ChatRan(turn(members), bundle: english)).runs
        #expect(runs.map(\.place?.words) == ["in web", "in server", nil, "in documenta…handbook"])
        #expect(
            try ChatRan(turn(members), bundle: turkish)?.runs.map(\.place?.words)
                == ["web", "server", nil, "documenta…handbook"])
        // To copy one it is there as it was typed; two of the same are two.
        #expect(runs[1].typed == #"cd "/home/dev/Acme Work/server" && cargo test"#)
        #expect(Set(runs.map(\.id)).count == 4)
        // One that is not told whole, and one of a project with one
        // repository: as it was typed.
        for at in [
            "", #","at":{"id":"3"}"#, #","at":{"id":"3","name":"","what":"make lint"}"#,
            #","at":{"id":"3","name":"docs"}"#, #","at":"docs""#,
        ] {
            let told = turn(
                #""line":"passed","about":"lint","runs":[{"step":"s","kind":"lint","what":"cd ../docs && make lint","how":"passed"\#(at)}]"#
            )
            #expect(rows(told, [], english) == ["cd ../docs && make lint | passed"], "\(at)")
        }
    }

    /// The endings are those the number or the name is read with.
    @Test func turkishEndsANumberAndANameAsTheyAreRead() throws {
        let turkish = try turkish
        let numbers = [
            0: "0’ı", 1: "1’i", 2: "2’si", 3: "3’ü", 4: "4’ü", 5: "5’i", 6: "6’sı", 7: "7’si", 8: "8’i", 9: "9’u",
            10: "10’u", 20: "20’si", 30: "30’u", 40: "40’ı", 50: "50’si", 60: "60’ı", 70: "70’i", 80: "80’i",
            90: "90’ı", 100: "100’ü", 112: "112’si", 340: "340’ı",
        ]
        for (number, words) in numbers {
            #expect(ChatRan.outOf(number, bundle: turkish) == words)
            #expect(ChatRan.outOf(number, bundle: english) == "\(number)")
        }
        // Their thousands are written as the phone writes them.
        #expect(ChatRan.outOf(12_000, bundle: turkish).hasSuffix("’i"))
        #expect(ChatRan.outOf(3_000_000, bundle: turkish).hasSuffix("’u"))
        for (name, words) in [
            "tail": "tail’den", "head": "head’den", "grep": "grep’ten", "tee": "tee’den", "awk": "awk’tan",
            "less": "less’ten", "cat": "cat’ten", "sort": "sort’tan", "jq": "jq’den",
        ] {
            #expect(ChatRan.through(name, bundle: turkish) == words && ChatRan.through(name, bundle: english) == name)
        }
        let ordinals = [
            1: "1st", 2: "2nd", 3: "3rd", 4: "4th", 11: "11th", 12: "12th", 13: "13th", 21: "21st", 22: "22nd",
            101: "101st",
            111: "111th",
        ]
        for (number, words) in ordinals {
            #expect(
                ChatRan.nth(number, bundle: english) == words && ChatRan.nth(number, bundle: turkish) == "\(number).")
        }
    }

    // MARK: The rows

    /// A row in words: its sign, then all it says.
    private func told(_ row: ChatRan.Row) -> String {
        switch row {
        case .untested: "untested"
        case .run(let run):
            [[run.what, run.place?.after].compactMap { $0 }.joined(separator: " "), run.ended, run.more]
                .filter { !$0.isEmpty }.joined(separator: " | ")
        case .rest(_, let words, let failed): [words, failed].compactMap { $0 }.joined(separator: " | ")
        case .pictures(let all): "pictures " + all.map(\.id).joined(separator: ", ")
        case .clip(_, let name, let size, let path): [name, size, path].compactMap { $0 }.joined(separator: " | ")
        case .answer(_, let sign, let words, let who, let why):
            ["\(sign)", words, why, who].compactMap { $0 }.joined(separator: " | ")
        case .note(_, let words): words
        }
    }
    private func rows(_ turn: ChatItem, _ items: [ChatItem] = [], _ bundle: Bundle) -> [String]? {
        ChatRan(turn, bundle: bundle)?.rows(items, me: "Ada’s iPhone", device: "iPhone").map(told)
    }

    @Test func whatRanHasItsRowsInTheirOrder() throws {
        let all = turn(
            #"""
            "line":"stale","was":"passed","about":"tests",
            "runs":[
              {"step":"s1","kind":"tests","what":"npm test","how":"passed","passed":96,"ms":8200,"stale":true},
              {"step":"s2","kind":"lint","what":"cargo clippy --all-targets","how":"passed","ms":31000},
              {"step":"s2","kind":"build","what":"cargo build","how":"failed","exit":101}],
            "more":2,"others":4,"othersFailed":1,"pictures":2,
            "clips":[{"step":"s5","path":"/w/shop/retry.mp4","bytes":4200000}],
            "answers":[
              {"ask":"a1","said":"yes","what":"git push","by":"Ada’s iPhone"},
              {"ask":"a2","said":"no","what":"rm -rf build","by":"MacBook"},
              {"ask":"a3","said":"always","what":"Always Allow npm test in This Chat"},
              {"ask":"a4","said":"later","what":"make"}],
            "allowed":2,"refused":1,"unseen":true
            """#, ["access": "auto"])
        let picture = ["type": "image/png", "bytes": 1000, "w": 1280, "h": 800] as [String: Any]
        let items = [
            all,
            ChatItem(json: ["id": "s4", "kind": "step", "turn": "t", "verb": "run", "pictures": [picture, picture]])!,
            ChatItem(json: ["id": "s0", "kind": "step", "turn": "before", "verb": "run", "pictures": [picture]])!,
        ]
        let size = Int64(4_200_000).formatted(.byteCount(style: .file))
        #expect(
            rows(all, items, english) == [
                "npm test | 96 passed · 8 s | Files changed after this.",
                "cargo clippy --all-targets | passed · 31 s", "cargo build | exit 101",
                "2 more", "4 other commands | 1 failed",
                "pictures 0 s4, 1 s4",
                "retry.mp4 | \(size) | /w/shop/retry.mp4",
                "allowed | Allowed git push | you, on the iPhone", "refused | Not allowed: rm -rf build | MacBook",
                "allowed | \(ChatWords.local("Always Allow npm test in This Chat"))", "unknown | Answered make",
                "Ran with Auto.", "What its sub-agents ran is not told here.",
            ])
        #expect(
            try rows(all, items, turkish) == [
                "npm test | 96 geçti · 8 sn | Bundan sonra dosyalar değişti.",
                "cargo clippy --all-targets | geçti · 31 sn", "cargo build | çıkış 101",
                "2 tane daha", "4 komut daha | 1’i başarısız",
                "pictures 0 s4, 1 s4",
                "retry.mp4 | \(size) | /w/shop/retry.mp4",
                "allowed | git push için izin verildi | siz, iPhone’da",
                "refused | İzin verilmedi: rm -rf build | MacBook",
                "allowed | \(ChatWords.local("Always Allow npm test in This Chat"))", "unknown | Yanıtlandı make",
                "Otomatik ile çalıştı.", "Alt ajanlarının ne çalıştırdığı burada söylenmiyor.",
            ])
        // Two runs of one step are two rows.
        let ids = try #require(ChatRan(all)).rows(items, me: "", device: "").map(\.id)
        #expect(Set(ids).count == ids.count)
    }

    /// Under what was allowed stands why the agent had asked, where its card is here.
    @Test func anAnswerSaysWhyItWasAskedFor() throws {
        let told = turn(
            #""line":"answers","allowed":2,"answers":[{"ask":"a","said":"yes","what":"node","by":"Mac"},{"ask":"b","said":"yes","what":"make"}]"#
        )
        let card = ChatItem(json: [
            "id": "a", "kind": "ask", "of": "allow", "state": "answered", "code": "node",
            "why": "For a sub-agent: Planner\nThe sandbox blocked it.",
        ])!
        #expect(
            rows(told, [card], english) == [
                "allowed | Allowed node | The sandbox blocked it. | Mac", "allowed | Allowed make",
            ])
    }

    @Test func whatIsNotThereHasNoRow() throws {
        #expect(rows(turn(#""line":"untested","others":1"#), [], english) == ["untested", "1 command"])
        #expect(rows(turn(#""line":"commands","n":6,"others":6,"othersFailed":0"#), [], english) == ["6 commands"])
        #expect(
            rows(
                turn(
                    #""line":"passed","about":"lint","runs":[{"step":"s","kind":"lint","what":"make lint","how":"passed"}],"others":1"#
                ), [], english)
                == ["make lint | passed", "1 other command"])
        // The steps hold no picture that can be shown.
        #expect(rows(turn(#""line":"pictures","pictures":1"#), [], english) == [])
        // The access that asks is not told, nor one that is not known.
        for (access, told) in [
            "full": ["1 command", "Ran with Full Access."], "ask": ["1 command"], "own": ["1 command"],
        ] {
            #expect(rows(turn(#""line":"commands","n":1,"others":1"#, ["access": access]), [], english) == told)
        }
        #expect(
            try rows(turn(#""line":"commands","n":1,"others":1"#, ["access": "full"]), [], turkish)
                == ["1 komut", "Tam Erişim ile çalıştı."])
    }

    /// A no is said as the card in the conversation says it: not in the
    /// button's words, which ask for it, but in those of its own it may have.
    @Test(arguments: [
        ("no", "Not allowed: git push"), ("stop", "Not allowed: git push"), ("never", "Never allow git push"),
        ("else", "Something else: git push"),
    ]) func aNoHasTheWordsOfItsCard(choice: String, words: String) {
        let card = ChatItem(json: [
            "id": "a", "kind": "ask", "of": "allow", "turn": "t", "state": "answered", "code": "git push",
            "choices": [
                ["id": "yes", "name": "Allow"], ["id": "no", "name": "Don’t Allow", "no": true],
                ["id": "stop", "name": "Don’t Allow and Stop", "no": true],
                ["id": "never", "name": "Never allow git push", "no": true, "standing": true],
                ["id": "else", "name": "Something else", "no": true],
            ],
            "answer": ["by": "MacBook", "choice": choice],
        ])!
        let told = turn(
            #""line":"answers","refused":1,"answers":[{"ask":"a","said":"no","what":"git push","by":"MacBook"}]"#)
        // The computer's words come in the app's own language.
        let words = choice == "never" ? ChatWords.local(words) : words
        #expect(rows(told, [card], english) == ["refused | \(words) | MacBook"])
    }

    /// Nothing in a command can pass for something else.
    @Test func whatIsHiddenInACommandIsShown() {
        let told = turn(
            #""line":"passed","about":"tests","runs":[{"step":"s","kind":"tests","what":"make\ntest \u202ekcehc","how":"passed"}]"#
        )
        #expect(rows(told, [], english) == ["make test ‹U+202E›kcehc | passed"])
    }

    // MARK: The output

    @Test func anOutputIsCutIntoPartsFromItsEnd() {
        func texts(_ out: String) -> [String] { ChatRanOutput.parts(out, lines: 3, letters: 20).map(\.text) }
        #expect(texts("") == [] && texts("\n\n") == [])
        // Without the empty lines at its end; those within it stay.
        #expect(texts("one\n\n") == ["one"] && texts("a\n\n\nb") == ["a", "\n\nb"])
        #expect(texts("1\n2\n3\n4\n5\n6\n7") == ["1", "2\n3\n4", "5\n6\n7"])
        // Lines of Windows are lines, too.
        #expect(texts("1\r\n2\r\n3\r\n4\r\n") == ["1", "2\n3\n4"])
        // No more than so many letters, and a longer line in pieces.
        #expect(texts("1234567890\n1234567890\nabc") == ["1234567890", "1234567890\nabc"])
        let ten = "0123456789"
        #expect(texts("x\(ten)\(ten)\(ten)\(ten)\nend") == ["x", ten + ten, ten + ten, "end"])
        // What is here keeps its place as the rest comes over it.
        let whole = (1...200).map { "line \($0)" }.joined(separator: "\n")
        let all = ChatRanOutput.parts(whole)
        let end = ChatRanOutput.parts(String(whole.suffix(1_000)))
        #expect(all.map(\.text).joined(separator: "\n") == whole)
        #expect(end.count > 1 && Array(all.suffix(end.count - 1)) == Array(end.dropFirst()))
        // A colour that began further up holds in each part.
        let red = ChatRanOutput.parts("\u{1b}[31m1\n2\n3\n4", lines: 3, letters: 20)
        #expect(red.map(\.text) == ["1", "2\n3\n4"])
        #expect(red.allSatisfy { $0.lines.joined().allSatisfy { $0.pen.ink == .named(1) } })
    }

    // MARK: Where it stands

    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }
    private func step(_ id: String, _ more: [String: Any] = [:]) -> [String: Any] {
        ["id": id, "kind": "step", "turn": "t", "verb": "run", "title": "Ran", "what": "make \(id)", "state": "done"]
            .merging(more) { $1 }
    }

    @Test func itStandsUnderItsTurnWithOrWithoutLastWords() {
        func ids(_ items: [ChatItem], _ opened: Set<String> = []) -> [String] {
            ChatFeed.rows(items, state: nil, opened: opened).map(\.id)
        }
        let told = turn(#""line":"commands","n":2,"others":2"#)
        let words = item(["id": "w", "kind": "text", "turn": "t", "text": "Done."])
        let steps = [item(step("a")), item(step("b", ["verb": "read"])), item(step("c"))]
        #expect(ids([told] + steps + [words]) == ["turn-t", "w", "foot-t"])
        // A turn that changed no file and ended without a word has it, too,
        // folded or open; one that tells nothing has no foot, as before.
        #expect(ids([told] + steps) == ["turn-t", "foot-t"])
        #expect(ids([told] + steps, ["t"]) == ["turn-t", "steps-a", "foot-t"])
        #expect(ids([turn(nil)] + steps) == ["turn-t"] && ids([turn(nil)] + steps, ["t"]) == ["turn-t", "steps-a"])
        // Under what goes on in the background it is the turn's still.
        let goes = item(step("r", ["state": "doing"]))
        let running = turn(#""line":"running","about":"tests""#)
        #expect(ids([running, words, goes]) == ["turn-t", "w", "steps-r", "foot-t"])
        #expect(ids([turn(nil), words, goes]) == ["turn-t", "w", "steps-r"])
        // Not while the turn runs.
        #expect(
            ids([item(["id": "t", "kind": "turn", "began": 0, "ran": ran(#""line":"untested""#)]), words]) == [
                "turn-t", "w",
            ])
        // What was said into it and waits still is not the last of an open one.
        let waits = item(["id": "u", "kind": "user", "turn": "t", "text": "Go on", "state": "waiting"])
        #expect(ids([told] + steps + [waits], ["t"]) == ["turn-t", "steps-a", "foot-t"])
    }

    /// The turn, with each folded line that holds a command and what one
    /// stands inside of; the rest stays as it was.
    @Test func thoseWithoutARowAreOpenedInTheTurn() {
        let items = [
            turn(#""line":"commands","n":3,"others":3"#), item(step("a")), item(step("b", ["verb": "read"])),
            item(["id": "m", "kind": "text", "turn": "t", "text": "Now the rest"]),
            item(step("c", ["verb": "read"])), item(step("d", ["verb": "read"])),
            item(["id": "n", "kind": "text", "turn": "t", "text": "And these"]),
            item(step("h", ["verb": "agent"])), item(step("e", ["in": "h"])),
            item(["id": "w", "kind": "text", "turn": "t", "text": "Done."]),
        ]
        func opened(_ shows: ChatShows, _ before: Set<String> = []) -> Set<String> {
            ChatFeed.open("t", at: { $0["verb"]?.string == "run" }, items, state: nil, opened: before, shows: shows)
        }
        func shown(_ shows: ChatShows, _ opened: Set<String>) -> [String] {
            ChatFeed.rows(items, state: nil, opened: opened, shows: shows).flatMap { row -> [String] in
                if case .steps(_, _, let shown, _) = row { shown.map(\.id) } else { [] }
            }
        }
        #expect(opened(.hide) == ["t", "fold-a", "h"])
        #expect(shown(.hide, opened(.hide)) == ["a", "b", "h", "e"])
        #expect(opened(.everything) == opened(.hide) && shown(.everything, opened(.everything)) == ["a", "b", "h", "e"])
        // Of the messages alone only this brings steps, not a press on the turn's line.
        #expect(shown(.messages, opened(.messages)) == ["a", "b", "c", "d", "h", "e"])
        #expect(shown(.messages, ["t"]).isEmpty)
    }

    // MARK: In the conversation

    /// A long conversation with a turn that ran three commands at its
    /// beginning, and one that tells nothing after it.
    private func chat(_ told: String, more: [String: Any] = [:]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.begin(with: items(told, more: more))
        try await talk.appear()
        return talk
    }
    private func items(_ told: String?, more: [String: Any] = [:]) -> [[String: Any]] {
        var head: [String: Any] = [
            "id": "t", "kind": "turn", "began": 0, "ms": 72_000, "end": "done", "files": 3, "add": 64, "del": 12,
        ]
        head["ran"] = told.map(ran)
        return [
            ["id": "u", "kind": "user", "text": "Show the wait", "state": "sent"], head.merging(more) { $1 },
            step("s1", ["what": "npm test", "out": "the end of it\n", "cut": 2_000]), step("s2"), step("s3"),
            ["id": "w", "kind": "text", "turn": "t", "text": "The page shows it."],
        ]
    }
    private let stale =
        #""line":"stale","was":"passed","about":"tests","others":2,"runs":[{"step":"s1","kind":"tests","what":"npm test","how":"passed","passed":96,"ms":8200,"stale":true}]"#

    /// Beside the files and the copy where nothing is wrong; else over them,
    /// also where there is room beside them.
    @Test func whatIsWrongHasALineOfItsOwn() async throws {
        let (passed, failed) = (#""line":"passed","about":"tests","n":42"#, #""line":"failed","about":"build""#)
        for (told, over) in [(passed, false), (stale, true), (failed, true)] {
            let talk = try await chat(told)
            defer { talk.end() }
            try await talk.until { talk.shows("chat-ran") && talk.shows("chat-copy") }
            #expect(talk.label("chat-ran") == ChatRan(turn(told))?.line.words)
            let (ran, copy) = (try #require(talk.frame("chat-ran")), try #require(talk.frame("chat-copy")))
            #expect((ran.maxY <= copy.midY) == over, "\(ran) \(copy)")
            // Both are wholly in the conversation.
            let feed = try #require(talk.frame("chat-feed"))
            #expect(
                ran.minX >= feed.minX && copy.maxX <= feed.maxX && ran.maxX <= feed.maxX, "\(ran) \(copy) \(feed)")
        }
    }

    /// It may come some time after the turn ended, and again as what went on
    /// in the background ends: the last one told counts, in the sheet, too.
    @Test func whatIsToldAgainTakesThePlaceOfWhatWasTold() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: items(nil))
        try await talk.appear()
        try await talk.until { talk.shows("chat-copy") }
        #expect(!talk.shows("chat-ran"))
        for told in [#""line":"running","about":"tests""#, #""line":"passed","about":"tests","n":42"#] {
            talk.begin(with: items(told))
            try await talk.until { talk.label("chat-ran") == ChatRan(turn(told))?.line.words }
        }
        // There is no row to say of that one: its commands are in the turn.
        try await talk.press("chat-ran")
        #expect(talk.feed.sheet == nil && talk.feed.opened.contains("t"))
        talk.begin(with: items(stale))
        try await talk.until { talk.label("chat-ran") == ChatRan(turn(stale))?.line.words }
        try await talk.press("chat-ran")
        try await talk.until { talk.reads("npm test") && talk.shows("ran-others") }
        let failed =
            #""line":"failed","about":"tests","runs":[{"step":"s1","kind":"tests","what":"npm test","how":"failed","exit":7}]"#
        talk.begin(with: items(failed))
        let exit = String(localized: "exit \("7")")
        try await talk.until { talk.reads(exit) && !talk.shows("ran-others") }
        // The turn was gone back over: its sheet goes with it.
        talk.say(#"{"n":0,"gone":["t","s1","s2","s3","w"]}"#)
        try await talk.until { talk.feed.sheet == nil }
    }

    /// A run opens to what it printed: what the phone holds at once, and the
    /// rest as it comes. Where that does not come it says so; out of reach it
    /// asks by itself once the computer is back.
    @Test func aRunOpensToAllOfItsOutput() async throws {
        let talk = try await chat(stale)
        defer { talk.end() }
        talk.answers["item"] =
            #""item":{"id":"s1","kind":"step","verb":"run","what":"npm test","state":"done","out":"where it began\nthe end of it"}"#
        talk.refuses["item"] = "There is no such item."
        try await talk.press("chat-ran")
        try await talk.press("ran-run")
        try await talk.until { talk.reads("the end of it") && talk.shows("ran-again") }
        #expect(talk.asked("item").map { $0["id"] as? String } == ["s1"] && !talk.reads("where it began"))
        talk.refuses["item"] = nil
        talk.holds = ["item"]
        try await talk.press("ran-again")
        try await talk.until { talk.asked("item").count == 2 && !talk.shows("ran-again") }
        talk.lose()
        try await talk.until { talk.shows("ran-again") }
        #expect(talk.reads("the end of it"))
        talk.holds = []
        try await talk.reach()
        try await talk.until { talk.reads("where it began") && !talk.shows("ran-again") }
        #expect(talk.reads("the end of it") && talk.asked("item").count == 3)
        // The way back leads to the rows.
        talk.feed.ranPath = []
        try await talk.until { talk.shows("ran-others") }
    }

    /// A run that goes on, of which the phone holds nothing, as at the
    /// beginning of a long turn: what it has printed by now is shown, and is
    /// not taken for all of it, neither while the phone is told how it goes on
    /// nor once it has ended.
    @Test(arguments: [false, true]) func whatARunPrintedSoFarIsNotAllOfIt(goesOn: Bool) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        func answers(_ state: String, _ out: String) {
            talk.answers["item"] =
                #""item":{"id":"s1","kind":"step","verb":"run","what":"npm test","state":"\#(state)","out":"\#(out)"}"#
        }
        let without = items(
            #""line":"running","about":"tests","runs":[{"step":"s1","kind":"tests","what":"npm test","how":"running"}]"#
        ).filter { $0["id"] as? String != "s1" }
        answers("doing", "so far")
        talk.begin(with: without)
        try await talk.appear()
        try await talk.press("chat-ran")
        try await talk.press("ran-run")
        try await talk.until { talk.reads("so far") }
        if goesOn {
            talk.begin(with: without + [step("s1", ["what": "npm test", "state": "doing", "out": "so far and on"])])
            try await talk.until { talk.reads("so far and on") }
        }
        #expect(talk.asked("item").count == 1)
        answers("done", "where it began\\nthe end of it")
        talk.begin(with: items(stale))
        try await talk.until { talk.reads("where it began") && talk.reads("the end of it") }
        #expect(talk.asked("item").count == 2 && !talk.reads("so far"))
    }

    /// What a run printed, of so many lines.
    private func lines(_ count: Int) -> String {
        (1...count).map { "\($0) " + String(repeating: "the queue holds what waits ", count: 3) }
            .joined(separator: "\n") + "\nthe end of it\n"
    }
    /// How far what is in sight of it stands over its end.
    private func short(_ page: UIScrollView) -> CGFloat {
        page.contentSize.height + page.adjustedContentInset.bottom - page.bounds.height - page.contentOffset.y
    }
    private func stands(atTheTop page: UIScrollView) -> Bool {
        abs(page.contentOffset.y + page.adjustedContentInset.top) < 1
    }
    /// A tap on the status bar. A page takes itself for one that a person
    /// moved from then on, as after a finger, but not where only its place is
    /// set.
    private func tapTheStatusBar(_ talk: ScriptedChat, over page: UIScrollView) async throws {
        let tap = NSSelectorFromString("_scrollToTopIfPossible:")
        typealias Tap = @convention(c) (UIScrollView, Selector, Bool) -> Void
        unsafeBitCast(try #require(page.method(for: tap)), to: Tap.self)(page, tap, true)
        try await talk.until { stands(atTheTop: page) && !page.isScrollAnimating }
        try await Task.sleep(for: .milliseconds(400))
    }

    /// As a finger leaves it, so far over its end.
    private func leave(_ page: UIScrollView, over end: CGFloat) async throws {
        page.contentOffset.y += short(page) - end
        try await Task.sleep(for: .milliseconds(100))
    }

    /// The page of these words, at rest: the sheet has the whole height for it.
    private func atRest(_ talk: ScriptedChat, over words: String) async throws -> UIScrollView {
        try await talk.until {
            talk.sheet?.selectedDetentIdentifier == .large && talk.scroll(over: words) != nil
        }
        try await Task.sleep(for: .milliseconds(400))
        return try #require(talk.scroll(over: words))
    }
    /// The page of an output with so many lines on the phone, of so many on the
    /// computer: the rest is asked for and not here yet. Pressed, or `open` as
    /// its sheet is made, as after a Duo was folded.
    private func output(_ talk: ScriptedChat, here: Int, all: Int, open: Bool = false) async throws -> UIScrollView {
        var said = items(stale)
        said[2]["out"] = lines(all)
        said[2]["cut"] = nil
        talk.answers["item"] =
            "\"item\":" + String(decoding: try JSONSerialization.data(withJSONObject: said[2]), as: UTF8.self)
        talk.holds = ["item"]
        if here < all { (said[2]["out"], said[2]["cut"]) = (lines(here), 2_000) }
        talk.begin(with: said)
        try await talk.appear()
        if open {
            talk.feed.openRan(of: turn(stale))
            talk.feed.ranPath = [try #require(talk.feed.ran(in: "t")?.runs.first)]
        } else {
            try await talk.press("chat-ran")
            try await talk.press("ran-run")
        }
        let page = try await atRest(talk, over: "the end of it")
        #expect(talk.asked("item").count == (here < all ? 1 : 0) && short(page) < 1)
        return page
    }

    /// One longer than its page opens at its end, and one that comes to be
    /// longer stands there once the rest has come over it, also as the page
    /// becomes lower and higher, on a phone on its side and back. From there
    /// it can be left: part after part is laid out on the way up, and none of
    /// them takes anyone back.
    @Test(arguments: [(30, 30), (250, 250), (3, 250)]) func anOutputStandsAtItsEnd(here: Int, all: Int) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let page = try await output(talk, here: here, all: all)
        if here < all { talk.reply(to: "item") }
        try await talk.until { page.contentSize.height > page.bounds.height && abs(short(page)) < 1 }
        let window = try #require(page.window)
        let height = page.bounds.height
        for by in [-160, 160] as [CGFloat] {
            window.frame.size.height += by
            try await talk.until { (page.bounds.height < height) == (by < 0) && abs(short(page)) < 1 }
        }
        try await tapTheStatusBar(talk, over: page)
        #expect(stands(atTheTop: page))
    }

    /// A sheet that is made with it open has no bar yet as it lays it out.
    @Test func anOutputThatIsOpenFromTheStartStandsAtItsEnd() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let page = try await output(talk, here: 60, all: 60, open: true)
        #expect(abs(short(page)) < 1)
    }

    /// The rest comes over what is read: whoever went up before it was there
    /// reads on where they were.
    @Test func theRestComesOverWhatIsRead() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let page = try await output(talk, here: 60, all: 250)
        let height = page.contentSize.height
        try await tapTheStatusBar(talk, over: page)
        try await leave(page, over: 200)
        talk.reply(to: "item")
        try await talk.until { page.contentSize.height > 2 * height }
        try await Task.sleep(for: .milliseconds(400))
        #expect(abs(short(page) - 200) < 1)
    }

    /// One that goes on is followed at its end, also from where it still had
    /// room on its page. Whoever went up stays there, be it by a line, and is
    /// taken along again once they came back.
    @Test func oneThatGoesOnIsFollowedAtItsEndAlone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        var said = items(stale)
        said[2]["state"] = "doing"
        func prints(_ count: Int) {
            said[2]["out"] = lines(count)
            talk.begin(with: said)
        }
        prints(5)
        try await talk.appear()
        try await talk.press("chat-ran")
        try await talk.press("ran-run")
        let page = try await atRest(talk, over: "5 the queue")
        #expect(short(page) < 0)
        for count in [90, 100] {
            prints(count)
            try await talk.until { talk.scroll(over: "\(count) the queue") === page && abs(short(page)) < 1 }
        }
        try await tapTheStatusBar(talk, over: page)
        prints(110)
        try await talk.until { talk.scroll(over: "110 the queue") === page }
        #expect(stands(atTheTop: page))
        try await leave(page, over: 24)
        let place = page.contentOffset.y
        prints(120)
        try await talk.until { talk.scroll(over: "120 the queue") === page && short(page) > 25 }
        #expect(abs(page.contentOffset.y - place) < 1)
        try await leave(page, over: 0)
        prints(130)
        try await talk.until { talk.scroll(over: "130 the queue") === page && abs(short(page)) < 1 }
    }

    /// With a run open the sheet has the whole height and no other, also where
    /// it was open from the start, as after a Duo was folded. The way back
    /// leads to the height of its rows.
    @Test func anOpenRunHasTheWholeHeight() async throws {
        let talk = try await chat(stale)
        defer { talk.end() }
        talk.refuses["item"] = "There is no such item."
        talk.feed.openRan(of: turn(stale))
        talk.feed.ranPath = [try #require(talk.feed.ran(in: "t")?.runs.first)]
        try await talk.until { talk.shows("ran-command") }
        try await talk.until { talk.sheet?.detents.count == 1 && talk.sheet?.selectedDetentIdentifier == .large }
        talk.feed.ranPath = []
        try await talk.until { talk.shows("ran-others") }
        try await talk.until { talk.sheet?.detents.count == 2 && talk.sheet?.selectedDetentIdentifier != .large }
    }

    /// A press on the others closes the sheet and brings their turn into
    /// sight, its commands under it.
    @Test func theOthersAreShownInTheirTurn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        // As many as come with the first part of a chat.
        let later = (1...10).flatMap { n -> [[String: Any]] in
            [
                ["id": "u\(n)", "kind": "user", "text": "And \(n)?", "state": "sent"],
                ["id": "t\(n)", "kind": "turn", "began": 0, "ms": 4_000, "end": "done"],
                ["id": "w\(n)", "kind": "text", "turn": "t\(n)", "text": "That one, too."],
            ]
        }
        talk.begin(with: items(stale) + later)
        try await talk.appear()
        try await talk.until { talk.reads("And 10?") }
        #expect(!talk.reads("make s2"))
        talk.feed.openRan(of: turn(stale))
        try await talk.press("ran-others")
        try await talk.until { talk.feed.sheet == nil && talk.feed.sought == nil && talk.reads("make s2") }
        #expect(talk.reads("make s3"))
    }
}
