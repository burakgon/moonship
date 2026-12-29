import SwiftUI

/// How much of the conversations is kept on this device, as a row says it.
struct KeptChatsSize: View {
    @State private var bytes: Int?

    var body: some View {
        Text(verbatim: bytes.map(Self.says) ?? "")
            .task { bytes = await Self.read() }
    }

    static func says(_ bytes: Int) -> String { Int64(bytes).formatted(.byteCount(style: .file, spellsOutZero: false)) }
    static func read() async -> Int { await Task.detached { KeptChats.shared.size() }.value }
}

/// What is kept so that a chat stands there at once, and the way to let it go.
struct KeptChatsPage: View {
    @State private var bytes: Int?
    @State private var asks = false
    @State private var problem: String?

    var body: some View {
        Form {
            Section {
                Text(bytes.map { "\(KeptChatsSize.says($0)) on this phone" } ?? "…").monospacedDigit()
                Button("Clear", role: .destructive) { asks = true }
                    .disabled((bytes ?? 0) == 0).accessibilityIdentifier("kept-chats-clear")
                    .askBeside(
                        Text("Clear the chats kept on this phone?"), isPresented: $asks,
                        message: Text(
                            "They stay on your computers and are loaded again as you open them. What you have written and not sent stays.")
                    ) {
                        Button("Clear", role: .destructive, action: clear).accessibilityIdentifier("kept-chats-clear-now")
                    }
                if let problem { Text(verbatim: problem).foregroundStyle(Ink.waitingText) }
            }
        }
        .navigationTitle("Kept Chats").navigationBarTitleDisplayMode(.inline)
        .task { bytes = await KeptChatsSize.read() }
    }

    private func clear() {
        Task {
            do {
                try await KeptChats.shared.clear()
                problem = nil
            } catch { problem = error.localizedDescription }
            bytes = await KeptChatsSize.read()
        }
    }
}
