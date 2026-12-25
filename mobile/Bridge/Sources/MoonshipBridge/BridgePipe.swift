import Foundation
import MoonshipLink

/// The transport owns ordering and confidentiality. Both paths validate
/// the Moonship installation and Keeper before subscribing or writing.
public protocol BridgePipe: Sendable {
    var output: AsyncThrowingStream<SSHOutput, Error> { get }
    /// What was read of it before anyone ran it, to know that it answers.
    var begun: Data { get }
    /// What it means that its program ended before it greeted, with what it
    /// said instead.
    func refusal(_ words: String, status: Int) -> any Error
    func write(_ data: Data)
    func close()
}
extension BridgePipe {
    public var begun: Data { Data() }
    public func refusal(_ words: String, status: Int) -> any Error {
        BridgeFailure.remote(
            words.isEmpty ? String(localized: "Moonship ended there with code \(status).") : words)
    }
}
extension SSHPipe: BridgePipe {}

public final class DirectPipe: BridgePipe {
    public let output: AsyncThrowingStream<SSHOutput, Error>
    private let stream: DirectStream
    let preview: TerminalID?
    public var offersFileAccess: Bool { stream.offersFileAccess }
    init(_ stream: DirectStream, preview: TerminalID?) {
        self.stream = stream
        self.preview = preview
        output = AsyncThrowingStream(unfolding: {
            let bytes = try await stream.receiveTerminalOutput()
            return SSHOutput.bytes(bytes)
        })
    }

    public static func connect(
        to host: String, ticket: LinkTicket, port: UInt16? = nil,
        device: Data? = nil, keeper: Data? = nil, selected: TerminalID? = nil,
        timeout: Duration = .seconds(2), minimumReplyTime: Duration = .zero
    ) async throws -> DirectPipe {
        if let device, device.count == 16, let keeper, keeper.count == 12, let selected {
            var proof = Data("MOONBR01".utf8)
            proof.append(device)
            proof.append(keeper)
            proof.append(try Bridge.initialPackets(selected))
            do {
                let stream = try await DirectStream.dial(
                    host, ticket: ticket, channel: .resume,
                    port: port, opening: proof, timeout: timeout, minimumReplyTime: minimumReplyTime)
                return DirectPipe(stream, preview: selected)
            } catch LinkFailure.changedHost { throw BridgeFailure.changedDevice } catch LinkFailure.changedKeeper {
                throw BridgeFailure.changedKeeper
            }
        }
        let stream = try await DirectStream.dial(
            host, ticket: ticket, channel: .terminal, port: port, timeout: timeout, minimumReplyTime: minimumReplyTime)
        return DirectPipe(stream, preview: nil)
    }

    public func write(_ data: Data) { stream.write(data) }
    public func close() { stream.close() }
    deinit { stream.close() }
}
