import Foundation

/// A link inside one row; the row's text starts at 0 (UTF-16).
public struct TerminalRowLink: Equatable, Sendable {
    public let range: NSRange
    public let url: URL
    public let isFile: Bool
}

/// One line of a capture, read once. The host sends the whole pane every time
/// anything on it changes, so nearly every line of a frame is a line of the
/// frame before. Those keep their row, the same object, and whoever draws them
/// sees with `===` that there is nothing to do.
public final class TerminalRow: Sendable {
    public let spans: [TerminalSpan]
    public let links: [TerminalRowLink]
    /// Length of the text in UTF-16, the unit of `NSTextStorage`.
    public let length: Int
    /// No visible text and no background block.
    public let isBlank: Bool

    /// The line as it was sent. How it looks also depends on the style that
    /// the line above left on.
    let raw: [UInt8]
    let rawHash: UInt64
    let startStyle: TerminalStyle
    let endStyle: TerminalStyle

    init(raw: [UInt8], hash: UInt64, after style: TerminalStyle) {
        var end = style
        let spans = raw.withUnsafeBufferPointer { TerminalText.spans(of: $0, style: &end) }
        self.spans = spans
        self.raw = raw
        rawHash = hash
        startStyle = style
        endStyle = end
        isBlank = TerminalText.isBlank(spans)
        let text = spans.count == 1 ? spans[0].text : spans.map(\.text).joined()
        length = text.utf16.count
        links = TerminalLinks.detect(in: text).compactMap { target in
            guard let url = target.linkURL else { return nil }
            let range = NSRange(target.range, in: text)
            guard range.length > 0 else { return nil }
            if case .path = target.kind {
                return TerminalRowLink(range: range, url: url, isFile: true)
            }
            return TerminalRowLink(range: range, url: url, isFile: false)
        }
    }

    public var text: String {
        spans.map(\.text).joined()
    }

    func hasSameText(as other: TerminalRow) -> Bool {
        self === other || (rawHash == other.rawHash && raw == other.raw)
    }
}

/// A capture cut into its lines, before any of them is read.
struct TerminalLines {
    private let bytes: [UInt8]
    /// Where each line starts, and where one after the last would.
    private let starts: [Int]
    private let hashes: [UInt64]

    init(_ capture: String) {
        let bytes = Array(capture.utf8)
        var starts = [0]
        var hashes: [UInt64] = []
        bytes.withUnsafeBufferPointer { all in
            var start = 0
            while !all.isEmpty, start <= all.count {
                let end = all[start...].firstIndex(of: 0x0A) ?? all.count
                hashes.append(Self.hash(UnsafeRawBufferPointer(rebasing: UnsafeRawBufferPointer(all)[start..<end])))
                start = end + 1
                starts.append(start)
            }
        }
        self.bytes = bytes
        self.starts = starts
        self.hashes = hashes
    }

    var count: Int { hashes.count }

    /// Whether `row` was read from the same text as this line.
    func isLine(_ index: Int, textOf row: TerminalRow) -> Bool {
        guard hashes[index] == row.rawHash else { return false }
        return row.raw.elementsEqual(bytes[starts[index]..<(starts[index + 1] - 1)])
    }

    /// How many lines from the first are the text of `rows` from its start.
    func commonPrefix(with rows: ArraySlice<TerminalRow>) -> Int {
        var length = 0
        for row in rows {
            guard length < count, isLine(length, textOf: row) else { break }
            length += 1
        }
        return length
    }

    /// The rows of the capture, the first one drawn after `style`. A line that
    /// `held` has in the same style comes back as that row.
    func rows(
        after style: TerminalStyle = TerminalStyle(),
        reusing held: ArraySlice<TerminalRow> = []
    ) -> [TerminalRow] {
        var rows: [TerminalRow] = []
        rows.reserveCapacity(count)
        var style = style
        // Where the next line probably is in `held`: lines move together when
        // the pane scrolls.
        var expected = held.startIndex
        for index in 0..<count {
            func holds(_ place: Int) -> Bool {
                held[place].startStyle == style && isLine(index, textOf: held[place])
            }
            let row: TerminalRow
            if held.indices.contains(expected), holds(expected) {
                row = held[expected]
                expected += 1
            } else if let found = held[expected...].indices.first(where: holds)
                ?? held[..<expected].indices.first(where: holds)
            {
                row = held[found]
                expected = found + 1
            } else {
                row = TerminalRow(
                    raw: Array(bytes[starts[index]..<(starts[index + 1] - 1)]),
                    hash: hashes[index],
                    after: style
                )
                if expected < held.endIndex { expected += 1 }
            }
            rows.append(row)
            style = row.endStyle
        }
        return rows
    }

    /// Eight bytes at a time. Two lines that share a hash are still compared.
    private static func hash(_ line: UnsafeRawBufferPointer) -> UInt64 {
        var hash = UInt64(line.count) &* 0x9E37_79B9_7F4A_7C15
        var at = 0
        while at < line.count {
            var word: UInt64 = 0
            let size = min(8, line.count - at)
            withUnsafeMutableBytes(of: &word) { into in
                into.copyMemory(from: UnsafeRawBufferPointer(rebasing: line[at..<(at + size)]))
            }
            hash = (hash ^ word) &* 0xFF51_AFD7_ED55_8CCD
            hash ^= hash >> 32
            at += size
        }
        return hash
    }
}
