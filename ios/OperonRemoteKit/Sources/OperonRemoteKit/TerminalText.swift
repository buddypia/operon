import Foundation

/// A colour as the pane's program set it (change 358): one of the 256 indexed
/// colours, or a 24-bit one.
public enum TerminalColor: Equatable, Hashable, Sendable {
    case indexed(UInt8)
    case rgb(UInt8, UInt8, UInt8)
}

/// The SGR attributes of a run of text.
public struct TerminalStyle: Equatable, Hashable, Sendable {
    public var foreground: TerminalColor?
    public var background: TerminalColor?
    public var bold = false
    public var dim = false
    public var italic = false
    public var underline = false
    public var inverse = false

    public init() {}
}

/// A run of text that shares one style.
public struct TerminalSpan: Equatable, Hashable, Sendable {
    public let text: String
    public let style: TerminalStyle

    public init(text: String, style: TerminalStyle) {
        self.text = text
        self.style = style
    }
}

/// Reads a tmux `capture-pane -e` capture into styled lines (change 358): SGR
/// sequences become styles, every other escape sequence is dropped, so the
/// phone shows the colours and highlighted menu rows a terminal would.
public enum TerminalText {
    public static func lines(_ capture: String) -> [[TerminalSpan]] {
        var lines: [[TerminalSpan]] = []
        var line: [TerminalSpan] = []
        var run = ""
        var style = TerminalStyle()
        let scalars = Array(capture.unicodeScalars)
        var i = 0

        func flushRun() {
            if !run.isEmpty {
                line.append(TerminalSpan(text: run, style: style))
                run = ""
            }
        }

        while i < scalars.count {
            let scalar = scalars[i]
            i += 1
            switch scalar {
            case "\n":
                flushRun()
                lines.append(line)
                line = []
            case "\r":
                continue
            case "\u{1B}":
                guard i < scalars.count else { break }
                let kind = scalars[i]
                if kind == "[" {
                    var j = i + 1
                    while j < scalars.count, !(0x40...0x7E).contains(scalars[j].value) {
                        j += 1
                    }
                    guard j < scalars.count else {
                        i = scalars.count
                        break
                    }
                    if scalars[j] == "m" {
                        flushRun()
                        let params = String(String.UnicodeScalarView(scalars[(i + 1)..<j]))
                        applySGR(params, to: &style)
                    }
                    i = j + 1
                } else if kind == "]" {
                    // OSC: up to BEL or ST.
                    var j = i + 1
                    while j < scalars.count {
                        if scalars[j] == "\u{07}" {
                            j += 1
                            break
                        }
                        if scalars[j] == "\u{1B}", j + 1 < scalars.count, scalars[j + 1] == "\\" {
                            j += 2
                            break
                        }
                        j += 1
                    }
                    i = j
                } else {
                    i += 1
                }
            default:
                if scalar.value < 0x20 && scalar != "\t" {
                    continue
                }
                run.unicodeScalars.append(scalar)
            }
        }
        flushRun()
        if !line.isEmpty {
            lines.append(line)
        }
        return lines
    }

    /// The line that draws widest in a monospaced font, judged by its
    /// characters alone: an East Asian or emoji glyph is one em wide, any
    /// other 0.6 em. The phone lays this one line out to learn how wide the
    /// whole capture is, instead of laying out every line.
    public static func widestLine(_ lines: [[TerminalSpan]]) -> [TerminalSpan] {
        var widest: [TerminalSpan] = []
        var widestWidth = 0
        for line in lines {
            var width = 0
            for span in line {
                for scalar in span.text.unicodeScalars {
                    width += scalar.value >= 0x1100 ? 5 : 3
                }
            }
            if width > widestWidth {
                widestWidth = width
                widest = line
            }
        }
        return widest
    }

    /// Drops trailing lines that carry no visible text or background block,
    /// keeping blank lines in the middle intact.
    public static func trimTrailingBlankLines(_ lines: [[TerminalSpan]]) -> [[TerminalSpan]] {
        var end = lines.count
        while end > 0 {
            let line = lines[end - 1]
            let isBlank = line.allSatisfy { span in
                span.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                    && span.style.background == nil
                    && !span.style.inverse
            }
            if isBlank {
                end -= 1
            } else {
                break
            }
        }
        return end == lines.count ? lines : Array(lines[..<end])
    }

    /// The capture's text with every escape sequence removed.
    public static func plain(_ capture: String) -> String {
        plain(lines(capture))
    }

    /// Styled lines as the text a copy puts on the clipboard.
    public static func plain(_ lines: [[TerminalSpan]]) -> String {
        lines
            .map { $0.map(\.text).joined() }
            .joined(separator: "\n")
    }

    static func applySGR(_ params: String, to style: inout TerminalStyle) {
        let codes = params.isEmpty
            ? [0]
            : params.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
        var k = 0
        func extendedColor() -> TerminalColor? {
            guard k + 1 < codes.count else { return nil }
            if codes[k + 1] == 5, k + 2 < codes.count {
                let index = UInt8(clamping: codes[k + 2])
                k += 2
                return .indexed(index)
            }
            if codes[k + 1] == 2, k + 4 < codes.count {
                let color = TerminalColor.rgb(
                    UInt8(clamping: codes[k + 2]),
                    UInt8(clamping: codes[k + 3]),
                    UInt8(clamping: codes[k + 4])
                )
                k += 4
                return color
            }
            return nil
        }
        while k < codes.count {
            let code = codes[k]
            switch code {
            case 0: style = TerminalStyle()
            case 1: style.bold = true
            case 2: style.dim = true
            case 3: style.italic = true
            case 4: style.underline = true
            case 7: style.inverse = true
            case 22:
                style.bold = false
                style.dim = false
            case 23: style.italic = false
            case 24: style.underline = false
            case 27: style.inverse = false
            case 30...37: style.foreground = .indexed(UInt8(code - 30))
            case 38: style.foreground = extendedColor()
            case 39: style.foreground = nil
            case 40...47: style.background = .indexed(UInt8(code - 40))
            case 48: style.background = extendedColor()
            case 49: style.background = nil
            case 90...97: style.foreground = .indexed(UInt8(code - 90 + 8))
            case 100...107: style.background = .indexed(UInt8(code - 100 + 8))
            default: break
            }
            k += 1
        }
    }
}

/// What a key on the phone writes to the pane (change 358), as a terminal
/// would: the host turns these bytes back into tmux key names.
public enum TerminalKeys {
    public static let escape = "\u{1B}"
    public static let tab = "\t"
    public static let backTab = "\u{1B}[Z"
    public static let enter = "\r"
    public static let backspace = "\u{7F}"
    public static let up = "\u{1B}[A"
    public static let down = "\u{1B}[B"
    public static let right = "\u{1B}[C"
    public static let left = "\u{1B}[D"
    public static let home = "\u{1B}[H"
    public static let end = "\u{1B}[F"
    public static let pageUp = "\u{1B}[5~"
    public static let pageDown = "\u{1B}[6~"
    public static let delete = "\u{1B}[3~"
    public static let space = " "
    public static let shiftEnter = "\u{1B}[13;2u"
    public static let ctrlB = "\u{02}"
    public static let ctrlC = "\u{03}"
    public static let ctrlD = "\u{04}"
    public static let ctrlG = "\u{07}"
    public static let ctrlL = "\u{0C}"
    public static let ctrlO = "\u{0F}"
    public static let ctrlR = "\u{12}"
    public static let ctrlT = "\u{14}"
    public static let ctrlU = "\u{15}"
    public static let ctrlW = "\u{17}"
    public static let ctrlX = "\u{18}"
    public static let ctrlZ = "\u{1A}"

    /// `text` typed with Ctrl and/or Alt held. Ctrl turns a letter or one of
    /// `@[\]^_?` and space into its control character; Alt prefixes ESC.
    /// Ctrl on a cursor key becomes its xterm modified form.
    public static func modified(_ text: String, ctrl: Bool, alt: Bool) -> String {
        guard ctrl || alt else { return text }
        if let cursor = cursorFinal(text) {
            let modifier = 1 + (alt ? 2 : 0) + (ctrl ? 4 : 0)
            return "\u{1B}[1;\(modifier)\(cursor)"
        }
        var out = text
        if ctrl, let control = controlCharacter(for: text) {
            out = control
        }
        if alt {
            out = escape + out
        }
        return out
    }

    /// Pasted text as a terminal sends it: every line break is the Enter key.
    public static func pasted(_ text: String) -> String {
        text
            .replacingOccurrences(of: "\r\n", with: enter)
            .replacingOccurrences(of: "\n", with: enter)
    }

    /// Normalizes line breaks to `\n` and splits pasted text into UTF-8
    /// chunks that fit within the remote command byte ceiling.
    public static func pasteChunks(_ text: String, maxBytes: Int = 4000) -> [String] {
        let normalized = text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        guard !normalized.isEmpty else { return [] }
        let limit = max(4, maxBytes)
        var chunks: [String] = []
        var chunk = ""
        var chunkBytes = 0

        func appendUnit(_ unit: String, byteCount: Int) {
            if !chunk.isEmpty && chunkBytes + byteCount > limit {
                chunks.append(chunk)
                chunk = ""
                chunkBytes = 0
            }
            chunk.append(contentsOf: unit)
            chunkBytes += byteCount
        }

        for character in normalized {
            let piece = String(character)
            let bytes = piece.utf8.count
            if bytes <= limit {
                appendUnit(piece, byteCount: bytes)
            } else {
                for scalar in character.unicodeScalars {
                    let s = String(scalar)
                    appendUnit(s, byteCount: s.utf8.count)
                }
            }
        }
        if !chunk.isEmpty {
            chunks.append(chunk)
        }
        return chunks
    }

    static func cursorFinal(_ text: String) -> Character? {
        switch text {
        case up: return "A"
        case down: return "B"
        case right: return "C"
        case left: return "D"
        default: return nil
        }
    }

    static func controlCharacter(for text: String) -> String? {
        guard text.unicodeScalars.count == 1, let scalar = text.unicodeScalars.first else {
            return nil
        }
        let value = scalar.value
        switch value {
        case 0x61...0x7A: // a-z
            return String(UnicodeScalar(UInt8(value - 0x60)))
        case 0x40...0x5F: // @ A-Z [ \ ] ^ _
            return String(UnicodeScalar(UInt8(value - 0x40)))
        case 0x20: // space
            return "\u{0}"
        case 0x3F: // ?
            return "\u{7F}"
        default:
            return nil
        }
    }
}

/// Decides when vertical scroll geometry changes should pause/resume auto-follow
/// or forward scroll wheel notches to an alternate-screen CLI.
public struct TerminalScrollTracker: Equatable, Sendable {
    public enum ScrollAction: Equatable, Sendable {
        case none
        case pauseFollow
        case resumeFollow
        case remoteScroll(Int16)
    }

    public private(set) var lastTop: Double?
    public private(set) var lastContentHeight: Double?
    public private(set) var lastRemoteScrollAt: Date?

    public init() {}

    public mutating func reset() {
        lastTop = nil
        lastContentHeight = nil
        lastRemoteScrollAt = nil
    }

    public mutating func evaluate(
        topMinY: Double,
        bottomMaxY: Double,
        viewportHeight: Double,
        padding: Double = 8,
        alternateScreen: Bool,
        isFollowing: Bool,
        now: Date
    ) -> ScrollAction {
        guard viewportHeight > 0 else { return .none }
        let contentHeight = max(0, bottomMaxY - topMinY)
        let prevTop = lastTop
        let prevHeight = lastContentHeight
        lastTop = topMinY
        lastContentHeight = contentHeight

        if alternateScreen {
            let overscrollThreshold: Double = 24
            let cooldown: TimeInterval = 0.14
            let fitsInViewport = contentHeight <= max(0, viewportHeight - padding * 2) + 4
            let pulledTop = topMinY > padding + overscrollThreshold
            let pulledBottom = fitsInViewport
                ? topMinY < padding - overscrollThreshold
                : bottomMaxY < viewportHeight - padding - overscrollThreshold
            let cooledDown = lastRemoteScrollAt.map { now.timeIntervalSince($0) >= cooldown } ?? true
            if pulledTop && cooledDown {
                lastRemoteScrollAt = now
                return .remoteScroll(5)
            }
            if pulledBottom && cooledDown {
                lastRemoteScrollAt = now
                return .remoteScroll(-5)
            }
        }

        if let prevTop, let prevHeight, abs(contentHeight - prevHeight) < 4 {
            if isFollowing && topMinY > prevTop + 2 && bottomMaxY > viewportHeight + 24 {
                return .pauseFollow
            }
            if !isFollowing && !alternateScreen && topMinY < prevTop - 2 && bottomMaxY <= viewportHeight + 12 {
                return .resumeFollow
            }
        }

        return .none
    }
}

/// Pure offset calculation for a 2D scrolling terminal view so live frames
/// preserve the user's horizontal pan position instead of snapping back left.
public struct TerminalScrollOffset: Equatable, Sendable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }

    /// Resolves the target scroll offset after terminal content updates.
    ///
    /// - Horizontal (`x`): resets to `minX` only when line wrapping is enabled
    ///   or `resetHorizontal` is requested (for example on session switch);
    ///   otherwise preserves `saved.x` clamped to `[minX, maxX]`.
    /// - Vertical (`y`): snaps to `maxY` when `followBottom` is true;
    ///   otherwise preserves `saved.y` clamped to `[minY, maxY]`.
    public static func resolved(
        saved: TerminalScrollOffset,
        contentWidth: Double,
        contentHeight: Double,
        viewportWidth: Double,
        viewportHeight: Double,
        insetLeft: Double = 0,
        insetRight: Double = 0,
        insetTop: Double = 0,
        insetBottom: Double = 0,
        wrapLines: Bool,
        followBottom: Bool,
        resetHorizontal: Bool = false
    ) -> TerminalScrollOffset {
        let minX = -insetLeft
        let maxX = max(minX, contentWidth - viewportWidth + insetRight)
        let minY = -insetTop
        let maxY = max(minY, contentHeight - viewportHeight + insetBottom)

        let targetX: Double
        if wrapLines || resetHorizontal {
            targetX = minX
        } else {
            targetX = min(max(saved.x, minX), maxX)
        }

        let targetY: Double
        if followBottom {
            targetY = maxY
        } else {
            targetY = min(max(saved.y, minY), maxY)
        }

        return TerminalScrollOffset(x: targetX, y: targetY)
    }

    /// Returns `true` when a scroll drag moved predominantly horizontally, so
    /// vertical follow-pause and alternate-screen overscroll trackers ignore it.
    public static func isHorizontalDrag(
        from start: TerminalScrollOffset,
        to current: TerminalScrollOffset,
        threshold: Double = 6
    ) -> Bool {
        let dx = abs(current.x - start.x)
        let dy = abs(current.y - start.y)
        return dx > dy && dx > threshold
    }
}

/// Holds live updates while a user has an active text selection or scroll
/// gesture, then releases the latest snapshot once both end.
public struct SelectionUpdateGate<Content: Equatable>: Equatable {
    public private(set) var displayed: Content
    public private(set) var isSelecting: Bool = false
    public private(set) var isScrolling: Bool = false
    public var isPaused: Bool { isSelecting || isScrolling }
    private var pending: Content?

    public init(initial: Content) {
        self.displayed = initial
    }

    public mutating func receive(_ content: Content) -> Content? {
        if isPaused {
            pending = content
            return nil
        }
        guard content != displayed else {
            pending = nil
            return nil
        }
        displayed = content
        pending = nil
        return content
    }

    public mutating func setSelecting(_ selecting: Bool) -> Content? {
        isSelecting = selecting
        return flushIfReady()
    }

    public mutating func setScrolling(_ scrolling: Bool) -> Content? {
        isScrolling = scrolling
        return flushIfReady()
    }

    public mutating func reset(to content: Content) {
        displayed = content
        pending = nil
        isSelecting = false
        isScrolling = false
    }

    private mutating func flushIfReady() -> Content? {
        guard !isPaused, let next = pending else { return nil }
        pending = nil
        guard next != displayed else { return nil }
        displayed = next
        return next
    }
}

extension SelectionUpdateGate: Sendable where Content: Sendable {}

/// Converts two-finger vertical pan deltas into throttled remote wheel notches
/// for alternate-screen CLIs (such as Grok Build or OpenCode).
public struct TwoFingerScrollAccumulator: Equatable, Sendable {
    public let deadzone: Double
    public let pointsPerNotch: Double
    public let maxNotchesPerBurst: Int16
    public let cooldown: TimeInterval

    private var pendingY: Double = 0
    private var engaged: Bool = false
    private var lastEmitAt: Date?

    public init(
        deadzone: Double = 6.0,
        pointsPerNotch: Double = 8.0,
        maxNotchesPerBurst: Int16 = 15,
        cooldown: TimeInterval = 0.07
    ) {
        self.deadzone = max(0, deadzone)
        self.pointsPerNotch = max(1, pointsPerNotch)
        self.maxNotchesPerBurst = max(1, maxNotchesPerBurst)
        self.cooldown = max(0, cooldown)
    }

    public mutating func reset() {
        pendingY = 0
        engaged = false
        lastEmitAt = nil
    }

    /// Consumes a vertical finger movement delta (`deltaY > 0` = drag down ->
    /// positive notches scrolling up toward older output).
    public mutating func consume(deltaY: Double, now: Date) -> Int16? {
        pendingY += deltaY
        if !engaged {
            guard abs(pendingY) >= deadzone else { return nil }
            engaged = true
        }
        if let lastEmitAt, now.timeIntervalSince(lastEmitAt) < cooldown {
            return nil
        }
        let raw = Int((pendingY / pointsPerNotch).rounded(.towardZero))
        guard raw != 0 else { return nil }
        pendingY -= Double(raw) * pointsPerNotch
        let limit = Int(maxNotchesPerBurst)
        let clamped = max(-limit, min(limit, raw))
        lastEmitAt = now
        return Int16(clamped)
    }
}

/// Prepends older normal-screen scrollback chunks above live terminal frames
/// without duplicating lines across the chunk boundary.
public struct TerminalHistoryBuffer: Equatable, Sendable {
    public private(set) var prependedLines: [String] = []
    private var lastLiveTailLines: [String] = []
    public private(set) var liveTailLineCount: Int = 0
    public private(set) var hasMoreHistory: Bool = false
    public private(set) var omittedLines: Int = 0
    public private(set) var totalLines: Int = 0

    public var heldLineCount: Int {
        prependedLines.count + liveTailLineCount
    }

    public init() {}

    public mutating func reset() {
        prependedLines.removeAll()
        lastLiveTailLines.removeAll()
        liveTailLineCount = 0
        hasMoreHistory = false
        omittedLines = 0
        totalLines = 0
    }

    public mutating func mergeLiveTail(
        _ liveTail: String,
        hasMoreHistory: Bool,
        omittedLines: Int,
        totalLines: Int?
    ) -> String {
        let liveLines = Self.splitLines(liveTail)
        defer {
            lastLiveTailLines = liveLines
            liveTailLineCount = liveLines.count
        }
        if let totalLines {
            self.totalLines = max(self.totalLines, totalLines)
        }
        if prependedLines.isEmpty {
            self.hasMoreHistory = hasMoreHistory
            self.omittedLines = max(0, omittedLines)
            return liveTail
        }
        if !lastLiveTailLines.isEmpty && lastLiveTailLines != liveLines {
            let tailOverlap = Self.suffixPrefixOverlap(lastLiveTailLines, liveLines)
            if tailOverlap > 0 && tailOverlap < lastLiveTailLines.count {
                let rolledOff = Array(lastLiveTailLines[0..<(lastLiveTailLines.count - tailOverlap)])
                let existingOverlap = Self.suffixPrefixOverlap(prependedLines, rolledOff)
                let uniqueRolled = existingOverlap > 0 ? Array(rolledOff.dropFirst(existingOverlap)) : rolledOff
                prependedLines.append(contentsOf: uniqueRolled)
            }
        }
        let overlap = Self.suffixPrefixOverlap(prependedLines, liveLines)
        if overlap > 0 {
            prependedLines.removeLast(overlap)
        }
        let combined = prependedLines + liveLines
        if let totalLines {
            self.totalLines = max(totalLines, combined.count)
        } else {
            self.totalLines = max(self.totalLines, combined.count)
        }
        self.omittedLines = max(0, self.totalLines - combined.count)
        self.hasMoreHistory = self.hasMoreHistory && self.omittedLines > 0
        return combined.joined(separator: "\n")
    }

    public mutating func prependOlder(
        output: String,
        liveTail: String,
        hasMore: Bool,
        omittedLines: Int,
        totalLines: Int
    ) -> String {
        let olderLines = Self.splitLines(output)
        let liveLines = Self.splitLines(liveTail)
        lastLiveTailLines = liveLines
        liveTailLineCount = liveLines.count
        let currentHead = prependedLines + liveLines
        if !olderLines.isEmpty {
            let overlap = Self.suffixPrefixOverlap(olderLines, currentHead)
            let uniqueOlder = overlap > 0 ? Array(olderLines.dropLast(overlap)) : olderLines
            if !uniqueOlder.isEmpty {
                prependedLines.insert(contentsOf: uniqueOlder, at: 0)
            }
        }
        let combined = prependedLines + liveLines
        self.totalLines = max(totalLines, combined.count)
        self.omittedLines = max(0, omittedLines)
        self.hasMoreHistory = hasMore && self.omittedLines > 0
        return combined.joined(separator: "\n")
    }

    private static func splitLines(_ text: String) -> [String] {
        guard !text.isEmpty else { return [] }
        return text.components(separatedBy: "\n")
    }

    private static func suffixPrefixOverlap(_ lhs: [String], _ rhs: [String]) -> Int {
        let limit = min(lhs.count, rhs.count, 128)
        guard limit > 0 else { return 0 }
        for k in stride(from: limit, through: 1, by: -1) {
            if lhs[(lhs.count - k)..<lhs.count].elementsEqual(rhs[0..<k]) {
                return k
            }
        }
        return 0
    }
}
