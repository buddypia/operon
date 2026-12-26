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

/// Per-bucket session counts for a project or a group folder.
public struct SessionStatusCounts: Equatable, Sendable {
    public private(set) var counts: [SessionStatusBucket: Int] = [:]

    public init() {}

    public init(states: [String]) {
        for state in states {
            add(SessionStatusBucket(state: state))
        }
    }

    public mutating func add(_ bucket: SessionStatusBucket, count: Int = 1) {
        counts[bucket, default: 0] += count
    }

    public mutating func merge(_ other: SessionStatusCounts) {
        for (bucket, count) in other.counts {
            add(bucket, count: count)
        }
    }

    public subscript(bucket: SessionStatusBucket) -> Int {
        counts[bucket] ?? 0
    }

    public var total: Int {
        counts.values.reduce(0, +)
    }

    /// The most urgent bucket holding at least one session, if any.
    public var dominant: SessionStatusBucket? {
        SessionStatusBucket.allCases.first { self[$0] > 0 }
    }

    /// Non-empty buckets, most urgent first.
    public var nonEmpty: [(bucket: SessionStatusBucket, count: Int)] {
        SessionStatusBucket.allCases.compactMap { bucket in
            let count = self[bucket]
            return count > 0 ? (bucket, count) : nil
        }
    }
}
