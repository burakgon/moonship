import MoonshipBridge
import SwiftUI
import WebKit

/// The sign-in to a server that a chat's agent began, in a page of this phone: its computer's browser is not needed
/// for it (0.54).
struct ChatSignIn: Identifiable {
    let id = UUID()
    let server: String
    let url: URL
    /// The address its service comes back to, on the agent's computer: it is not opened here but handed over, whole.
    let returns: String?
    /// The agent takes the address that the browser ended on.
    let finishes: Bool

    /// None where its answer names no page of the web.
    init?(_ answer: [String: ChatValue], to server: String) {
        guard let url = answer["url"]?.string.flatMap(URL.init(string:)), ["https", "http"].contains(url.scheme?.lowercased()),
            url.host() != nil
        else { return nil }
        (self.server, self.url) = (server, url)
        returns = answer["returns"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        finishes = answer["finish"]?.bool == true || returns != nil
    }

    /// Whether this is where the service comes back to: that very address, or it with more behind it.
    func isBack(_ address: String) -> Bool {
        guard let returns, address.hasPrefix(returns) else { return false }
        let rest = address.dropFirst(returns.count)
        return rest.isEmpty || returns.hasSuffix("/") || "?#/".contains(rest.first ?? " ")
    }
}

/// Its page. A service that lets nobody in from such a page is opened in the phone's own browser: the address it ends
/// on, which leads nowhere there, is pasted here then.
struct ChatSignInSheet: View {
    let sign: ChatSignIn
    /// Hands the address over; why it was not taken, in words.
    let finish: (String) async -> String?
    @State private var page: ChatSignInPage
    @State private var problem: String?
    @State private var isGiven = false
    /// It was opened in the phone's browser: how it goes on is said.
    @State private var isOutside = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    init(sign: ChatSignIn, finish: @escaping (String) async -> String?) {
        (self.sign, self.finish) = (sign, finish)
        _page = State(initialValue: ChatSignInPage(sign))
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if let problem { line(Text(verbatim: problem), Ink.failedText).accessibilityIdentifier("sign-in-problem") }
                if isOutside || page.isStuck { outside }
                ZStack {
                    ChatSignInWeb(web: page.web)
                    if isGiven { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity).background(.regularMaterial) }
                }
            }
            .overlay(alignment: .top) {
                if page.loads { ProgressView(value: page.progress).progressViewStyle(.linear).accessibilityHidden(true) }
            }
            .navigationTitle(Text("Sign in to \(ReviewSource.visible(sign.server))")).navigationBarTitleDisplayMode(.inline)
            .barSubtitle(page.host)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", role: .cancel) { dismiss() } }
                ToolbarItem(placement: .primaryAction) {
                    Menu("More", systemImage: "ellipsis") {
                        Button("Load Again", systemImage: "arrow.clockwise") { page.web.reload() }
                        Button("Open in Browser", systemImage: "safari", action: leave)
                        Button("Copy Link", systemImage: "link") { UIPasteboard.general.string = sign.url.absoluteString }
                    }
                    .accessibilityIdentifier("sign-in-more")
                }
            }
        }
        .interactiveDismissDisabled()
        .onChange(of: page.back) { _, address in if let address { give(address) } }
        .onDisappear { page.web.stopLoading() }
        .accessibilityIdentifier("chat-sign-in")
    }

    private func line(_ words: Text, _ ink: Color) -> some View {
        words.font(.footnote).foregroundStyle(ink).frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Measure.margin).padding(.vertical, 8)
    }

    @ViewBuilder private var outside: some View {
        if sign.finishes {
            VStack(alignment: .leading, spacing: 6) {
                Text("Sign in there. The page it ends on does not open: copy its address and paste it here.")
                    .font(.footnote).foregroundStyle(Ink.secondary)
                PasteButton(payloadType: String.self) { if let first = $0.first { give(first) } }
                    .buttonBorderShape(.capsule).accessibilityIdentifier("sign-in-paste")
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, Measure.margin).padding(.vertical, 8)
        } else {
            line(Text("Sign in there and come back: this server is connected by itself then."), Ink.secondary)
        }
    }

    private func leave() {
        isOutside = true
        openURL(sign.url)
    }

    private func give(_ address: String) {
        guard !isGiven else { return }
        (isGiven, problem) = (true, nil)
        Task {
            let why = await finish(address.trimmingCharacters(in: .whitespacesAndNewlines))
            isGiven = false
            if let why { problem = why } else { dismiss() }
        }
    }
}

/// The page itself: nothing of a sign-in stays in the app after it.
@MainActor @Observable final class ChatSignInPage: NSObject, WKNavigationDelegate, WKUIDelegate {
    let web: WKWebView
    /// The address the service came back to.
    private(set) var back: String?
    private(set) var loads = true
    private(set) var progress = 0.0
    private(set) var host = ""
    /// The service says that it lets nobody in from a page inside an app.
    private(set) var isStuck = false
    @ObservationIgnored private let sign: ChatSignIn
    @ObservationIgnored private var watching = [NSKeyValueObservation]()

    init(_ sign: ChatSignIn) {
        self.sign = sign
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: .zero, configuration: configuration)
        super.init()
        (web.navigationDelegate, web.uiDelegate) = (self, self)
        web.allowsBackForwardNavigationGestures = true
        watching = [
            web.observe(\.isLoading) { [weak self] _, _ in Task { @MainActor in self?.looks() } },
            web.observe(\.estimatedProgress) { [weak self] _, _ in Task { @MainActor in self?.looks() } },
            web.observe(\.url) { [weak self] _, _ in Task { @MainActor in self?.looks() } },
        ]
        web.load(URLRequest(url: sign.url))
    }

    private func looks() {
        (loads, progress, host) = (web.isLoading, web.estimatedProgress, web.url?.host() ?? sign.url.host() ?? "")
        // Google's page for a browser it does not take.
        if web.url?.absoluteString.contains("disallowed_useragent") == true { isStuck = true }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        if action.targetFrame?.isMainFrame != false, sign.isBack(url.absoluteString) {
            back = url.absoluteString
            return .cancel
        }
        switch url.scheme?.lowercased() {
        case "https", "http", "about", "blob", "data": return .allow
        default: return .cancel
        }
    }

    /// Services open a window of their own for it: it goes on in this one.
    func webView(
        _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        if action.targetFrame == nil { webView.load(action.request) }
        return nil
    }
}

private struct ChatSignInWeb: UIViewRepresentable {
    let web: WKWebView
    func makeUIView(context: Context) -> WKWebView { web }
    func updateUIView(_ web: WKWebView, context: Context) {}
}
