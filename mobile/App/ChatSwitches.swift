import MoonshipBridge
import SwiftUI

/// Beside a chat's model: that it answers sooner, and that Claude works with many agents by itself.
struct ChatSwitches: View {
    let feed: ChatFeed

    static func ids(_ state: ChatState?) -> [String] { ["fast", "ultracode"].filter { ChatStart.option(state, $0) != nil } }

    var body: some View {
        ForEach(Self.ids(feed.state), id: \.self) { id in
            let option = ChatStart.option(feed.state, id)
            VStack(alignment: .leading, spacing: 2) {
                Toggle(
                    isOn: Binding {
                        option?["value"]?.string == "on"
                    } set: {
                        feed.ask(["do": "option", "id": id, "value": $0 ? "on" : "off"])
                    }
                ) {
                    Text(id == "fast" ? "Fast Mode" : "Ultracode")
                }
                .toggleStyle(GreenSwitch()).disabled(ChatStart.locked(option) || !feed.ready)
                .accessibilityIdentifier("chat-switch-" + id)
                Group {
                    if let why = ChatStart.why(option) {
                        Text(verbatim: why)
                    } else {
                        Text(id == "fast" ? "The same model answers sooner and costs more." : "Claude works with many agents by itself.")
                    }
                }
                .font(.footnote).foregroundStyle(Ink.secondary)
            }
            .padding(.vertical, 8)
        }
    }
}
