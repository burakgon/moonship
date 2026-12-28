import MoonshipBridge
import UIKit

/// What a finger that is held on a link or a file in a chat's words can do with it. On any other word it marks.
struct ChatLinkMenu {
    enum Act: Equatable { case open, changes, copyPath, copyLink, share }

    /// The file's whole path, or where the link leads.
    let title: String
    let acts: [Act]
    let url: URL

    /// `folder`: where the conversation is. `changed`: a turn changed this file.
    init(_ url: URL, folder: String, changed: (ChatLink) -> Bool) {
        self.url = url
        if let file = ChatLink(url: url) {
            title = FolderPath.short(file.whole(from: folder)) + (file.line.map { ":\($0)" } ?? "")
            acts = changed(file) ? [.open, .changes, .copyPath, .share] : [.open, .copyPath, .share]
        } else {
            let page = ["http", "https"].contains(url.scheme?.lowercased() ?? "")
            title = page ? url.host(percentEncoded: false) ?? url.absoluteString : url.absoluteString
            acts = page ? [.open, .copyLink, .share] : [.copyLink]
        }
    }

    static func name(_ act: Act) -> String {
        switch act {
        case .open: String(localized: "Open")
        case .changes: String(localized: "Open Its Changes")
        case .copyPath: String(localized: "Copy Path")
        case .copyLink: String(localized: "Copy Link")
        case .share: String(localized: "Share…")
        }
    }

    /// What a mail address is copied as: itself.
    var copied: String {
        url.scheme?.lowercased() == "mailto" ? String(url.absoluteString.dropFirst("mailto:".count)) : url.absoluteString
    }
}

/// A link that was chosen to be opened elsewhere than by a press on it.
struct ChatLinkChosen: Equatable {
    let url: URL
    let own = UUID()
}

extension ChatFeed {
    /// The last step of the conversation that changed this file.
    func change(of file: ChatLink, folder: String) -> ChatItem? {
        let whole = FolderPath.short(file.whole(from: folder))
        return items.last { item in
            item.kind == "step" && item["verb"]?.string == "edit" && item.state == "done"
                && item.names.contains { FolderPath.short(ChatLink(path: $0).whole(from: folder)) == whole }
        }
    }
}

extension ChatMarkView {
    /// The link under a finger: only where it is on its letters.
    func link(at point: CGPoint) -> (url: URL, row: String, place: CGRect)? {
        for view in marks.views.values where !view.links.isEmpty {
            let here = convert(point, to: view)
            guard view.inSight.contains(here) else { continue }
            let words = view.words as NSString
            var from = 0
            for link in view.links {
                let range = words.range(of: link.words, range: NSRange(location: from, length: words.length - from))
                guard range.location != NSNotFound else { continue }
                from = NSMaxRange(range)
                let lines = view.rects(range.location..<from, on: false)
                if let line = lines.first(where: { $0.insetBy(dx: -4, dy: -3).contains(here) }) {
                    return (link.url, view.key.row, view.convert(line, to: self))
                }
            }
        }
        return nil
    }

    func show(_ menu: ChatLinkMenu, at place: CGRect, act: @escaping (ChatLinkMenu.Act) -> Void) {
        guard var page = window?.rootViewController else { return }
        while let over = page.presentedViewController { page = over }
        let sheet = UIAlertController(title: menu.title, message: nil, preferredStyle: .actionSheet)
        for one in menu.acts {
            sheet.addAction(
                UIAlertAction(title: ChatLinkMenu.name(one), style: .default) { [weak self] _ in
                    if one == .share, ChatLink(url: menu.url) == nil { self?.share([menu.url], at: place) } else { act(one) }
                })
        }
        sheet.addAction(UIAlertAction(title: String(localized: "Cancel"), style: .cancel))
        sheet.popoverPresentationController?.sourceView = self
        sheet.popoverPresentationController?.sourceRect = place
        page.present(sheet, animated: true)
    }

    func share(_ things: [Any], at place: CGRect) {
        guard var page = window?.rootViewController else { return }
        while let over = page.presentedViewController { page = over }
        let sheet = UIActivityViewController(activityItems: things, applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = self
        sheet.popoverPresentationController?.sourceRect = place
        page.present(sheet, animated: true)
    }
}
