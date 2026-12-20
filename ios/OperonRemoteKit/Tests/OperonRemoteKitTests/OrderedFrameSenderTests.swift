import XCTest
@testable import OperonRemoteKit

private final class FrameLog: @unchecked Sendable {
    private let lock = NSLock()
    private var frames: [String] = []
    private var errors: [String] = []

    func sent(_ frame: String) {
        lock.lock()
        frames.append(frame)
        lock.unlock()
    }

    func failed(_ error: Error) {
        lock.lock()
        errors.append(String(describing: error))
        lock.unlock()
    }

    var sentFrames: [String] {
        lock.lock()
        defer { lock.unlock() }
        return frames
    }

    var failures: [String] {
        lock.lock()
        defer { lock.unlock() }
        return errors
    }
}

private struct TransportDown: Error {}

final class OrderedFrameSenderTests: XCTestCase {
    /// A transport whose sends take uneven time delivers the frames out of
    /// order unless one send finishes before the next starts.
    func testFramesReachTheTransportInTheOrderTheyWereQueued() async {
        let log = FrameLog()
        let sender = OrderedFrameSender(transport: { frame in
            try await Task.sleep(nanoseconds: UInt64.random(in: 0...400_000))
            log.sent(frame)
        })
        let frames = (0..<300).map(String.init)
        for frame in frames {
            sender.enqueue(frame)
        }
        await sender.finish()
        XCTAssertEqual(log.sentFrames, frames)
    }

    func testFramesQueuedFromManyTasksKeepEachTasksOrder() async {
        let log = FrameLog()
        let sender = OrderedFrameSender(transport: { frame in
            await Task.yield()
            log.sent(frame)
        })
        await withTaskGroup(of: Void.self) { group in
            for lane in 0..<4 {
                group.addTask {
                    for index in 0..<100 {
                        sender.enqueue("\(lane):\(index)")
                    }
                }
            }
        }
        await sender.finish()
        let sent = log.sentFrames
        XCTAssertEqual(sent.count, 400)
        for lane in 0..<4 {
            let indexes = sent.filter { $0.hasPrefix("\(lane):") }.compactMap { Int($0.dropFirst(2)) }
            XCTAssertEqual(indexes, Array(0..<100), "lane \(lane)")
        }
    }

    func testAFailedSendIsReportedOnceAndStopsTheQueue() async {
        let log = FrameLog()
        let sender = OrderedFrameSender(
            transport: { frame in
                if frame == "2" { throw TransportDown() }
                log.sent(frame)
            },
            onFailure: { log.failed($0) }
        )
        for frame in ["0", "1", "2", "3", "4"] {
            sender.enqueue(frame)
        }
        await sender.finish()
        XCTAssertEqual(log.sentFrames, ["0", "1"])
        XCTAssertEqual(log.failures.count, 1)
    }

    func testCancelDropsWhatIsStillQueued() async {
        let log = FrameLog()
        let sender = OrderedFrameSender(
            transport: { frame in
                try await Task.sleep(nanoseconds: 50_000_000)
                log.sent(frame)
            },
            onFailure: { log.failed($0) }
        )
        for frame in ["0", "1", "2"] {
            sender.enqueue(frame)
        }
        sender.cancel()
        await sender.finish()
        XCTAssertTrue(log.sentFrames.isEmpty)
        XCTAssertTrue(log.failures.isEmpty)
    }

    func testOnlyADeviceRevocationEndsThePairing() {
        XCTAssertTrue(RemoteDisconnect.eventEndsPairing(reason: "revoked"))
        for reason in ["host_shutdown", "kill_switch", "disabled", "relay_reconfigured", ""] {
            XCTAssertFalse(RemoteDisconnect.eventEndsPairing(reason: reason), reason)
        }
    }

    func testOnlyTheRelaysRevocationCloseEndsThePairing() {
        XCTAssertTrue(RemoteDisconnect.closeEndsPairing(code: 4001, reason: Data("Client access revoked".utf8)))
        XCTAssertFalse(RemoteDisconnect.closeEndsPairing(code: 4001, reason: Data("Disconnected by host".utf8)))
        XCTAssertFalse(RemoteDisconnect.closeEndsPairing(code: 4001, reason: nil))
        XCTAssertFalse(RemoteDisconnect.closeEndsPairing(code: 1001, reason: Data("Client access revoked".utf8)))
        XCTAssertFalse(RemoteDisconnect.closeEndsPairing(code: 1006, reason: nil))
    }
}
