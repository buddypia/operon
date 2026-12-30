import XCTest
@testable import OperonRemoteKit

final class SessionActionTests: XCTestCase {
    private func actions(_ state: String, pinned: Bool = false, archived: Bool = false) -> [SessionAction] {
        let session = RemoteSessionEntry(
            id: "s1", project_id: "p1", name: "s1", agent: "claude", branch: nil,
            state: state, archived: archived, pinned: pinned
        )
        return SessionAction.available(for: session, archived: archived)
    }

    func testRunningSessionIsRenamedArchivedOrStopped() {
        for state in ["working", "waiting", "idle", "not-started", "running"] {
            XCTAssertEqual(actions(state), [.rename, .archive, .stop], state)
        }
    }

    func testEndedSessionIsRestartedInsteadOfStopped() {
        for state in ["failed", "lost"] {
            XCTAssertEqual(actions(state), [.rename, .archive, .restart], state)
        }
    }

    func testSessionBetweenStatesIsNeitherStoppedNorRestarted() {
        for state in ["starting", "stopping", "checking", "queued", "ready", "blocked"] {
            XCTAssertEqual(actions(state), [.rename, .archive], state)
        }
    }

    func testPinnedTabDoesNotCloseAndArchivedOneComesBack() {
        XCTAssertEqual(actions("idle", pinned: true), [.rename, .stop])
        XCTAssertEqual(actions("idle", archived: true), [.rename, .unarchive, .stop])
        XCTAssertEqual(actions("idle", pinned: true, archived: true), [.rename, .unarchive, .stop])
    }

    func testRenameCommandIsWhatTheMacReads() throws {
        let rename = RemoteCommand.renameSession(requestId: "r1", sessionId: "ABC", name: "新しい名前")
        let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(rename)) as? [String: String]
        XCTAssertEqual(json, [
            "type": "rename_session", "request_id": "r1", "session_id": "abc", "name": "新しい名前",
        ])
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(rename)),
            .renameSession(requestId: "r1", sessionId: "abc", name: "新しい名前")
        )
    }
}
