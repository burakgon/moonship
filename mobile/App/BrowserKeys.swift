import MoonshipBridge
import SwiftUI

extension Browser {
    enum Instruction: String, CaseIterable {
        case address, newTab, reopen, groups, find, pick, markup, record, inspector
        var title: String {
            switch self {
            case .address: String(localized: "Open URL")
            case .newTab: String(localized: "New browser tab")
            case .reopen: String(localized: "Reopen last tab")
            case .groups: String(localized: "Tab groups")
            case .find: String(localized: "Find on page")
            case .pick: String(localized: "Pick element")
            case .markup: String(localized: "Capture and mark up")
            case .record: String(localized: "Record page")
            case .inspector: String(localized: "Inspect page")
            }
        }
        var symbol: String {
            switch self {
            case .address: "globe"
            case .newTab: "plus.square"
            case .reopen: "arrow.uturn.backward"
            case .groups: "rectangle.stack"
            case .find: "magnifyingglass"
            case .pick: "scope"
            case .markup: "pencil.tip.crop.circle"
            case .record: "record.circle"
            case .inspector: "hammer"
            }
        }
        var keywords: String {
            let other =
                switch self {
                case .groups: "save restore saved tabs kaydet geri yükle"
                case .markup: "annotate screenshot feedback ekran görüntüsü"
                case .address: "link url port web"
                case .inspector: "developer tools devtools console webkit"
                default: ""
                }
            return "browser tarayıcı " + other
        }

        @MainActor static func available(in browser: Browser) -> [Self] {
            allCases.filter {
                switch $0 {
                case .address, .newTab, .groups: true
                case .reopen: !browser.closed.isEmpty
                case .record:
                    browser.current?.recorder.clip == nil && browser.current?.recorder.started == nil
                        && browser.current != nil
                default: browser.current != nil
                }
            }
        }
    }

    func switchPage(by amount: Int) {
        guard !pages.isEmpty, let index = pages.firstIndex(where: { $0.id == selected }) else { return }
        selected = pages[(pages.count + index + amount % pages.count) % pages.count].id
    }

    func reopen() {
        guard let url = closed.last, !loading else { return }
        visit(url.absoluteString)
        if failure == nil && pending == nil { _ = closed.popLast() } else if pending != nil { reopening = url }
    }
}

extension Page {
    var label: String {
        title.isEmpty ? displayURL?.host ?? site.url.host ?? String(localized: "Browser") : title
    }
}

extension Fleet {
    func showPage(_ page: Page, in host: Computer, terminal id: TerminalID) {
        guard !locked, computers.contains(where: { $0 === host }),
            let t = host.terminals[id], t.browser.pages.contains(where: { $0 === page })
        else { return }
        select(host, id)
        t.keyboard = false
        t.browser.selected = page.id
        panel = .browser(host.id)
    }
}
