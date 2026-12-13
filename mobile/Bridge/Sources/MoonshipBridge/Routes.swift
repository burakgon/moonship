import Foundation
import NIOCore
import NIOSSH
import Network

/// Unlike a pairing card, a proxy can contain secrets. Store it only in
/// the same device-local Keychain as the other connection settings.
public struct NetworkProxy: Sendable, Equatable, Codable {
    public enum Kind: String, Sendable, CaseIterable, Codable {
        case socks5 = "SOCKS5"
        case http = "HTTP CONNECT"
        case https = "HTTPS CONNECT"
    }
    public var kind: Kind
    public var host: String
    public var port: Int
    public var username: String
    public var password: String

    public init(kind: Kind = .socks5, host: String = "", port: Int = 1080, username: String = "", password: String = "")
    {
        self.kind = kind
        self.host = host
        self.port = port
        self.username = username
        self.password = password
    }

    public var valid: Bool {
        Endpoint(host: host, port: port, user: "proxy").valid && username.utf8.count <= 255
            && password.utf8.count <= 255 && (password.isEmpty || !username.isEmpty)
            && !(username + password).unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }

}

/// The system proxy API may implicitly bypass certain destinations, such
/// as loopback. Connect only to the configured proxy, then begin SSH on
/// the accepted stream. Do not resolve destination names on the client.
struct ProxyHandshake {
    private enum State { case greeting, authentication, connect, http, ready }
    private var state: State
    private let proxy: NetworkProxy
    private let destination: Endpoint
    private var input = Data()
    var ready: Bool { state == .ready }

    init(_ proxy: NetworkProxy, to destination: Endpoint) throws {
        guard proxy.valid, destination.valid else {
            throw BridgeFailure.remote(String(localized: "Invalid proxy settings."))
        }
        self.proxy = proxy
        self.destination = destination
        state = proxy.kind == .socks5 ? .greeting : .http
    }

    var preface: Data {
        if proxy.kind == .socks5 { return Data([5, 1, proxy.username.isEmpty ? 0 : 2]) }
        let address = destination.networkHost
        let host = address.contains(":") ? "[\(address)]" : address
        let authority = host + ":" + String(destination.port)
        var text = "CONNECT \(authority) HTTP/1.1\r\nHost: \(authority)\r\n"
        if !proxy.username.isEmpty {
            let token = Data((proxy.username + ":" + proxy.password).utf8).base64EncodedString()
            text += "Proxy-Authorization: Basic \(token)\r\n"
        }
        return Data((text + "\r\n").utf8)
    }

    private var request: Data {
        var data = Data([5, 1, 0])
        let address = destination.networkHost
        if let ip = IPv4Address(address) {
            data.append(1)
            data.append(ip.rawValue)
        } else if let ip = IPv6Address(address) {
            data.append(4)
            data.append(ip.rawValue)
        } else {
            data.append(3)
            data.append(UInt8(address.utf8.count))
            data.append(contentsOf: address.utf8)
        }
        data.append(UInt8(destination.port >> 8))
        data.append(UInt8(destination.port & 255))
        return data
    }

    /// Consume exactly the proxy response. A coalesced SSH banner must
    /// reach NIOSSH intact, even if the proxy header was split over reads.
    mutating func receive(_ bytes: Data) throws -> (reply: Data?, remainder: Data) {
        if ready { return (nil, bytes) }
        input.append(bytes)
        var reply: Data?
        let denied = BridgeFailure.remote(
            String(localized: "The proxy refused the connection. Check the proxy and login."))
        while !ready {
            let start = input.startIndex
            switch state {
            case .greeting:
                guard input.count >= 2 else { return (reply, Data()) }
                guard input[start] == 5, input[start + 1] == (proxy.username.isEmpty ? 0 : 2) else { throw denied }
                input.removeFirst(2)
                if proxy.username.isEmpty {
                    reply = request
                    state = .connect
                } else {
                    var message = Data([1, UInt8(proxy.username.utf8.count)])
                    message.append(contentsOf: proxy.username.utf8)
                    message.append(UInt8(proxy.password.utf8.count))
                    message.append(contentsOf: proxy.password.utf8)
                    reply = message
                    state = .authentication
                }
            case .authentication:
                guard input.count >= 2 else { return (reply, Data()) }
                guard input[start] == 1, input[start + 1] == 0 else { throw denied }
                input.removeFirst(2)
                reply = request
                state = .connect
            case .connect:
                guard input.count >= 5 else { return (reply, Data()) }
                guard input[start] == 5, input[start + 1] == 0, input[start + 2] == 0 else { throw denied }
                let size: Int
                switch input[start + 3] {
                case 1: size = 10
                case 3: size = 7 + Int(input[start + 4])
                case 4: size = 22
                default: throw BridgeFailure.malformed
                }
                guard input.count >= size else { return (reply, Data()) }
                input.removeFirst(size)
                state = .ready
            case .http:
                guard let range = input.range(of: Data("\r\n\r\n".utf8)) else {
                    if input.count > 16384 { throw BridgeFailure.overflow }
                    return (nil, Data())
                }
                guard range.lowerBound - start <= 16384 else { throw BridgeFailure.overflow }
                let line = String(decoding: input[..<range.lowerBound].prefix(while: { $0 != 13 }), as: UTF8.self)
                let status = line.split(separator: " ", maxSplits: 2)
                guard status.count >= 2, status[0] == "HTTP/1.1" || status[0] == "HTTP/1.0",
                    status[1].count == 3, let code = Int(status[1]), (200...299).contains(code)
                else { throw denied }
                input.removeSubrange(..<range.upperBound)
                state = .ready
            case .ready: break
            }
            if reply != nil {
                guard input.isEmpty else { throw BridgeFailure.malformed }
                return (reply, Data())
            }
        }
        let rest = input
        input = Data()
        return (reply, rest)
    }
}

final class ProxyTunnel: ChannelDuplexHandler {
    typealias InboundIn = ByteBuffer
    typealias InboundOut = ByteBuffer
    typealias OutboundIn = ByteBuffer
    typealias OutboundOut = ByteBuffer
    private var handshake: ProxyHandshake?

    init(proxy: NetworkProxy, destination: Endpoint) throws {
        handshake = try ProxyHandshake(proxy, to: destination)
    }

    func channelActive(context: ChannelHandlerContext) {
        guard let handshake else { return }
        context.writeAndFlush(wrapOutboundOut(ByteBuffer(bytes: handshake.preface)), promise: nil)
    }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        guard var handshake else {
            context.fireChannelRead(data)
            return
        }
        do {
            let (reply, rest) = try handshake.receive(Data(unwrapInboundIn(data).readableBytesView))
            if let reply { context.writeAndFlush(wrapOutboundOut(ByteBuffer(bytes: reply)), promise: nil) }
            self.handshake = handshake.ready ? nil : handshake
            if handshake.ready {
                context.fireChannelActive()
                if !rest.isEmpty { context.fireChannelRead(wrapInboundOut(ByteBuffer(bytes: rest))) }
            }
        } catch {
            context.fireErrorCaught(error)
            context.close(promise: nil)
        }
    }

    func channelReadComplete(context: ChannelHandlerContext) {
        if handshake == nil { context.fireChannelReadComplete() }
    }
}

public enum SSHRoute: Sendable {
    case direct
    case proxy(NetworkProxy)
    case jump(SSHSession)
}

/// Carry the inner SSH handshake over an authenticated direct-tcpip
/// channel. This does not create a listener, use agent forwarding, or
/// give the intermediate server access to the final SSH credential.
final class JumpStream: ChannelDuplexHandler {
    typealias InboundIn = SSHChannelData
    typealias InboundOut = ByteBuffer
    typealias OutboundIn = ByteBuffer
    typealias OutboundOut = SSHChannelData

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let frame = unwrapInboundIn(data)
        guard frame.type == .channel, case .byteBuffer(let buffer) = frame.data else {
            context.fireErrorCaught(BridgeFailure.malformed)
            return
        }
        context.fireChannelRead(wrapInboundOut(buffer))
    }

    func write(context: ChannelHandlerContext, data: NIOAny, promise: EventLoopPromise<Void>?) {
        let frame = SSHChannelData(type: .channel, data: .byteBuffer(unwrapOutboundIn(data)))
        context.write(wrapOutboundOut(frame), promise: promise)
    }
}
