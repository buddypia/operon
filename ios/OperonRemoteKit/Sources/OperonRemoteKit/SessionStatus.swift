import Foundation

/// What a session's published state means to the person holding the phone:
/// does it need them, is it busy, has it finished its turn, or did it break.
/// Ordered by urgency (most urgent first).
public enum SessionStatusBucket: Int, CaseIterable, Comparable, Sendable {
    case waiting
    case error
    case working
    case done
    case notStarted

    /// Maps the host's state token (see `agent_state_token` in the Mac app).
    public init(state: String) {
        switch state.lowercased() {
        case "waiting", "blocked", "approval":
            self = .waiting
        case "failed", "lost", "error":
            self = .error
        case "working", "running", "starting", "stopping", "queued", "checking", "ready", "active":
            self = .working
        case "not-started":
            self = .notStarted
        default:
            self = .done
        }
    }

    public static func < (lhs: Self, rhs: Self) -> Bool {
        lhs.rawValue < rhs.rawValue
    }
}

extension RemoteSessionEntry {
    /// Its CLI asks for an approval or an answer. A blocked session needs the
    /// person too, but it never started and has nothing to answer.
    public var awaitsAnswer: Bool { state.lowercased() == "waiting" }
}
