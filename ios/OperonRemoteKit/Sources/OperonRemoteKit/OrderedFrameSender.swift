import Foundation

/// Sends one connection's frames one at a time, in the order they were queued.
///
/// The host rejects an encrypted frame whose sequence number is lower than one
/// it has already seen and drops the peer (docs/REMOTE_PROTOCOL.md §5), so the
/// order on the wire has to be the order the frames were numbered in. Frames
/// sent from separate `Task`s reach the socket in no particular order.
public final class OrderedFrameSender: Sendable {
    public typealias Transport = @Sendable (String) async throws -> Void

    private let continuation: AsyncStream<String>.Continuation
    private let worker: Task<Void, Never>

    /// `onFailure` is called once, with the error of the first frame the
    /// transport refused. Nothing queued after that frame is sent.
    public init(
        transport: @escaping Transport,
        onFailure: @escaping @Sendable (Error) -> Void = { _ in }
    ) {
        let (stream, continuation) = AsyncStream<String>.makeStream()
        self.continuation = continuation
        self.worker = Task {
            for await frame in stream {
                do {
                    try await transport(frame)
                } catch {
                    if !Task.isCancelled { onFailure(error) }
                    return
                }
            }
        }
    }

    public func enqueue(_ frame: String) {
        continuation.yield(frame)
    }

    /// Takes no more frames and returns once the queued ones are sent.
    public func finish() async {
        continuation.finish()
        await worker.value
    }

    /// Drops what is still queued; for a connection that is going away.
    public func cancel() {
        continuation.finish()
        worker.cancel()
    }
}

/// What the end of a connection says about this device's pairing.
///
/// The host ends a connection for many reasons — it is quitting, remote access
/// was switched off, a frame failed its checks — and only one of them means
/// the pairing is gone: the person revoked this device on the Mac.
public enum RemoteDisconnect {
    /// The reason the host gives in its `revoked` event when it revokes a device.
    public static let deviceRevokedReason = "revoked"
    /// The relay's close code for a client it or the host disconnects.
    public static let relayDisconnectCloseCode = 4001
    /// The relay's close reason for a client the host's allowlist no longer names.
    public static let relayRevokedCloseReason = "Client access revoked"

    /// Whether the host's `revoked` event ends the pairing.
    public static func eventEndsPairing(reason: String) -> Bool {
        reason == deviceRevokedReason
    }

    /// Whether the relay's close frame ends the pairing.
    public static func closeEndsPairing(code: Int, reason: Data?) -> Bool {
        guard code == relayDisconnectCloseCode, let reason else { return false }
        return String(data: reason, encoding: .utf8) == relayRevokedCloseReason
    }
}
