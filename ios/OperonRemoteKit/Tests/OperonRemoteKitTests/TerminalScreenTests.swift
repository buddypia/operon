import Foundation
import XCTest

@testable import OperonRemoteKit

final class TerminalScreenTests: XCTestCase {
    private func lines(_ numbers: ClosedRange<Int>) -> [String] {
        numbers.map { "line \($0)" }
    }

    /// A frame as the host sends it: the last lines of the pane, with an input
    /// box below them whose first line changes every time.
    private func show(
        _ numbers: ClosedRange<Int>, tick: Int, in screen: inout TerminalScreen, hasMore: Bool = true
    ) {
        screen.showLive(
            (lines(numbers) + ["working \(tick)s", "> "]).joined(separator: "\n"),
            hasMoreHistory: hasMore,
            omittedLines: numbers.lowerBound - 1
        )
    }

    private func text(_ screen: TerminalScreen) -> [String] {
        screen.frame.rows.map(\.text)
    }

    func testOlderPageJoinsTheLiveTailWithoutRepeatingLines() {
        var screen = TerminalScreen()
        screen.showLive("L3\nL4\nL5", hasMoreHistory: true, omittedLines: 2)
        XCTAssertEqual(text(screen), ["L3", "L4", "L5"])
        XCTAssertEqual(screen.heldLineCount, 3)
        XCTAssertTrue(screen.hasMoreHistory)

        screen.prependOlder("L1\nL2\nL3", hasMore: false, omittedLines: 0)
        XCTAssertEqual(screen.frame.plainText, "L1\nL2\nL3\nL4\nL5")
        XCTAssertFalse(screen.hasMoreHistory)
        XCTAssertEqual(screen.omittedLines, 0)
        XCTAssertEqual(screen.heldLineCount, 5)

        screen.showLive("L4\nL5\nL6", hasMoreHistory: true, omittedLines: 3)
        XCTAssertEqual(screen.frame.plainText, "L1\nL2\nL3\nL4\nL5\nL6")
        XCTAssertFalse(screen.hasMoreHistory)
    }

    /// The last lines of an agent's pane change in every frame, so the end of
    /// one frame is never the start of the next.
    func testLinesThatScrollOutStayAboveTheLiveTail() {
        var screen = TerminalScreen()
        show(101...140, tick: 1, in: &screen)
        show(104...143, tick: 2, in: &screen)
        XCTAssertEqual(text(screen), lines(101...143) + ["working 2s", "> "])
        XCTAssertEqual(screen.heldLineCount, 45)
        XCTAssertEqual(screen.omittedLines, 100)

        screen.prependOlder(lines(61...100).joined(separator: "\n"), hasMore: true, omittedLines: 60)
        show(109...148, tick: 3, in: &screen)
        XCTAssertEqual(text(screen), lines(61...148) + ["working 3s", "> "])
        XCTAssertEqual(screen.omittedLines, 60)
        XCTAssertTrue(screen.hasMoreHistory)

        // A frame that reaches further up again repeats nothing.
        show(99...148, tick: 4, in: &screen)
        XCTAssertEqual(text(screen), lines(61...148) + ["working 4s", "> "])
    }

    func testScrollingOnlyChangesTheEndOfTheText() {
        var screen = TerminalScreen()
        show(101...140, tick: 1, in: &screen)
        let before = screen.frame
        show(104...143, tick: 2, in: &screen)
        let patches = screen.frame.patches(from: before)
        XCTAssertEqual(patches.count, 1)
        XCTAssertEqual(patches.first?.range.location, before.length - "\nworking 1s\n> ".count + 1)
        XCTAssertTrue(zip(before.rows, screen.frame.rows).prefix(40).allSatisfy { $0 === $1 })

        // The same picture again is the same frame.
        let shown = screen.frame
        show(104...143, tick: 2, in: &screen)
        XCTAssertEqual(screen.frame, shown)
    }

    func testClearedPaneShowsNothingAboveIt() {
        var screen = TerminalScreen()
        show(101...140, tick: 1, in: &screen)
        screen.prependOlder(lines(61...100).joined(separator: "\n"), hasMore: true, omittedLines: 60)
        screen.showLive("$ ", hasMoreHistory: false, omittedLines: 0)
        XCTAssertEqual(text(screen), ["$ "])
        XCTAssertFalse(screen.hasMoreHistory)
        XCTAssertEqual(screen.heldLineCount, 1)
    }

    func testOutputDrawnAnewReplacesScrolledLinesButNotLoadedPages() {
        var screen = TerminalScreen()
        show(101...140, tick: 1, in: &screen)
        show(104...143, tick: 2, in: &screen)
        show(501...540, tick: 3, in: &screen)
        XCTAssertEqual(text(screen), lines(501...540) + ["working 3s", "> "])

        screen.prependOlder(lines(461...500).joined(separator: "\n"), hasMore: true, omittedLines: 460)
        show(901...940, tick: 4, in: &screen)
        XCTAssertEqual(text(screen), lines(461...500) + lines(901...940) + ["working 4s", "> "])
    }

    func testOldestScrolledLinesGoOnceThereAreTooMany() {
        var screen = TerminalScreen()
        var last = 200
        show(101...last, tick: 0, in: &screen)
        var mostHeld = 0
        for tick in 1...90 {
            last += 50
            show((last - 99)...last, tick: tick, in: &screen)
            mostHeld = max(mostHeld, screen.heldLineCount)
            XCTAssertEqual(screen.omittedLines + screen.heldLineCount, last + 2)
            XCTAssertEqual(text(screen).suffix(3), ["line \(last)", "working \(tick)s", "> "])
        }
        XCTAssertLessThanOrEqual(mostHeld, TerminalScreen.maxScrolledLines + 102)
        XCTAssertLessThan(screen.heldLineCount, last - 100)
        XCTAssertTrue(screen.hasMoreHistory)
    }

    func testFullScreenProgramHasNoScrollback() {
        var screen = TerminalScreen()
        show(101...140, tick: 1, in: &screen)
        show(104...143, tick: 2, in: &screen)
        screen.showAlternate("vim\n~\n")
        XCTAssertEqual(text(screen), ["vim", "~"])
        XCTAssertTrue(screen.isAlternate)
        XCTAssertEqual(screen.heldLineCount, 0)
        XCTAssertFalse(screen.hasMoreHistory)

        show(104...143, tick: 3, in: &screen)
        XCTAssertEqual(text(screen), lines(104...143) + ["working 3s", "> "])
        XCTAssertFalse(screen.isAlternate)
    }

    /// A colour left on at the end of a line goes on below it, across the
    /// boundary between what scrolled out and what is live.
    func testTrailingBlankLinesAreNotShown() {
        func shown(_ capture: String) -> TerminalFrame {
            var screen = TerminalScreen()
            screen.showLive(capture, hasMoreHistory: false, omittedLines: 0)
            return screen.frame
        }
        // Fresh terminal: 1 prompt line + 50 trailing blank lines.
        XCTAssertEqual(shown("user@mac ~ % \n" + String(repeating: "\n", count: 50)).plainText, "user@mac ~ % ")
        // Fresh agy: 9 lines + 45 blank lines, keeping middle blank lines.
        XCTAssertEqual(
            shown("Antigravity CLI\n\n> \n? for shortcuts\n" + String(repeating: "   \n", count: 45)).plainText,
            "Antigravity CLI\n\n> \n? for shortcuts"
        )
        XCTAssertTrue(shown(String(repeating: " \n", count: 10)).rows.isEmpty)
        // Trailing line with background colour is kept.
        XCTAssertEqual(shown("prompt\n\u{1B}[44m   \u{1B}[0m\n\n").rows.count, 2)
    }

    func testStyleCarriesOnFromTheLinesAbove() {
        var screen = TerminalScreen()
        let block = (1...40).map { "row \($0)" }
        let all = ["plain", "\u{1B}[31mred from here"] + block
        screen.showLive(all.joined(separator: "\n"), hasMoreHistory: true, omittedLines: 5)
        screen.showLive((all.dropFirst(4) + ["new"]).joined(separator: "\n"), hasMoreHistory: true, omittedLines: 9)
        XCTAssertEqual(screen.frame.rows.count, 43)
        let red = screen.frame.rows[1].spans.first?.style
        XCTAssertNotEqual(red, TerminalStyle())
        XCTAssertEqual(screen.frame.rows.last?.spans.first?.style, red)
    }

    /// Whatever the frames are, what is drawn step by step is what drawing the
    /// last one alone would give.
    func testPatchesLeaveTheTextOfTheNewFrame() {
        var random = SeededGenerator(state: 464)
        let words = ["", "", "a", "b", "日本", "\u{1B}[1mbold", "\u{1B}[0mend", "long line with words", "x", "👍🏽"]
        for _ in 0..<300 {
            var screen = TerminalScreen()
            var pane = (0..<Int.random(in: 0...30, using: &random)).map { _ in words.randomElement(using: &random)! }
            let drawn = NSMutableString()
            var shown = TerminalFrame.empty
            for _ in 0..<12 {
                switch Int.random(in: 0..<5, using: &random) {
                case 0: pane.append(contentsOf: (0..<3).map { _ in words.randomElement(using: &random)! })
                case 1 where !pane.isEmpty: pane[Int.random(in: 0..<pane.count, using: &random)] = "changed"
                case 2 where !pane.isEmpty: pane.remove(at: Int.random(in: 0..<pane.count, using: &random))
                case 3: pane.insert("between", at: Int.random(in: 0...pane.count, using: &random))
                default: pane.append("tick")
                }
                let cut = Int.random(in: 0...max(0, pane.count / 3), using: &random)
                screen.showLive(
                    pane.dropFirst(cut).joined(separator: "\n"), hasMoreHistory: cut > 0, omittedLines: cut
                )
                if Int.random(in: 0..<4, using: &random) == 0 {
                    screen.prependOlder(pane.prefix(cut).joined(separator: "\n"), hasMore: false, omittedLines: 0)
                }
                // The view skips frames while a finger is on it.
                guard Bool.random(using: &random) else { continue }
                for patch in screen.frame.patches(from: shown) {
                    let rows = screen.frame.rows[patch.rows].map(\.text).joined(separator: "\n")
                    drawn.replaceCharacters(
                        in: patch.range,
                        with: (patch.newlineBefore ? "\n" : "") + rows + (patch.newlineAfter ? "\n" : "")
                    )
                }
                shown = screen.frame
                XCTAssertEqual(drawn as String, shown.plainText)
                XCTAssertEqual(drawn.length, shown.length)
                let raw = shown.rows.map { String(decoding: $0.raw, as: UTF8.self) }.joined(separator: "\n")
                if shown.rows.first?.startStyle == TerminalStyle() {
                    XCTAssertEqual(shown.rows.map(\.spans), raw.isEmpty ? [] : TerminalText.lines(raw))
                }
            }
        }
    }

    func testReaderOnlyTakesFramesOfTheSessionItFollows() {
        let reader = TerminalScreenReader()
        func read(_ id: String) -> TerminalScreenUpdate? {
            reader.read(sessionId: id, output: "hi", alternateScreen: false, hasMoreHistory: false, omittedLines: 0)
        }
        XCTAssertNil(read("a"))
        reader.follow("A")
        let first = read("a")
        XCTAssertEqual(first?.frame.plainText, "hi")
        XCTAssertNil(read("b"))
        XCTAssertTrue(first.map(reader.isCurrent) ?? false)
        // Asked for again after a reconnect: what is on its way still counts.
        reader.follow("A")
        XCTAssertTrue(first.map(reader.isCurrent) ?? false)

        reader.follow("b")
        XCTAssertFalse(first.map(reader.isCurrent) ?? true)
        let second = read("b")
        reader.reset()
        XCTAssertFalse(second.map(reader.isCurrent) ?? true)
        reader.follow(nil)
        XCTAssertNil(read("b"))
    }
}

struct SeededGenerator: RandomNumberGenerator {
    var state: UInt64

    mutating func next() -> UInt64 {
        state &+= 0x9E37_79B9_7F4A_7C15
        var mixed = state
        mixed = (mixed ^ (mixed >> 30)) &* 0xBF58_476D_1CE4_E5B9
        mixed = (mixed ^ (mixed >> 27)) &* 0x94D0_49BB_1331_11EB
        return mixed ^ (mixed >> 31)
    }
}
