import MoonshipBridge
import SwiftUI
import WebKit

struct WebSearch: View {
    let page: Page
    @Binding var presented: Bool
    @State private var text = ""
    @State private var absent = false
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 5) {
            TextField("Find on page", text: $text).literalInput().focused($focused)
                .onSubmit { Task { await search(false) } }
            Button("Previous", systemImage: "chevron.up") { Task { await search(true) } }
            Button("Next", systemImage: "chevron.down") { Task { await search(false) } }
            Button("Done", systemImage: "xmark") { presented = false }
        }.labelStyle(.iconOnly)
            .padding(.horizontal, 14).frame(minHeight: 44).background(.bar)
            .overlay(alignment: .bottom) {
                if absent && !text.isEmpty { Text("No matches").font(.caption).offset(y: 5) }
            }
            .task(id: text) {
                try? await Task.sleep(for: .milliseconds(150))
                if !Task.isCancelled { await search(false) }
            }
            .onAppear { focused = true }
            .onDisappear { page.web.find("", configuration: WKFindConfiguration(), completionHandler: { _ in }) }
    }
    private func search(_ backwards: Bool) async {
        let config = WKFindConfiguration()
        config.backwards = backwards
        config.wraps = true
        let value = text
        let found = try? await page.web.find(value, configuration: config)
        if value == text && !Task.isCancelled { absent = found?.matchFound != true }
    }
}

struct PickedElement: Identifiable {
    let id = UUID()
    let location, tag, selector, size, font, foreground, background: String

    var summary: String {
        [location, selector, size, font, "color: \(foreground)", "background: \(background)"].joined(separator: "\n")
    }
}

extension Page {
    /// This is an explicit one-shot inspection, in an isolated content world.
    /// Do not read form values, cookies, text content or URL query parameters.
    func pick(x: CGFloat, y: CGFloat) async throws -> PickedElement {
        guard (0...1).contains(x), (0...1).contains(y), let url = displayURL else { throw BridgeFailure.malformed }
        let script = #"""
            const v = window.visualViewport;
            const node = document.elementFromPoint(x * (v?.width || innerWidth) + (v?.offsetLeft || 0),
                                                    y * (v?.height || innerHeight) + (v?.offsetTop || 0));
            if (!node) return null;
            function path(el) {
              const parts = [];
              for (let depth = 0; el && depth < 9; depth++, el = el.parentElement) {
                if (el.id && el.id.length <= 96) {
                  const id = '#' + CSS.escape(el.id);
                  if (document.querySelectorAll(id).length === 1) { parts.unshift(id); break; }
                }
                let name = el.localName;
                let n = 1;
                for(let prev = el.previousElementSibling; prev; prev = prev.previousElementSibling) {
                  if (prev.localName === name) n++;
                }
                parts.unshift(name + ':nth-of-type(' + n + ')');
              }
              return parts.join(' > ').slice(0,2048);
            }
            const rect = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return {
              tag: node.localName.slice(0,64), selector: path(node),
              size: Math.round(rect.width) + ' × ' + Math.round(rect.height) + ' px',
              font: (style.fontWeight + ' ' + style.fontSize + ' ' + style.fontFamily).slice(0,300),
              foreground: style.color.slice(0,100), background: style.backgroundColor.slice(0,100)
            };
            """#
        let value = try await web.callAsyncJavaScript(
            script, arguments: ["x": x, "y": y], in: nil, contentWorld: .defaultClient)
        guard url == displayURL, let result = value as? [String: String],
            let tag = result["tag"], let selector = result["selector"], let size = result["size"],
            let font = result["font"], let foreground = result["foreground"], let background = result["background"]
        else { throw BridgeFailure.remote(String(localized: "Choose an element on the page.")) }
        var parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        parts?.query = nil
        parts?.fragment = nil
        return .init(
            location: parts?.url?.absoluteString ?? "", tag: tag, selector: selector, size: size,
            font: font, foreground: foreground, background: background)
    }
}

struct ElementInfo: View {
    let data: PickedElement
    let terminal: Terminal?
    @Environment(\.dismiss) private var dismiss
    @State private var copied = false
    var body: some View {
        Form {
            Section {
                Text(verbatim: data.selector).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                Button(copied ? "Copied" : "Copy selector", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = data.selector
                    copied = true
                }
            } header: {
                Text(verbatim: "<\(data.tag)>")
            }
            Section {
                LabeledContent("Size", value: data.size)
                LabeledContent("Font", value: data.font)
                LabeledContent("Text color", value: data.foreground)
                LabeledContent("Background", value: data.background)
                Text(verbatim: data.location).font(.footnote).textSelection(.enabled).foregroundStyle(.secondary)
            }
            Section {
                ShareLink(item: data.summary)
                if let terminal, !terminal.raw {
                    Button("Add to agent draft", systemImage: "bubble.left.and.text.bubble.right") {
                        if !terminal.agent.text.isEmpty { terminal.agent.text += "\n\n" }
                        terminal.agent.text += data.summary
                        dismiss()
                    }
                }
            }
        }
        .sheetTitle("Inspect element")
    }
}
