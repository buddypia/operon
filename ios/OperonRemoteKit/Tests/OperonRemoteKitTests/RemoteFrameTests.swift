import Foundation
import XCTest

@testable import OperonRemoteKit

final class RemoteFrameTests: XCTestCase {
    private let channel = String(repeating: "ab", count: 32)
    private lazy var host = E2eeSession.createHost(channelId: channel, kH2c: key(1), kC2h: key(2))
    private lazy var phone = E2eeSession.createClient(channelId: channel, kH2c: key(1), kC2h: key(2))
    private let screen = TerminalScreenReader()

    private func key(_ byte: UInt8) -> Data { Data(repeating: byte, count: 32) }

    private func frame(_ event: RemoteEvent) throws -> String {
        String(decoding: try JSONEncoder().encode(host.encryptJSON(event)), as: UTF8.self)
    }

    private func output(_ text: String) -> RemoteEvent {
        .terminalFrame(sessionId: "s1", fingerprint: 1, output: text, cursor: nil, hasMoreHistory: false, omittedLines: 0)
    }

    func testTerminalFrameComesOutAsRows() throws {
        screen.follow("s1")
        guard case .terminal(_, let update?) = try RemoteFrame.read(
            frame(output("a\n\u{1B}[1mb\u{1B}[0m\n\n")), session: phone, screen: screen
        ) else { return XCTFail("not a terminal frame") }
        XCTAssertEqual(update.frame.plainText, "a\nb")

        screen.follow(nil)
        guard case .terminal(_, nil) = try RemoteFrame.read(frame(output("c")), session: phone, screen: screen)
        else { return XCTFail("read for a session nobody follows") }
    }

    /// The fast way through the envelope takes only its usual spelling; any
    /// other JSON for the same envelope has to read the same.
    func testEveryWayToWriteTheEnvelopeIsRead() throws {
        let spellings: [(EncryptedEnvelope) -> String] = [
            { #"{"type":"enc","seq":\#($0.seq),"ct":"\#($0.ct)"}"# },
            { #" { "ct" : "\#($0.ct)" , "seq" : \#($0.seq) , "type" : "enc" } "# },
            { #"{"type":"\u0065nc","seq":\#($0.seq),"ct":"\#($0.ct)"}"# },
            { #"{"type":"enc","v":{"a":[1]},"seq":\#($0.seq),"ct":"\#($0.ct)"}"# },
            { #"{"type":"enc","seq":\#($0.seq).0,"ct":"\#($0.ct)","note":"a\"b"}"# },
        ]
        for spelling in spellings {
            let envelope = try host.encryptJSON(RemoteEvent.pong(ts: 7))
            guard case .event(.pong(ts: 7)) = try RemoteFrame.read(spelling(envelope), session: phone, screen: screen)
            else { return XCTFail("not read: \(spelling(envelope))") }
        }
    }

    func testReplayedOrChangedFrameIsRefused() throws {
        let text = try frame(.pong(ts: 1))
        _ = try RemoteFrame.read(text, session: phone, screen: screen)
        XCTAssertThrowsError(try RemoteFrame.read(text, session: phone, screen: screen))

        let sealed = try host.encryptJSON(RemoteEvent.pong(ts: 2))
        let flipped = (sealed.ct.first == "A" ? "B" : "A") + sealed.ct.dropFirst()
        let changed = #"{"type":"enc","seq":\#(sealed.seq),"ct":"\#(flipped)"}"#
        XCTAssertThrowsError(try RemoteFrame.read(changed, session: phone, screen: screen))
    }

    func testFramesOutsideTheSession() throws {
        func isIgnored(_ text: String, _ session: E2eeSession?) throws -> Bool {
            if case .ignored = try RemoteFrame.read(text, session: session, screen: screen) { return true }
            return false
        }
        XCTAssertTrue(try isIgnored("", nil))
        XCTAssertTrue(try isIgnored("not json", phone))
        XCTAssertTrue(try isIgnored(#"{"type":"presence"}"#, phone))
        XCTAssertTrue(try isIgnored(frame(.pong(ts: 1)), nil))
        guard case .relayError(let error) = try RemoteFrame.read(
            #"{"type":"relay_error","code":"HOST_OFFLINE"}"#, session: nil, screen: screen
        ) else { return XCTFail("relay error not read") }
        XCTAssertEqual(error.code, "HOST_OFFLINE")
    }

    func testBase64UrlReadsWhatFoundationWrites() throws {
        var random = SeededGenerator(state: 1)
        for size in 0..<200 {
            let data = Data((0..<size).map { _ in UInt8.random(in: 0...255, using: &random) })
            let padded = data.base64EncodedString()
                .replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_")
            let plain = padded.replacingOccurrences(of: "=", with: "")
            XCTAssertEqual(data.base64UrlEncodedString(), plain)
            guard size > 0 else { continue }
            XCTAssertEqual(try Data(base64UrlEncoded: plain), data)
            XCTAssertEqual(try Data(base64UrlEncoded: padded), data)
        }
        for bad in ["", "=", "A", "AAAAA", "AA+A", "AA/A", "AA A", "AA=A", "AAA\n", "AAé", "AA==="] {
            XCTAssertThrowsError(try Data(base64UrlEncoded: bad), bad)
        }
    }
}
