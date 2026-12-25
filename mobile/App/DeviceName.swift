import SwiftUI

/// A device that a page asks a name for.
enum NamedDevice: Hashable {
    case phone
    /// A computer without an address of its own here. That of another stands
    /// with its address.
    case computer(UUID)
}

extension Fleet {
    /// Asks what a device is to be called, over the page that shows it.
    func askName(of device: NamedDevice) {
        forms.deviceName = name(of: device)
        forms.naming = device
    }

    fileprivate func name(of device: NamedDevice) -> String {
        switch device {
        case .phone: ThisPhone.shared.name
        case .computer(let id): computers.first { $0.id == id }?.profile.name ?? ""
        }
    }

    /// What it is called where nothing is written.
    fileprivate func ownName(of device: NamedDevice) -> String {
        switch device {
        case .phone: ThisPhone.shared.model
        case .computer(let id): computers.first { $0.id == id }.map { ownName(of: $0) } ?? ""
        }
    }

    fileprivate func name(_ device: NamedDevice, _ name: String) {
        switch device {
        case .phone: self.name(thisPhone: name)
        case .computer(let id): if let host = computers.first(where: { $0.id == id }) { self.name(host, name) }
        }
    }
}

extension View {
    /// Asks for the name of this device in the system's one-field question. It
    /// is said of the page that shows it, which may stand in a sheet.
    func asksDeviceName(of device: NamedDevice) -> some View { modifier(DeviceNameQuestion(device: device)) }
}

private struct DeviceNameQuestion: ViewModifier {
    let device: NamedDevice
    @Environment(Fleet.self) private var fleet
    @State private var inSight = false

    /// The app lock takes the question away, not what is asked and written.
    private var asked: Binding<NamedDevice?> {
        Binding(
            get: { inSight && !fleet.locked && fleet.forms.naming == device ? device : nil },
            set: { if !fleet.locked { fleet.forms.naming = $0 } })
    }

    private var title: Text {
        switch device {
        case .phone: ThisPhone.shared.kind == .tablet ? Text("Name of This iPad") : Text("Name of This iPhone")
        case .computer: Text("Rename \(fleet.name(of: device))")
        }
    }

    func body(content: Content) -> some View {
        content
            .nameAlert(
                title, item: asked, text: Bindable(fleet.forms).deviceName,
                prompt: Text(verbatim: fleet.ownName(of: device)), confirm: Text("Save"),
                message: device == .phone ? Text("Your computers show this name.") : nil,
                confirmID: "device-name-save"
            ) { fleet.name($0, $1) }
            .onAppear { inSight = true }
            .onDisappear { inSight = false }
    }
}
