import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// Where a picked file goes, with words to an agent. Reading one may take a
/// while, a photo from iCloud most of all: its words wait for it, and it
/// finds them wherever they are by then.
struct FileTarget {
    /// So many more are being read, or fewer.
    let reading: (Int) -> Void
    let add: (Attachment) -> Void
    /// Why one could not be taken, in the system's words.
    let failed: (String) -> Void

    /// Reads one after the other, each as an agent can be shown it. Why one
    /// failed is said last: what is added after it would take the words away.
    @discardableResult @MainActor func take(_ files: [() async throws -> Attachment]) -> Task<Void, Never> {
        reading(files.count)
        return Task {
            var why: String?
            for file in files {
                do {
                    let read = try await file().forAgent()
                    add(read.file)
                    why = read.why ?? why
                } catch {
                    why = error.localizedDescription
                }
                reading(-1)
            }
            if let why { failed(why) }
        }
    }
}

/// What the "+" of a field opened to pick from. It stands over the window,
/// not over the field: a Duo that folds makes the field's page anew, and
/// what is picked after that goes with the words all the same.
@MainActor @Observable
final class FilePicker {
    enum Source { case files, photos, camera }
    /// nil: none stands over the window.
    var source: Source?
    /// One of the pictures that go with a field's words is looked at large.
    var looked: AttachedLooked?
    /// The words it was opened for: by the time something is picked others
    /// may stand in the field.
    @ObservationIgnored fileprivate var words: FileTarget?

    func open(_ source: Source, for words: FileTarget) {
        self.words = words
        self.source = source
    }
}

/// The picker itself. It stands beside the pages of the window and not
/// around them: some have an importer of their own, and one around them all
/// would take its place.
struct FilePickers: View {
    let picker: FilePicker
    @State private var photos = [PhotosPickerItem]()

    private func shows(_ source: FilePicker.Source) -> Binding<Bool> {
        Binding(get: { picker.source == source }, set: { if !$0, picker.source == source { picker.source = nil } })
    }

    var body: some View {
        Color.clear.frame(width: 0, height: 0)
            .photosPicker(isPresented: shows(.photos), selection: $photos, maxSelectionCount: 4, matching: .any(of: [.images, .videos]))
            .onChange(of: photos) { _, items in
                guard !items.isEmpty else { return }
                photos = []
                picker.words?.take(items.map { item in { try await Attachment.picked(item) } })
            }
            .fileImporter(
                isPresented: shows(.files), allowedContentTypes: [.item], allowsMultipleSelection: true
            ) { result in
                guard case .success(let urls) = result else { return }
                picker.words?.take(urls.map { url in { try await Attachment.read(url) } })
            }
            .fullScreenCover(isPresented: shows(.camera)) {
                ChatCamera { photo in picker.words?.take([{ try await Attachment.taken(photo) }]) }.ignoresSafeArea()
            }
            .background {
                Color.clear.fullScreenCover(item: Bindable(picker).looked) { AttachedLook($0) }
            }
    }
}

/// "+" before the words of a field: a file, photos, the camera or a copied
/// picture, to go with the words; under them what else the field offers.
struct AddFiles<More: View>: View {
    /// The words in the field.
    let target: () -> FileTarget
    @ViewBuilder let more: More
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Menu {
            Section {
                Button("File…", systemImage: "doc") { fleet.picker.open(.files, for: target()) }
                Button("Photo or Video…", systemImage: "photo") { fleet.picker.open(.photos, for: target()) }
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button("Camera", systemImage: "camera") { fleet.picker.open(.camera, for: target()) }
                }
                Button("Paste from Clipboard", systemImage: "doc.on.clipboard") {
                    if let picture = Attachment.pasted() { target().take([{ picture }]) }
                }
                .disabled(!UIPasteboard.general.hasImages)
            }
            more
        } label: {
            Image(systemName: "plus").font(.body.weight(.medium))
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: 40, height: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Add"))
    }
}

/// One thing that goes with a field's words, over its row, to be taken off
/// again.
struct AttachedChip: View {
    let symbol: String
    let name: String
    /// What `open` does.
    var hint: LocalizedStringKey = "Opens it to be read"
    /// Shows what it is, where that can be read here.
    var open: (() -> Void)?
    /// What a press on it has, where that is several things.
    var menu: AnyView?
    /// Where its name is cut, if that is longer than the field is wide.
    var cut = Text.TruncationMode.middle
    let remove: () -> Void
    @Environment(\.chipRoom) private var room

    var body: some View {
        ChipAtMost(width: room) { chip }
    }

    private var chip: some View {
        HStack(spacing: 6) {
            if let menu {
                Menu { menu } label: { what.contentShape(.rect.inset(by: -8)) }.buttonStyle(.plain).accessibilityIdentifier("attached-menu")
            } else if let open {
                Button(action: open) { what.contentShape(.rect.inset(by: -8)) }
                    .buttonStyle(.plain).accessibilityHint(hint)
                    .accessibilityIdentifier("attached-open")
            } else {
                what
            }
            Button("Remove", systemImage: "xmark", action: remove)
                .labelStyle(.iconOnly).font(.caption2.weight(.semibold))
                .accessibilityLabel(Text("Remove \(name)"))
        }
        .padding(.horizontal, 10).frame(minHeight: 30)
        .background(Plane.field, in: .capsule)
    }

    private var what: some View {
        HStack(spacing: 6) {
            Image(systemName: symbol).font(.caption)
            Text(verbatim: name).font(.footnote).lineLimit(1).truncationMode(cut)
        }
    }
}

extension EnvironmentValues {
    /// How wide one of the things over a field's words can be, to be seen whole.
    @Entry var chipRoom: CGFloat = .infinity
}

/// On the line that scrolls: none of what stands in it is wider than the line, so that each can be taken off.
struct ChipRoom: ViewModifier {
    @State private var room = CGFloat.infinity

    func body(content: Content) -> some View {
        content.environment(\.chipRoom, room)
            .onGeometryChange(for: CGFloat.self, of: \.size.width) { room = max(80, $0 - 16) }
    }
}

/// As wide as it is by itself, and no wider than this: a line that scrolls would let it be as wide as it likes.
private struct ChipAtMost: Layout {
    let width: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let one = subviews.first else { return .zero }
        let own = one.sizeThatFits(.unspecified)
        return own.width <= width ? own : one.sizeThatFits(.init(width: width, height: nil))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: .init(bounds.size))
    }
}

/// The pictures and files that go with a field's words, in one line over
/// its row, each to be taken off again: a picture as it is, a file by its
/// name; last, while more are read, a sign that says so, to go on without
/// them.
struct FieldFiles: View {
    @Binding var files: [Attachment]
    /// Reads no more; nil where nothing is being read.
    let stop: (() -> Void)?
    /// Shows a long paste, which is a file of its own.
    var read: ((Attachment) -> Void)?
    @Environment(Fleet.self) private var fleet
    @Environment(\.verticalSizeClass) private var height

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(alignment: .bottom, spacing: 8) {
                ForEach(files) { file in
                    let remove = { files.removeAll { $0.id == file.id } }
                    // A phone that lies keeps its height for the words.
                    if let size = file.size, height != .compact {
                        AttachedPicture(file: file, size: size, open: { look(at: file) }, remove: remove)
                    } else {
                        AttachedChip(
                            symbol: file.lines == nil ? Self.symbol(file.name) : "text.alignleft",
                            name: file.lines.map(ChatPasted.title) ?? file.name,
                            hint: file.lines == nil ? "Shows it large" : "Opens it to be read",
                            open: opens(file), remove: remove)
                    }
                }
                if let stop {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.mini)
                        Text("Reading").font(.footnote).foregroundStyle(Ink.secondary)
                        Button("Remove", systemImage: "xmark", action: stop)
                            .labelStyle(.iconOnly).font(.caption2.weight(.semibold))
                    }
                    .padding(.horizontal, 10).frame(minHeight: 30)
                    .background(Plane.field, in: .capsule)
                }
            }
            .padding(.horizontal, 8)
        }
        .modifier(ChipRoom())
        .padding(.top, 8)
    }

    private func look(at file: Attachment) { fleet.picker.looked = AttachedLooked(files, first: file.id) }

    private func opens(_ file: Attachment) -> (() -> Void)? {
        if file.size != nil { return { look(at: file) } }
        return file.lines == nil ? nil : read.map { read in { read(file) } }
    }

    static func symbol(_ name: String) -> String {
        let type = UTType(filenameExtension: (name as NSString).pathExtension)
        return type?.conforms(to: .image) == true ? "photo" : Attachment.isFilm(name) ? "film" : "doc"
    }
}
