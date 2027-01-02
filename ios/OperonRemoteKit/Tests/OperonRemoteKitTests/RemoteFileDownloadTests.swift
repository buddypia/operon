import Foundation
import XCTest

@testable import OperonRemoteKit

final class RemoteFileDownloadTests: XCTestCase {
    /// Hands out a file as the host does.
    private actor Host {
        let file: Data
        let isText: Bool
        /// Most bytes in the answer for an offset.
        let size: @Sendable (UInt64) -> Int
        private(set) var mostAtOnce = 0
        private(set) var offsets: [UInt64] = []
        private var now = 0

        init(_ file: Data, isText: Bool = false, size: @escaping @Sendable (UInt64) -> Int) {
            self.file = file
            self.isText = isText
            self.size = size
        }

        func read(_ offset: UInt64) async throws -> RemoteFileChunkPayload {
            now += 1
            mostAtOnce = max(mostAtOnce, now)
            offsets.append(offset)
            // Answers do not come in the order of the questions.
            try await Task.sleep(for: .milliseconds(offset % 3 == 0 ? 30 : 5))
            now -= 1
            let piece = file.dropFirst(Int(offset)).prefix(size(offset))
            let end = offset + UInt64(piece.count)
            return RemoteFileChunkPayload(
                requestId: "r", sessionId: "s", path: "p", name: "n", fileKind: "image", mimeType: "image/png",
                totalBytes: UInt64(file.count), offset: offset, nextOffset: end < file.count ? end : nil,
                isText: isText, text: isText ? String(decoding: piece, as: UTF8.self) : nil,
                dataB64: isText ? nil : piece.base64EncodedString()
            )
        }
    }

    private actor Progress {
        private(set) var bytes: [UInt64] = []
        func add(_ count: UInt64) { bytes.append(count) }
    }

    private func download(_ host: Host) async throws -> (RemoteFileDownload.Content, [UInt64]) {
        let progress = Progress()
        let content = try await RemoteFileDownload.run(
            read: { try await host.read($0) },
            received: { await progress.add($1) }
        )
        return (content, await progress.bytes)
    }

    private let file = Data((0..<1_003).map { UInt8(truncatingIfNeeded: $0 &* 31) })

    func testBinaryChunksAreAskedForTogetherAndPutInOrder() async throws {
        let host = Host(file) { _ in 100 }
        let (content, progress) = try await download(host)
        XCTAssertEqual(content, .binary(file))
        XCTAssertEqual(progress.last, 1_003)
        XCTAssertEqual(progress, progress.sorted())
        let most = await host.mostAtOnce
        XCTAssertEqual(most, RemoteFileDownload.requestsAtOnce)
        let asked = await host.offsets
        XCTAssertEqual(asked.count, 11)
    }

    /// A chunk that does not fit its frame comes back shorter.
    func testShortChunksAreAskedForAgain() async throws {
        let (content, _) = try await download(Host(file) { $0 % 200 == 0 ? 100 : 75 })
        XCTAssertEqual(content, .binary(file))
        let (first, _) = try await download(Host(file) { $0 == 0 ? 75 : 100 })
        XCTAssertEqual(first, .binary(file))
    }

    func testSmallAndEmptyFilesTakeOneRequest() async throws {
        for size in [0, 1, 100] {
            let host = Host(file.prefix(size)) { _ in 100 }
            let (content, _) = try await download(host)
            XCTAssertEqual(content, .binary(file.prefix(size)))
            let asked = await host.offsets
            XCTAssertEqual(asked, [0])
        }
    }

    func testTextIsReadOneChunkAfterAnother() async throws {
        let text = String(repeating: "0123456789", count: 20)
        let host = Host(Data(text.utf8), isText: true) { _ in 64 }
        let (content, progress) = try await download(host)
        XCTAssertEqual(content, .text(text))
        XCTAssertEqual(progress, [64, 128, 192, 200])
        let most = await host.mostAtOnce
        XCTAssertEqual(most, 1)
    }

    func testRefusalEndsTheDownload() async {
        struct Refused: Error {}
        let host = Host(file) { _ in 100 }
        do {
            _ = try await RemoteFileDownload.run(
                read: { offset in
                    if offset == 500 { throw Refused() }
                    return try await host.read(offset)
                },
                received: { _, _ in }
            )
            XCTFail("read a file the host refused")
        } catch {
            XCTAssertTrue(error is Refused)
        }
    }
}
