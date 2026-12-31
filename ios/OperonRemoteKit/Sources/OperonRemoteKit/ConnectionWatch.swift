import Foundation

/// Whether a connection still reaches the Mac.
///
/// A socket does not say. The phone changes networks, or the relay holds a
/// connection whose Mac is gone, and it stays open with nothing coming
/// through, on 「接続中」 for as long as nobody restarts the app. So the phone
/// asks the Mac itself, through the encryption, and gives the connection up
/// when no answer comes.
///
/// Times are wall-clock dates: an app in the background is not running, and
/// the time it was not counts.
public struct ConnectionWatch: Sendable, Equatable {
    public enum Verdict: Sendable, Equatable {
        case fine
        /// Nothing has come in for a while: send a ping.
        case ask
        /// The Mac did not answer in time: connect again.
        case lost
    }

    /// From opening the socket to the Mac's welcome.
    public static let welcomeWithin: TimeInterval = 20
    public static let askAfter: TimeInterval = 25
    public static let answerWithin: TimeInterval = 10

    private var heard: Date
    private var owed: Date?

    /// A connection that is being opened: the Mac owes its welcome.
    public init(openedAt now: Date) {
        heard = now
        owed = now.addingTimeInterval(Self.welcomeWithin)
    }

    /// The Mac's words arrived: its welcome, or anything after it.
    public mutating func heardFromMac(at now: Date) {
        heard = now
        owed = nil
    }

    public mutating func check(at now: Date) -> Verdict {
        if let owed {
            return now >= owed ? .lost : .fine
        }
        guard now.timeIntervalSince(heard) >= Self.askAfter else { return .fine }
        return ask(at: now)
    }

    /// Asks without waiting for the silence, for an app that was away. What was
    /// owed before is forgotten: the answer may have come while nobody read it.
    public mutating func ask(at now: Date) -> Verdict {
        owed = now.addingTimeInterval(Self.answerWithin)
        return .ask
    }
}

/// Why the relay would not open a connection, from the status it answered with.
public enum RelayRefusal {
    public static func message(status: Int, locale: Locale = .current) -> String? {
        switch status {
        case 503:
            return KitL10n.string("Mac がリレーに接続していません。", locale: locale)
        case 429:
            return KitL10n.string("リレーの利用上限に達しました。", locale: locale)
        case 403:
            return KitL10n.string("リレーがこの端末を拒否しました。", locale: locale)
        case 401:
            return KitL10n.string("リレーへのサインインが必要です。", locale: locale)
        default:
            return nil
        }
    }
}
