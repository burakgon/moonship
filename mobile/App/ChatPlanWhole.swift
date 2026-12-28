import MoonshipBridge
import SwiftUI

/// Under a plan: Show All of a long one, which stands folded to its beginning, and Save to Project.
struct ChatPlanFoot: View {
    let item: ChatItem
    let feed: ChatFeed
    let long: Bool
    @State private var saves = false
    @State private var asks = false
    /// Where it lies now: "add-a-login.md in orbit".
    @State private var saved: String?
    @State private var why: String?
    @State private var there = ""
    @State private var place = ""

    private static let lines = 20, letters = 900, first = 14

    static func isLong(_ item: ChatItem) -> Bool {
        !item.open && (item.text.count > letters || item.text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).count > lines)
    }

    static func isOpen(_ item: ChatItem, _ feed: ChatFeed) -> Bool { feed.opened.contains("whole-" + item.id) }

    /// The blocks a folded one begins with.
    static func beginning(_ places: [MarkdownPlace]) -> Int { max(1, places.prefix { $0.lines.lowerBound < first }.count) }

    var body: some View {
        let saver = !item.open && feed.state?.can.contains("save-plan") == true
        if long || saver {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: Measure.margin) {
                    if long {
                        let open = Self.isOpen(item, feed)
                        Button(open ? "Show Less" : "Show All") {
                            if feed.opened.remove("whole-" + item.id) == nil { feed.opened.insert("whole-" + item.id) }
                        }
                        .accessibilityIdentifier("chat-plan-whole")
                    }
                    if saver {
                        Button("Save to Project") { save() }.disabled(saves || !feed.ready).accessibilityIdentifier("chat-plan-save")
                            .askBeside(Text("Replace \(there)?"), isPresented: $asks,
                                message: Text("\(place) has a file of that name already. This plan would take its place.")
                            ) {
                                Button("Replace", role: .destructive) { save(over: true) }.identified("chat-plan-over")
                            }
                    }
                }
                .buttonStyle(.plain).chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Ink.secondary)
                .frame(minHeight: Measure.target)
                if let words = why ?? saved {
                    Text(verbatim: words).chatFont(size: ChatType.small)
                        .foregroundStyle(why == nil ? Ink.secondary : Ink.failedText).fixedSize(horizontal: false, vertical: true)
                        .padding(.bottom, 4).accessibilityIdentifier("chat-plan-saved")
                }
            }
        }
    }

    private func save(over: Bool = false) {
        saves = true
        (saved, why) = (nil, nil)
        var line: [String: Any] = ["do": "save-plan", "id": item.id]
        if over { line["over"] = true }
        Task {
            defer { saves = false }
            do {
                let answer = try await feed.session.request(line, again: false)
                let name = ReviewSource.visible(answer["name"]?.string ?? "")
                let folder = ReviewSource.visible(answer["in"]?.string ?? "")
                if answer["there"]?.bool == true {
                    (there, place, asks) = (name, folder, true)
                } else {
                    saved = String(localized: "Saved in \(folder) as \(name)")
                }
            } catch ChatFailure.refused(let words) {
                why = words
            } catch {
                why = String(localized: "The computer did not answer. Try again.")
            }
        }
    }
}
