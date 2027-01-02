import Foundation

/// Rows of the last frame that other rows take the place of.
public struct TerminalRowEdit: Equatable, Sendable {
    public let old: Range<Int>
    public let new: Range<Int>
}

/// Text of the last frame that the text of some rows takes the place of.
public struct TerminalTextPatch: Equatable, Sendable {
    /// In the text as the patches before this one left it.
    public let range: NSRange
    public let rows: Range<Int>
    public let newlineBefore: Bool
    public let newlineAfter: Bool
}

/// Everything the phone shows of a pane at one moment. It never changes, and
/// two frames are equal only if they are the same object, so comparing them
/// costs nothing.
public final class TerminalFrame: Sendable, Equatable {
    public static let empty = TerminalFrame(rows: [], after: nil)

    public let rows: [TerminalRow]
    /// Where each row starts in the text, in UTF-16, and where a row after the
    /// last would.
    private let starts: [Int]
    private let serial: UInt64
    /// What changed since the frame before, worked out off the main thread.
    private let change: (since: UInt64, edits: [TerminalRowEdit])?

    private static let serials = SerialNumbers()

    init(rows: [TerminalRow], after previous: TerminalFrame?) {
        self.rows = rows
        var starts: [Int] = []
        starts.reserveCapacity(rows.count + 1)
        var at = 0
        for row in rows {
            starts.append(at)
            at += row.length + 1
        }
        starts.append(at)
        self.starts = starts
        serial = Self.serials.next()
        change = previous.map { ($0.serial, Self.edits(from: $0.rows, to: rows)) }
    }

    public static func == (lhs: TerminalFrame, rhs: TerminalFrame) -> Bool {
        lhs === rhs
    }

    /// The text a copy puts on the clipboard.
    public var plainText: String {
        rows.map(\.text).joined(separator: "\n")
    }

    /// Length of the text in UTF-16, without a newline at its end.
    public var length: Int {
        max(0, starts[rows.count] - 1)
    }

    /// The row that the character at `location` of the text is in.
    public func rowIndex(at location: Int) -> Int {
        var (low, high) = (0, max(0, rows.count - 1))
        while low < high {
            let middle = (low + high + 1) / 2
            if starts[middle] <= location { low = middle } else { high = middle - 1 }
        }
        return low
    }

    /// Where a row is in the text, without its newline.
    public func characters(ofRow index: Int) -> NSRange {
        NSRange(location: starts[index], length: rows[index].length)
    }

    /// Turns the text of `old` into the text of this frame. They go from the
    /// end of the text to its start, so that no patch moves the next one.
    public func patches(from old: TerminalFrame) -> [TerminalTextPatch] {
        let edits = if let change, change.since == old.serial {
            change.edits
        } else {
            Self.edits(from: old.rows, to: rows)
        }
        return edits.reversed().map { edit in
            let reachesEnd = edit.old.upperBound == old.rows.count
            // The last row has no newline of its own: the one before it goes.
            let joins = reachesEnd && edit.old.lowerBound > 0
            let start = old.starts[edit.old.lowerBound] - (joins ? 1 : 0)
            let end = reachesEnd ? old.length : old.starts[edit.old.upperBound]
            return TerminalTextPatch(
                range: NSRange(location: start, length: end - start),
                rows: edit.new,
                newlineBefore: joins && !edit.new.isEmpty,
                newlineAfter: !reachesEnd && !edit.new.isEmpty
            )
        }
    }

    /// The rows that differ. Rows that only moved are kept: what scrolls off
    /// the top is one edit, and the lines that came in below are another.
    static func edits(from old: [TerminalRow], to new: [TerminalRow]) -> [TerminalRowEdit] {
        let shorter = min(old.count, new.count)
        var head = 0
        while head < shorter, old[head] === new[head] { head += 1 }
        var tail = 0
        while tail < shorter - head, old[old.count - 1 - tail] === new[new.count - 1 - tail] { tail += 1 }
        let oldRows = head..<(old.count - tail)
        let newRows = head..<(new.count - tail)
        if oldRows.isEmpty && newRows.isEmpty { return [] }
        if oldRows.isEmpty || newRows.isEmpty { return [TerminalRowEdit(old: oldRows, new: newRows)] }

        var edits: [TerminalRowEdit] = []
        var oldAt = oldRows.lowerBound
        var newAt = newRows.lowerBound
        func close(old oldStop: Int, new newStop: Int) {
            var (oldEnd, newEnd) = (oldStop, newStop)
            while oldAt < oldEnd, newAt < newEnd, old[oldAt] === new[newAt] {
                oldAt += 1
                newAt += 1
            }
            while oldEnd > oldAt, newEnd > newAt, old[oldEnd - 1] === new[newEnd - 1] {
                oldEnd -= 1
                newEnd -= 1
            }
            if oldAt < oldEnd || newAt < newEnd {
                edits.append(TerminalRowEdit(old: oldAt..<oldEnd, new: newAt..<newEnd))
            }
            oldAt = oldStop + 1
            newAt = newStop + 1
        }
        for anchor in anchors(old, oldRows, new, newRows) {
            close(old: anchor.old, new: anchor.new)
        }
        close(old: oldRows.upperBound, new: newRows.upperBound)
        return edits
    }

    /// Rows that appear once on each side, in the longest run that keeps their
    /// order: the fixed points between which the rest is compared.
    private static func anchors(
        _ old: [TerminalRow], _ oldRows: Range<Int>,
        _ new: [TerminalRow], _ newRows: Range<Int>
    ) -> [(old: Int, new: Int)] {
        let repeated = -1
        var places: [ObjectIdentifier: (old: Int, new: Int?)] = [:]
        places.reserveCapacity(oldRows.count)
        for index in oldRows {
            let id = ObjectIdentifier(old[index])
            places[id] = (places[id] == nil ? index : repeated, nil)
        }
        for index in newRows {
            let id = ObjectIdentifier(new[index])
            guard let place = places[id], place.old != repeated else { continue }
            places[id] = (place.new == nil ? place.old : repeated, index)
        }
        var pairs: [(old: Int, new: Int)] = []
        for index in newRows {
            guard let place = places[ObjectIdentifier(new[index])], place.old != repeated, place.new == index
            else { continue }
            pairs.append((place.old, index))
        }
        // Longest increasing subsequence by `old`; `new` already increases.
        var ends: [Int] = []
        var before = [Int](repeating: -1, count: pairs.count)
        for (index, pair) in pairs.enumerated() {
            var low = 0
            var high = ends.count
            while low < high {
                let middle = (low + high) / 2
                if pairs[ends[middle]].old < pair.old { low = middle + 1 } else { high = middle }
            }
            if low > 0 { before[index] = ends[low - 1] }
            if low == ends.count { ends.append(index) } else { ends[low] = index }
        }
        var chain: [(old: Int, new: Int)] = []
        var at = ends.last ?? -1
        while at >= 0 {
            chain.append(pairs[at])
            at = before[at]
        }
        return chain.reversed()
    }

    private final class SerialNumbers: @unchecked Sendable {
        private let lock = NSLock()
        private var last: UInt64 = 0

        func next() -> UInt64 {
            lock.withLock {
                last += 1
                return last
            }
        }
    }
}

/// The subscribed pane as the phone holds it: the live tail the host keeps
/// sending, below the normal-screen scrollback above it, without duplicating
/// lines across the boundary. The scrollback is the older pages loaded so far
/// and the lines that scrolled out of the live tail since. Those stay, so a
/// pane that scrolls only grows at its end, which costs the text view nothing
/// for the lines already on it; taking lines off its top lays all of them out
/// again.
public struct TerminalScreen: Sendable {
    /// Scrolled lines kept before the oldest go, and how many then stay.
    static let maxScrolledLines = 3_000
    static let keptScrolledLines = 500
    /// Lines in a row that have to be the same for the live tail to be taken
    /// for the continuation of what is held.
    private static let convincingRun = 16

    public private(set) var frame: TerminalFrame = .empty
    public private(set) var hasMoreHistory = false
    public private(set) var omittedLines = 0
    public private(set) var isAlternate = false
    private var history: [TerminalRow] = []
    private var live: [TerminalRow] = []
    /// Lines that joined the history from the live tail.
    private var scrolledLines = 0
    private var hasLoadedPages = false
    /// The host has nothing above the last page it sent.
    private var reachedOldest = false

    /// Normal-screen lines held, which is where the next older page ends.
    public var heldLineCount: Int {
        isAlternate ? 0 : history.count + live.count
    }

    public init() {}

    /// A full-screen program's screen: it has no scrollback, and ends what was
    /// loaded of the normal screen's.
    public mutating func showAlternate(_ output: String) {
        dropHistory()
        hasMoreHistory = false
        omittedLines = 0
        isAlternate = true
        live = TerminalLines(output).rows(reusing: live[...])
        show(live)
    }

    /// `omittedLines` is how many lines the host holds above `output`.
    public mutating func showLive(_ output: String, hasMoreHistory: Bool, omittedLines: Int) {
        let lines = TerminalLines(output)
        let held = isAlternate ? [] : history + live
        isAlternate = false
        // The host sends a few lines more or less each time, whatever fits.
        let recent = held[max(0, held.count - live.count - lines.count)...]

        if omittedLines <= 0 {
            // Nothing is above these lines: the pane was cleared, or is short.
            dropHistory()
        } else if let start = Self.place(of: lines, in: recent) {
            scrolledLines = max(0, scrolledLines + start - history.count)
            history = Array(held[..<start])
            if scrolledLines > Self.maxScrolledLines {
                history.removeFirst(max(0, history.count - Self.keptScrolledLines))
                scrolledLines = history.count
                hasLoadedPages = false
                reachedOldest = false
            }
        } else if !hasLoadedPages {
            // Drawn anew, or more came at once than one frame holds.
            dropHistory()
        }

        live = lines.rows(after: history.last?.endStyle ?? TerminalStyle(), reusing: recent)
        self.omittedLines = max(0, omittedLines - history.count)
        self.hasMoreHistory = hasMoreHistory && !reachedOldest && (history.isEmpty || self.omittedLines > 0)
        show(history + live)
    }

    /// Puts an older page above what is held.
    public mutating func prependOlder(_ output: String, hasMore: Bool, omittedLines: Int) {
        let older = TerminalLines(output).rows()
        if !older.isEmpty {
            let overlap = Self.overlap(endOf: older, startOf: history + live)
            history.insert(contentsOf: older.dropLast(overlap), at: 0)
            carryStyles()
        }
        self.omittedLines = max(0, omittedLines)
        hasMoreHistory = hasMore && self.omittedLines > 0
        hasLoadedPages = true
        reachedOldest = !hasMoreHistory
        show(history + live)
    }

    private mutating func dropHistory() {
        history = []
        scrolledLines = 0
        hasLoadedPages = false
        reachedOldest = false
    }

    /// Trailing blank rows are not shown; blank rows in the middle are.
    private mutating func show(_ rows: [TerminalRow]) {
        var rows = rows
        while let last = rows.last, last.isBlank { rows.removeLast() }
        guard !rows.elementsEqual(frame.rows, by: ===) else { return }
        frame = TerminalFrame(rows: rows, after: frame)
    }

    /// A style left on at the end of a line goes on in the next one, so rows
    /// that got other lines above them may have to be read again.
    private mutating func carryStyles() {
        var style = TerminalStyle()
        for index in history.indices {
            Self.carry(&style, into: &history[index])
        }
        for index in live.indices {
            Self.carry(&style, into: &live[index])
        }
    }

    private static func carry(_ style: inout TerminalStyle, into row: inout TerminalRow) {
        if row.startStyle != style {
            row = TerminalRow(raw: row.raw, hash: row.rawHash, after: style)
        }
        style = row.endStyle
    }

    /// Where in `held` the lines start, if they are a later look at it: the
    /// place from which the most of them are the same. Only the end of a pane
    /// changes in place, so the lines that differ come after those.
    private static func place(of lines: TerminalLines, in held: ArraySlice<TerminalRow>) -> Int? {
        guard lines.count > 0 else { return nil }
        var best: (start: Int, run: Int)?
        for start in held.indices where lines.isLine(0, textOf: held[start]) {
            let run = lines.commonPrefix(with: held[start...])
            if run > (best?.run ?? 0) { best = (start, run) }
        }
        guard let best, best.run >= min(convincingRun, lines.count, held.endIndex - best.start) else { return nil }
        return best.start
    }

    private static func overlap(endOf upper: [TerminalRow], startOf lower: [TerminalRow]) -> Int {
        let limit = min(upper.count, lower.count, 128)
        guard limit > 0 else { return 0 }
        for count in stride(from: limit, through: 1, by: -1)
        where (0..<count).allSatisfy({ upper[upper.count - count + $0].hasSameText(as: lower[$0]) }) {
            return count
        }
        return 0
    }
}

/// What the main thread needs from a frame that was read elsewhere.
public struct TerminalScreenUpdate: Sendable {
    /// Which subscription it belongs to; see `TerminalScreenReader.isCurrent`.
    fileprivate let subscription: UInt64
    public let frame: TerminalFrame
    public let isAlternate: Bool
    public let hasMoreHistory: Bool
    public let omittedLines: Int
    public let heldLineCount: Int
}

/// The one screen that frames are read into, off the main thread, while the
/// main thread decides whose frames they are.
public final class TerminalScreenReader: @unchecked Sendable {
    private let lock = NSLock()
    private var screen = TerminalScreen()
    private var sessionId: String?
    private var subscription: UInt64 = 0

    public init() {}

    /// Takes frames of this session from now on, or of none. What is held
    /// stays: the same session may come back. `reset` drops it.
    public func follow(_ sessionId: String?) {
        lock.withLock {
            guard sessionId != self.sessionId else { return }
            self.sessionId = sessionId
            subscription += 1
        }
    }

    public func reset() {
        lock.withLock {
            screen = TerminalScreen()
            subscription += 1
        }
    }

    /// False once the screen was reset or given to another session while the
    /// update was on its way to the main thread.
    public func isCurrent(_ update: TerminalScreenUpdate) -> Bool {
        lock.withLock { update.subscription == subscription }
    }

    /// Returns nil for a session nobody follows.
    public func read(
        sessionId: String,
        output: String,
        alternateScreen: Bool,
        hasMoreHistory: Bool,
        omittedLines: Int
    ) -> TerminalScreenUpdate? {
        update(sessionId) { screen in
            if alternateScreen {
                screen.showAlternate(output)
            } else {
                screen.showLive(output, hasMoreHistory: hasMoreHistory, omittedLines: omittedLines)
            }
            return true
        }
    }

    public func readHistory(
        sessionId: String,
        output: String,
        hasMore: Bool,
        omittedLines: Int
    ) -> TerminalScreenUpdate? {
        update(sessionId) { screen in
            guard !screen.isAlternate else { return false }
            screen.prependOlder(output, hasMore: hasMore, omittedLines: omittedLines)
            return true
        }
    }

    private func update(_ sessionId: String, _ body: (inout TerminalScreen) -> Bool) -> TerminalScreenUpdate? {
        lock.withLock {
            guard self.sessionId?.caseInsensitiveCompare(sessionId) == .orderedSame, body(&screen) else {
                return nil
            }
            return TerminalScreenUpdate(
                subscription: subscription,
                frame: screen.frame,
                isAlternate: screen.isAlternate,
                hasMoreHistory: screen.hasMoreHistory,
                omittedLines: screen.omittedLines,
                heldLineCount: screen.heldLineCount
            )
        }
    }
}
