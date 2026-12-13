import Foundation
import MoonshipBridge
import SwiftUI
import WebKit

struct PageReport: Decodable, Sendable {
    struct Resource: Decodable, Sendable {
        let type: String
        let origin: String
        let status: Int
        let duration: Double
        let bytes: Int
    }
    let width, height, contentWidth, contentHeight: Int
    let elements, headings, missingDescriptions, resourceCount: Int
    let firstByte, interactive, complete: Double
    let resources: [Resource]

    /// Work in WebKit's separate content world. The snapshot contains no site
    /// JavaScript, local storage, text, form values, headers or URL paths.
    static let script = #"""
        const start = performance.getEntriesByType("navigation")[0];
        const all = performance.getEntriesByType("resource");
        const ms = n => Number.isFinite(n) ? Math.max(0,n) : 0;
        const resources = all.slice(-120).map(e => {
            let origin = "—";
            try {
                const u = new URL(e.name);
                if (u.protocol === "https:" || u.protocol === "http:") {
                    origin = u.origin === location.origin ? "" : u.hostname.slice(0,240);
                }
            } catch { }
            return {type:e.initiatorType.slice(0,36),origin,
                    status:e.responseStatus || 0, duration:ms(e.duration),bytes:e.transferSize || 0};
        });
        return JSON.stringify({
            width:innerWidth,height:innerHeight,
            contentWidth:document.documentElement.scrollWidth,
            contentHeight:document.documentElement.scrollHeight,
            elements:document.getElementsByTagName('*').length,
            headings:document.querySelectorAll('h1,h2,h3,h4,h5,h6').length,
            missingDescriptions:document.querySelectorAll('img:not([alt])').length,
            firstByte:ms(start?.responseStart),interactive:ms(start?.domInteractive),complete:ms(start?.loadEventEnd),
            resourceCount:all.length,resources
        });
        """#

    @MainActor static func read(_ page: Page) async throws -> Self {
        guard let url = page.web.url, page.failure == nil else { throw BridgeFailure.disconnected }
        let result = try await page.web.callAsyncJavaScript(
            script, arguments: [:], in: nil, contentWorld: .defaultClient)
        guard url == page.web.url, let json = result as? String, json.utf8.count <= 256 * 1024 else {
            throw BridgeFailure.malformed
        }
        return try JSONDecoder().decode(Self.self, from: Data(json.utf8))
    }
}

struct PageInspector: View {
    let page: Page
    @State private var value: PageReport?
    @State private var expired: String?
    @State private var inspection = false
    @State private var confirm = false
    @State private var request = UUID()

    var body: some View {
        List {
            Section {
                Toggle(
                    "Allow Safari Web Inspector",
                    isOn: Binding(
                        get: { inspection },
                        set: { enabled in
                            if enabled {
                                confirm = true
                            } else {
                                page.inspectable = false
                                inspection = false
                            }
                        }))
            } footer: {
                Text("Applies only to this tab. Inspection stops when you close the tab or leave Moonship.")
            }
            if let value {
                Section("Page load") {
                    if value.firstByte > 0 { LabeledContent("First byte", value: TimingSamples.time(value.firstByte)) }
                    if value.interactive > 0 {
                        LabeledContent("DOM interactive", value: TimingSamples.time(value.interactive))
                    }
                    if value.complete > 0 { LabeledContent("Load complete", value: TimingSamples.time(value.complete)) }
                    LabeledContent("Resources", value: String(value.resourceCount))
                }
                Section("Document") {
                    LabeledContent("Viewport", value: "\(value.width) × \(value.height)")
                    LabeledContent("Page size", value: "\(value.contentWidth) × \(value.contentHeight)")
                    LabeledContent("Elements", value: String(value.elements))
                    LabeledContent("Headings", value: String(value.headings))
                    LabeledContent("Images without alt", value: String(value.missingDescriptions))
                    if value.contentWidth > value.width {
                        Label("Horizontal overflow", systemImage: "arrow.left.and.right").foregroundStyle(
                            StatusInk.waiting.color)
                    }
                }
                if !value.resources.isEmpty {
                    Section {
                        ForEach(value.resources.indices, id: \.self) { i in
                            let resource = value.resources[i]
                            VStack(alignment: .leading, spacing: 5) {
                                HStack {
                                    Text(verbatim: resource.type).font(.subheadline.weight(.medium))
                                    if resource.status > 0 {
                                        Text(verbatim: String(resource.status)).font(.caption.monospaced())
                                            .foregroundStyle(
                                                resource.status < 400 ? Color.secondary : StatusInk.waiting.color)
                                    }
                                    Spacer()
                                    Text(verbatim: TimingSamples.time(resource.duration)).monospacedDigit().font(
                                        .footnote)
                                }
                                HStack {
                                    if resource.origin.isEmpty {
                                        Text("This site")
                                    } else {
                                        Text(verbatim: resource.origin).lineLimit(1)
                                    }
                                    Spacer()
                                    if resource.bytes > 0 {
                                        Text(verbatim: resource.bytes.formatted(.byteCount(style: .file)))
                                    }
                                }.font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    } header: {
                        Text("Network")
                    } footer: {
                        Text("Up to 120 recent resources. Sites may restrict timing, status and size details.")
                    }
                }
            } else if let expired {
                RetryNotice(error: expired) { request = UUID() }
            } else {
                ProgressView()
            }
        }
        .sheetTitle("Inspect page")
        .toolbar { Button("Refresh", systemImage: "arrow.clockwise") { request = UUID() } }
        .onChange(of: page.inspectable, initial: true) { _, enabled in inspection = enabled }
        .confirmationDialog("Allow inspection of this tab?", isPresented: $confirm, titleVisibility: .visible) {
            Button("Allow inspection") { page.inspectable = true }
        } message: {
            Text("A paired Mac using Safari Web Inspector can see and change the page, including private content.")
        }
        .task(id: request) {
            expired = nil
            do {
                let report = try await PageReport.read(page)
                if !Task.isCancelled { value = report }
            } catch {
                if !Task.isCancelled {
                    value = nil
                    expired = error.localizedDescription
                }
            }
        }
    }
}
