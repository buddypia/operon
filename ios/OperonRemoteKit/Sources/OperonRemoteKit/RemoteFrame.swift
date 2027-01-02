import Foundation

/// One frame from the relay, read as far as it can be without the main thread:
/// decrypted, decoded, and for a terminal already turned into rows.
public enum RemoteFrame: Sendable {
    /// Nothing for this client, or nothing it can read yet.
    case ignored
    case relayError(RelayErrorFrame)
    case serverHello(ServerHelloMsg)
    case event(RemoteEvent)
    /// `screen` is nil for a pane nobody follows any more.
    case terminal(digest: AgentDigest?, screen: TerminalScreenUpdate?)
    case terminalHistory(requestId: String, screen: TerminalScreenUpdate?)

    private struct Kind: Decodable {
        let type: String
    }

    /// Throws for a frame that has to end the connection: a replayed one, one
    /// that fails its check, or an event this version does not know.
    public static func read(
        _ text: String,
        session: E2eeSession?,
        screen: TerminalScreenReader
    ) throws -> RemoteFrame {
        var text = text
        if let session, let plaintext = try text.withUTF8({ try decrypt($0, session) }) {
            return try event(plaintext, screen)
        }
        let data = Data(text.utf8)
        guard let kind = try? JSONDecoder().decode(Kind.self, from: data) else { return .ignored }
        switch kind.type {
        case "relay_error":
            return .relayError(try JSONDecoder().decode(RelayErrorFrame.self, from: data))
        case "server_hello" where session == nil:
            return .serverHello(try JSONDecoder().decode(ServerHelloMsg.self, from: data))
        case "enc":
            guard let session else { return .ignored }
            let envelope = try JSONDecoder().decode(EncryptedEnvelope.self, from: data)
            return try event(session.decryptData(envelope), screen)
        default:
            return .ignored
        }
    }

    private static func event(_ plaintext: Data, _ reader: TerminalScreenReader) throws -> RemoteFrame {
        switch try JSONDecoder().decode(RemoteEvent.self, from: plaintext) {
        case .terminalFrame(let sessionId, _, let output, _, let digest, let alternate, let hasMore, let omitted, _):
            let screen = reader.read(
                sessionId: sessionId,
                output: output,
                alternateScreen: alternate,
                hasMoreHistory: hasMore,
                omittedLines: omitted
            )
            return .terminal(digest: digest, screen: screen)
        case .terminalHistory(let requestId, let sessionId, let output, let hasMore, let omitted, _):
            let screen = reader.readHistory(
                sessionId: sessionId,
                output: output,
                hasMore: hasMore,
                omittedLines: omitted
            )
            return .terminalHistory(requestId: requestId, screen: screen)
        case let event:
            return .event(event)
        }
    }

    /// Reads `{"type":"enc","seq":1,"ct":"…"}` in place. The text is almost all
    /// ciphertext, which needs no JSON parser. Returns nil for anything written
    /// in another way, which the JSON decoder then reads.
    private static func decrypt(_ text: UnsafeBufferPointer<UInt8>, _ session: E2eeSession) throws -> Data? {
        var scanner = FlatObjectScanner(text: text)
        guard let fields = scanner.fields(named: ["type", "seq", "ct"]),
              case .string(let type)? = fields[0], text[type].elementsEqual("enc".utf8),
              case .number(let seq)? = fields[1],
              case .string(let sealed)? = fields[2]
        else { return nil }
        return try session.decryptData(seq: seq) {
            try Data(base64UrlEncoded: UnsafeBufferPointer(rebasing: text[sealed]))
        }
    }
}

/// Reads a JSON object of plain strings and whole numbers, and gives up on
/// anything else.
private struct FlatObjectScanner {
    enum Value {
        case string(Range<Int>)
        case number(UInt64)
    }

    let text: UnsafeBufferPointer<UInt8>
    private var at = 0

    init(text: UnsafeBufferPointer<UInt8>) {
        self.text = text
    }

    mutating func fields(named names: [String]) -> [Value?]? {
        var values = [Value?](repeating: nil, count: names.count)
        guard take("{") else { return nil }
        repeat {
            guard let key = string(), take(":"), let value = value() else { return nil }
            if let index = names.firstIndex(where: { text[key].elementsEqual($0.utf8) }) {
                guard values[index] == nil else { return nil }
                values[index] = value
            }
        } while take(",")
        guard take("}") else { return nil }
        skipSpace()
        return at == text.count ? values : nil
    }

    private mutating func value() -> Value? {
        if let range = string() { return .string(range) }
        var number: UInt64 = 0
        let start = at
        while at < text.count, (0x30...0x39).contains(text[at]) {
            let (tens, over) = number.multipliedReportingOverflow(by: 10)
            let (sum, carry) = tens.addingReportingOverflow(UInt64(text[at] - 0x30))
            guard !over, !carry else { return nil }
            number = sum
            at += 1
        }
        return at > start ? .number(number) : nil
    }

    /// The bytes between two quotes, if none of them is escaped.
    private mutating func string() -> Range<Int>? {
        guard take("\""), let base = text.baseAddress else { return nil }
        guard let close = memchr(base + at, 0x22, text.count - at) else { return nil }
        let end = UnsafeRawPointer(close) - UnsafeRawPointer(base)
        guard memchr(base + at, 0x5C, end - at) == nil else { return nil }
        defer { at = end + 1 }
        return at..<end
    }

    private mutating func take(_ character: Unicode.Scalar) -> Bool {
        skipSpace()
        guard at < text.count, text[at] == UInt8(ascii: character) else { return false }
        at += 1
        return true
    }

    private mutating func skipSpace() {
        while at < text.count, [0x20, 0x09, 0x0A, 0x0D].contains(text[at]) { at += 1 }
    }
}
