import Foundation

/// Reads a whole file that the host hands out a chunk at a time.
public enum RemoteFileDownload {
    public enum Content: Equatable, Sendable {
        case text(String)
        case binary(Data)
    }

    public struct InvalidChunk: Error {}

    /// Chunks of a binary file asked for at once: the way to the Mac and back
    /// takes far longer than reading one.
    static let requestsAtOnce = 4
    /// The host takes 30 messages a second from a phone and leaves the rest
    /// unanswered, so some are left for what is typed meanwhile.
    static let requestInterval: Duration = .milliseconds(50)

    /// `received` gets the first chunk as soon as it is there, and then each
    /// one with how many bytes have come by then.
    public static func run(
        read: @escaping @Sendable (_ offset: UInt64) async throws -> RemoteFileChunkPayload,
        received: @escaping @Sendable (_ chunk: RemoteFileChunkPayload, _ bytes: UInt64) async -> Void
    ) async throws -> Content {
        let first = try await read(0)
        guard !first.isText else {
            return .text(try await text(from: first, read: read, received: received))
        }
        var data = try bytes(of: first)
        await received(first, UInt64(data.count))
        guard let size = first.nextOffset, size > 0, size < first.totalBytes else { return .binary(data) }

        let total = first.totalBytes
        var parts: [UInt64: Data] = [:]
        try await withThrowingTaskGroup(of: (UInt64, Data, RemoteFileChunkPayload).self) { group in
            var next = size
            var loaded = size
            func ask() {
                let range = next..<min(next + size, total)
                next = range.upperBound
                group.addTask {
                    let (data, last) = try await part(range, read: read)
                    return (range.lowerBound, data, last)
                }
            }
            for _ in 0..<requestsAtOnce where next < total { ask() }
            var earliest = ContinuousClock.now + requestInterval * requestsAtOnce
            while let (offset, data, last) = try await group.next() {
                parts[offset] = data
                loaded += UInt64(data.count)
                await received(last, loaded)
                if next < total {
                    try await Task.sleep(until: earliest, clock: .continuous)
                    earliest = max(earliest, .now) + requestInterval
                    ask()
                }
            }
        }
        data.reserveCapacity(Int(total))
        for offset in parts.keys.sorted() { data.append(parts[offset]!) }
        return .binary(data)
    }

    /// A chunk of text ends where a character does, so the next one is known
    /// only once it is there.
    private static func text(
        from first: RemoteFileChunkPayload,
        read: @Sendable (UInt64) async throws -> RemoteFileChunkPayload,
        received: @Sendable (RemoteFileChunkPayload, UInt64) async -> Void
    ) async throws -> String {
        var chunk = first
        var text = ""
        while true {
            text += chunk.text ?? ""
            await received(chunk, chunk.nextOffset ?? UInt64(text.utf8.count))
            guard let next = chunk.nextOffset, next > chunk.offset else { return text }
            chunk = try await read(next)
        }
    }

    /// The host may send less than it was asked for, to fit its frame.
    private static func part(
        _ range: Range<UInt64>,
        read: @Sendable (UInt64) async throws -> RemoteFileChunkPayload
    ) async throws -> (Data, RemoteFileChunkPayload) {
        var data = Data()
        while true {
            let chunk = try await read(range.lowerBound + UInt64(data.count))
            let piece = try bytes(of: chunk)
            data.append(piece.prefix(range.count - data.count))
            if data.count == range.count || piece.isEmpty || chunk.nextOffset == nil { return (data, chunk) }
        }
    }

    private static func bytes(of chunk: RemoteFileChunkPayload) throws -> Data {
        guard let encoded = chunk.dataB64, !encoded.isEmpty else { return Data() }
        guard let data = Data(base64Encoded: encoded) else { throw InvalidChunk() }
        return data
    }
}
