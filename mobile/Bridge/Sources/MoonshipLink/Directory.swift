import Foundation
import Network

/// A directory row is a hint for the address field. It never supplies a
/// login, changes the host key or authorizes a new machine.
public struct TailComputer: Codable, Sendable, Identifiable, Equatable {
    public let name: String
    public let address: String
    public let dns: String?
    public let system: String
    public let publishedSSH: Bool
    public let source: Bool
    public var id: String { address }

    public func matches(_ value: String) -> Bool {
        let normalized = value.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]."))
        return normalized == address || normalized == dns?.lowercased()
    }

    public static func isTailAddress(_ address: String) -> Bool {
        if let bytes = IPv4Address(address)?.rawValue {
            return bytes[0] == 100 && (64...127).contains(bytes[1]) && !address.contains("%")
        }
        if let bytes = IPv6Address(address)?.rawValue {
            return bytes.starts(with: [0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0]) && !address.contains("%")
        }
        return false
    }

    private static func clean(_ value: String?, maximum: Int) -> String? {
        guard let value, !value.isEmpty, value.utf8.count <= maximum,
            !value.unicodeScalars.contains(where: {
                CharacterSet.controlCharacters.contains($0)
                    || CharacterSet.illegalCharacters.contains($0) || $0.properties.isBidiControl
            })
        else { return nil }
        let s = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return s.isEmpty ? nil : s
    }

    public var valid: Bool {
        Self.isTailAddress(address) && Self.clean(name, maximum: 255) == name
            && (system.isEmpty || Self.clean(system, maximum: 64) == system) && (dns == nil || Self.domain(dns) == dns)
    }

    private static func domain(_ value: String?) -> String? {
        guard var dns = clean(value, maximum: 254) else { return nil }
        if dns.hasSuffix(".") { dns.removeLast() }
        let labels = dns.split(separator: ".", omittingEmptySubsequences: false)
        guard dns.utf8.count <= 253, labels.count >= 2,
            labels.allSatisfy({ label in
                (1...63).contains(label.utf8.count) && label.first != "-" && label.last != "-"
                    && label.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
            })
        else { return nil }
        return dns
    }

    /// Parse the account owner's Tailscale status export. Do not keep
    /// account details, paths, node keys or peer API URLs.
    public static func online(in data: Data) throws -> [Self] {
        guard data.count <= 4 << 20 else { throw LinkFailure.overflow }
        struct PeerRecord: Decodable {
            let hostName: String?
            let dnsName: String?
            let tailscaleIPs: [String]?
            let os: String?
            let online: Bool?
            let expired: Bool?
            let shareeNode, exitNodeOption: Bool?
            struct Location: Decodable {}
            let location: Location?
            let sshHostKeys: [String]?
            enum CodingKeys: String, CodingKey {
                case hostName = "HostName"
                case dnsName = "DNSName"
                case tailscaleIPs = "TailscaleIPs"
                case os = "OS"
                case online = "Online"
                case expired = "Expired"
                case shareeNode = "ShareeNode"
                case exitNodeOption = "ExitNodeOption"
                case location = "Location"
                case sshHostKeys
            }
        }
        struct Entry: Decodable {
            let peer: PeerRecord?
            init(from decoder: any Decoder) throws { peer = try? PeerRecord(from: decoder) }
        }
        struct Report: Decodable {
            let backendState: String?
            let peers: [String: Entry]?
            let own: PeerRecord?
            enum CodingKeys: String, CodingKey {
                case backendState = "BackendState"
                case peers = "Peer"
                case own = "Self"
            }
        }
        let report = try JSONDecoder().decode(Report.self, from: data)
        guard report.peers != nil || report.own != nil else { throw LinkFailure.invalid }
        guard report.backendState == nil || report.backendState == "Running" else { throw LinkFailure.unavailable }
        var seen = Set<String>()
        var list = [Self]()
        func append(_ node: PeerRecord, source: Bool) {
            guard node.online == true, node.expired != true, node.shareeNode != true,
                !(node.exitNodeOption == true && node.location != nil),
                domain(node.dnsName)?.lowercased().hasSuffix(".mullvad.ts.net") != true
            else { return }
            let system = clean(node.os, maximum: 64) ?? ""
            guard !["ios", "tvos", "ipados", "watchos", "android"].contains(system.lowercased()),
                let ips = node.tailscaleIPs, ips.count <= 32,
                let address = ips.first(where: { isTailAddress($0) && IPv4Address($0) != nil })
                    ?? ips.first(where: isTailAddress), seen.insert(address).inserted
            else { return }
            let dns = domain(node.dnsName)
            let name = clean(node.hostName, maximum: 255) ?? dns ?? address
            list.append(
                Self(
                    name: name, address: address, dns: dns, system: system,
                    publishedSSH: node.sshHostKeys?.isEmpty == false, source: source))
        }
        if let own = report.own { append(own, source: true) }
        for record in (report.peers ?? [:]).values { if let peer = record.peer { append(peer, source: false) } }
        guard list.count <= 2048 else { throw LinkFailure.overflow }
        return list.sorted {
            if $0.source != $1.source { return $0.source }
            if $0.name == $1.name { return $0.address < $1.address }
            return $0.name.localizedStandardCompare($1.name) == .orderedAscending
        }
    }
}
