import XCTest
@testable import OperonRemoteKit

final class SessionStatusTests: XCTestCase {
    func testHostStateTokensMapToBuckets() {
        XCTAssertEqual(SessionStatusBucket(state: "waiting"), .waiting)
        XCTAssertEqual(SessionStatusBucket(state: "Blocked"), .waiting)
        XCTAssertEqual(SessionStatusBucket(state: "failed"), .error)
        XCTAssertEqual(SessionStatusBucket(state: "lost"), .error)
        for state in ["working", "running", "starting", "stopping", "queued", "checking"] {
            XCTAssertEqual(SessionStatusBucket(state: state), .working, state)
        }
        XCTAssertEqual(SessionStatusBucket(state: "idle"), .done)
        XCTAssertEqual(SessionStatusBucket(state: "at-prompt"), .done)
        XCTAssertEqual(SessionStatusBucket(state: "ready"), .working)
        XCTAssertEqual(SessionStatusBucket(state: "not-started"), .notStarted)
    }

    func testCountsMergeAndPickTheMostUrgentBucket() {
        var counts = SessionStatusCounts(states: ["idle", "working", "idle"])
        XCTAssertEqual(counts.dominant, .working)
        XCTAssertEqual(counts.total, 3)
        counts.merge(SessionStatusCounts(states: ["waiting", "failed"]))
        XCTAssertEqual(counts.dominant, .waiting)
        XCTAssertEqual(counts.nonEmpty.map(\.bucket), [.waiting, .error, .working, .done])
        XCTAssertEqual(counts[.done], 2)
        XCTAssertNil(SessionStatusCounts().dominant)
    }
}
