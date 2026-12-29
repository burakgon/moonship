import SwiftUI
import UIKit

/// The sheet that the system shows in another app as one shares something with Moonship.
final class ShareController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
        let page = UIHostingController(
            rootView: SharePage(model: ShareModel(items: items) { [weak self] in
                self?.extensionContext?.completeRequest(returningItems: nil)
            }))
        addChild(page)
        page.view.frame = view.bounds
        page.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(page.view)
        page.didMove(toParent: self)
    }
}

@MainActor @Observable
final class ShareModel {
    enum Stand: Equatable {
        case reading, choosing
        case keeping
        case kept(String)
        case failed(String)
    }

    /// Its files lie here while it is asked where they go.
    static var folder: URL? { SystemIntake.folder(in: FileManager.default.temporaryDirectory) }

    private(set) var stand = Stand.reading
    private(set) var intake: SystemIntake?
    let roster: SystemRoster?
    var sought = ""
    @ObservationIgnored let end: () -> Void
    @ObservationIgnored private let folder: URL?
    @ObservationIgnored private let group: SystemGroup
    @ObservationIgnored private let items: [NSExtensionItem]
    @ObservationIgnored private var sends: Task<Bool, Never>?

    init(
        items: [NSExtensionItem], group: SystemGroup = .shared, folder: URL? = ShareModel.folder,
        end: @escaping () -> Void
    ) {
        (self.items, self.group, self.folder, self.end) = (items, group, folder, end)
        roster = .read(from: group)
    }

    /// The conversations that words can be written in.
    var rows: [SystemRoster.Row] { Self.rows(roster, sought) }

    static func rows(_ roster: SystemRoster?, _ sought: String) -> [SystemRoster.Row] {
        guard let roster, !roster.isLocked else { return [] }
        let words = sought.split(whereSeparator: \.isWhitespace)
        return roster.rows.filter { row in
            row.chat != nil && words.allSatisfy { (row.title + " " + row.place).localizedStandardContains($0) }
        }
    }

    func read() async {
        guard stand == .reading else { return }
        guard let folder, group.isOpen else {
            stand = .failed(String(localized: "Moonship cannot take anything from other apps on this device. Copy it and paste it in Moonship.", table: "System"))
            return
        }
        do {
            let taken = try await ShareTaking(folder: folder).take(items)
            guard !taken.isEmpty else {
                taken.remove(from: folder)
                throw ShareTaking.Failure.unreadable
            }
            intake = taken
            stand = .choosing
        } catch ShareTaking.Failure.large(let name) {
            stand = .failed(
                String(localized: "“\(name)” is too large: 32 MB can be shared at once. In Moonship, “+” takes up to 64 MB.", table: "System"))
        } catch {
            stand = .failed(String(localized: "This could not be read. Nothing was taken.", table: "System"))
        }
    }

    func choose(_ target: SystemIntake.Target, called name: String) {
        guard stand == .choosing, var intake, let folder else { return }
        stand = .keeping
        intake.target = target
        // Beside the screen: a film takes a moment.
        let sends = Task.detached { [intake, group] in intake.send(from: folder, by: group) }
        self.sends = sends
        Task {
            let kept = await sends.value
            guard stand == .keeping else { return }
            intake.remove(from: folder)
            self.intake = nil
            if kept { SystemIntake.say() }
            stand =
                kept
                ? .kept(name)
                : .failed(String(localized: "There is no room for it on this device. Nothing was taken.", table: "System"))
        }
    }

    /// Put away: nothing of it stays, also where it was on its way.
    func cancel() {
        sends?.cancel()
        Task { [intake, sends, group] in
            if await sends?.value == true, stand == .keeping { intake?.leave(group) }
            if let folder { intake?.remove(from: folder) }
            end()
        }
    }
}

struct SharePage: View {
    @State var model: ShareModel

    var body: some View {
        @Bindable var model = model
        NavigationStack {
            Group {
                switch model.stand {
                case .reading, .keeping: ProgressView().controlSize(.large)
                case .choosing: choices
                case .kept(let name): kept(name)
                case .failed(let why):
                    ContentUnavailableView {
                        Label {
                            Text("Not Taken", tableName: "System")
                        } icon: {
                            Image(systemName: "exclamationmark.triangle")
                        }
                    } description: {
                        Text(verbatim: why)
                    }
                    .accessibilityIdentifier("share-failed")
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle(Text("Where Does This Go?", tableName: "System")).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    if case .kept = model.stand {
                    } else {
                        Button(role: .cancel, action: model.cancel) { Text("Cancel", tableName: "System") }
                    }
                }
            }
        }
        .task { await model.read() }
    }

    @ViewBuilder private var choices: some View {
        List {
            Section {
                if let intake = model.intake { ShareWhat(intake: intake) }
            } footer: {
                Text("It waits there as a draft. Nothing is sent.", tableName: "System")
            }
            if model.roster?.isLocked == true {
                Section {
                    row(String(localized: "Choose in Moonship", table: "System"), "lock") {
                        model.choose(.asks, called: "Moonship")
                    }
                } footer: {
                    Text("Moonship is locked, so your conversations are not named here.", tableName: "System")
                }
            } else {
                Section {
                    row(String(localized: "New Work", table: "System"), "square.and.pencil") {
                        model.choose(.newWork, called: String(localized: "New Work", table: "System"))
                    }
                    .accessibilityIdentifier("share-new")
                }
                if model.roster?.rows.contains(where: { $0.chat != nil }) == true {
                    Section {
                        ForEach(model.rows) { talk in
                            Button {
                                model.choose(.chat(talk.chat ?? "", token: talk.id), called: talk.title)
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(verbatim: talk.title).foregroundStyle(.primary)
                                    if !talk.place.isEmpty {
                                        Text(verbatim: talk.place).font(.subheadline).foregroundStyle(.secondary)
                                    }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                            }
                            .buttonStyle(.plain).accessibilityIdentifier("share-talk")
                        }
                    } header: {
                        Text("Conversations", tableName: "System")
                    }
                }
            }
        }
        .modifier(Finds(on: model.roster?.isLocked != true, words: $model.sought))
    }

    private struct Finds: ViewModifier {
        let on: Bool
        @Binding var words: String
        func body(content: Content) -> some View {
            if on {
                content.searchable(text: $words, prompt: Text("Find a conversation", tableName: "System"))
            } else {
                content
            }
        }
    }

    private func row(_ name: String, _ symbol: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Label { Text(verbatim: name) } icon: { Image(systemName: symbol) }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private func kept(_ name: String) -> some View {
        ContentUnavailableView {
            Label {
                Text(verbatim: name)
            } icon: {
                Image(systemName: "tray.and.arrow.down")
            }
        } description: {
            Text("It is in the field there as you open Moonship.", tableName: "System")
        } actions: {
            Button(action: model.end) { Text("Done", tableName: "System").frame(minWidth: 120) }
                .buttonStyle(.borderedProminent).accessibilityIdentifier("share-done")
        }
    }
}

/// What is shared, in a few lines.
struct ShareWhat: View {
    let intake: SystemIntake

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !intake.text.isEmpty { Text(verbatim: intake.text).lineLimit(4) }
            ForEach(Array(intake.files.prefix(3).enumerated()), id: \.offset) { _, name in
                Label { Text(verbatim: name).lineLimit(1).truncationMode(.middle) } icon: { Image(systemName: "doc") }
                    .font(.subheadline)
            }
            if intake.files.count > 3 {
                Text(verbatim: SystemWords.more(intake.files.count - 3)).font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
