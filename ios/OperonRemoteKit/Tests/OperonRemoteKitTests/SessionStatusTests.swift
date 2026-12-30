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

    func testOnlyAWaitingSessionCanBeAnswered() {
        for state in ["waiting", "blocked", "failed", "lost", "working", "idle", "queued"] {
            let session = RemoteSessionEntry(id: "s", project_id: "p", name: "s", agent: "claude", branch: nil, state: state)
            XCTAssertEqual(session.awaitsAnswer, state == "waiting", state)
        }
    }
}
