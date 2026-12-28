import XCTest
@testable import OperonRemoteKit

final class SessionNavigationTests: XCTestCase {
    private func session(
        _ id: String,
        state: String = "idle",
        archived: Bool = false
    ) -> RemoteSessionEntry {
        RemoteSessionEntry(
            id: id,
            project_id: "p1",
            name: id,
            agent: "codex",
            branch: nil,
            state: state,
            archived: archived
        )
    }

    func testObservedSessionDisappearingWhileOnlineEnds() {
        let other = session("s2")
        XCTAssertTrue(
            SessionNavigation.sessionEnded(
                sessionId: "s1",
                wasObservedInSnapshot: true,
                isOnline: true,
                sessions: [other]
            )
        )
        XCTAssertTrue(
            SessionNavigation.sessionEnded(
                sessionId: "s1",
                wasObservedInSnapshot: true,
                isOnline: true,
                sessions: []
            )
        )
    }

    func testUnobservedSessionDoesNotEndPrematurely() {
        XCTAssertFalse(
            SessionNavigation.sessionEnded(
                sessionId: "s-new",
                wasObservedInSnapshot: false,
                isOnline: true,
                sessions: [session("s1")]
            )
        )
    }

    func testOfflineSnapshotDoesNotEndSession() {
        XCTAssertFalse(
            SessionNavigation.sessionEnded(
                sessionId: "s1",
                wasObservedInSnapshot: true,
                isOnline: false,
                sessions: []
            )
        )
    }

    func testArchivedFailedLostAndStoppingSessionsStayOpen() {
        for entry in [
            session("s1", state: "idle", archived: true),
            session("s1", state: "failed"),
            session("s1", state: "lost"),
            session("s1", state: "stopping"),
        ] {
            XCTAssertFalse(
                SessionNavigation.sessionEnded(
                    sessionId: "s1",
                    wasObservedInSnapshot: true,
                    isOnline: true,
                    sessions: [entry]
                )
            )
        }
    }

    func testSessionIdComparisonIsCaseInsensitive() {
        XCTAssertFalse(
            SessionNavigation.sessionEnded(
                sessionId: "ABCDEF01-2345-6789-ABCD-EF0123456789",
                wasObservedInSnapshot: true,
                isOnline: true,
                sessions: [session("abcdef01-2345-6789-abcd-ef0123456789")]
            )
        )
    }

    func testPathAfterLeavingSessionPopsBackToSessionList() {
        XCTAssertEqual(
            SessionNavigation.pathAfterLeavingSession("s1", from: [.session("s1")]),
            []
        )
        XCTAssertEqual(
            SessionNavigation.pathAfterLeavingSession("s1", from: [.project("p1"), .session("s1")]),
            [.project("p1")]
        )
        XCTAssertEqual(
            SessionNavigation.pathAfterLeavingSession("s1", from: [.group("g1"), .project("p1"), .session("s1")]),
            [.group("g1"), .project("p1")]
        )
        XCTAssertEqual(
            SessionNavigation.pathAfterLeavingSession("s1", from: [.session("s2")]),
            [.session("s2")]
        )
        XCTAssertEqual(
            SessionNavigation.pathAfterLeavingSession("s1", from: []),
            []
        )
    }
}
