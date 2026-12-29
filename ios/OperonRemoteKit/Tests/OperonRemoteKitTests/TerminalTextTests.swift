import XCTest
@testable import OperonRemoteKit

final class TerminalTextTests: XCTestCase {
    func testColoursAndHighlightedRowsSurviveTheCapture() {
        let capture = "plain \u{1B}[1;32mgreen\u{1B}[0m\n\u{1B}[7m❯ 1. Yes\u{1B}[27m\n\u{1B}[38;5;208mx\u{1B}[38;2;1;2;3my\u{1B}[39m"
        let lines = TerminalText.lines(capture)
        XCTAssertEqual(lines.count, 3)
        XCTAssertEqual(lines[0].map(\.text), ["plain ", "green"])
        XCTAssertEqual(lines[0][1].style.foreground, .indexed(2))
        XCTAssertTrue(lines[0][1].style.bold)
        XCTAssertTrue(lines[1][0].style.inverse)
        XCTAssertEqual(lines[1][0].text, "❯ 1. Yes")
        XCTAssertEqual(lines[2][0].style.foreground, .indexed(208))
        XCTAssertEqual(lines[2][1].style.foreground, .rgb(1, 2, 3))
    }

    func testOtherEscapesAreDroppedAndBlankLinesKept() {
        let capture = "\u{1B}]0;title\u{07}a\u{1B}[2Kb\r\n\nc\u{1B}[?25h"
        XCTAssertEqual(TerminalText.plain(capture), "ab\n\nc")
    }

    func testWidestLineCountsWideGlyphsAsWider() {
        // Seven kana draw wider than ten ASCII cells; two spans add up.
        let lines = TerminalText.lines("0123456789\nあいうえおかき\n\u{1B}[1mab\u{1B}[0mcd\n")
        XCTAssertEqual(TerminalText.widestLine(lines).map(\.text), ["あいうえおかき"])
        XCTAssertEqual(TerminalText.widestLine(TerminalText.lines("ab\n\u{1B}[1mabc\u{1B}[0mdef")).map(\.text), ["abc", "def"])
        XCTAssertEqual(TerminalText.widestLine([]), [])
        XCTAssertEqual(TerminalText.widestLine([[], []]), [])
    }

    func testKeysWriteWhatATerminalWould() {
        XCTAssertEqual(TerminalKeys.modified("c", ctrl: true, alt: false), "\u{03}")
        XCTAssertEqual(TerminalKeys.modified("D", ctrl: true, alt: false), "\u{04}")
        XCTAssertEqual(TerminalKeys.modified("[", ctrl: true, alt: false), "\u{1B}")
        XCTAssertEqual(TerminalKeys.modified("b", ctrl: false, alt: true), "\u{1B}b")
        XCTAssertEqual(TerminalKeys.modified(TerminalKeys.right, ctrl: true, alt: false), "\u{1B}[1;5C")
        XCTAssertEqual(TerminalKeys.modified(TerminalKeys.space, ctrl: true, alt: false), "\u{0}")
        XCTAssertEqual(TerminalKeys.modified("あ", ctrl: true, alt: false), "あ")
        XCTAssertEqual(TerminalKeys.modified("x", ctrl: false, alt: false), "x")
        XCTAssertEqual(TerminalKeys.space, " ")
        XCTAssertEqual(TerminalKeys.shiftEnter, "\u{1B}[13;2u")
        XCTAssertEqual(TerminalKeys.ctrlO, "\u{0F}")
        XCTAssertEqual(TerminalKeys.ctrlT, "\u{14}")
        XCTAssertEqual(TerminalKeys.ctrlL, "\u{0C}")
        XCTAssertEqual(TerminalKeys.ctrlU, "\u{15}")
        XCTAssertEqual(TerminalKeys.ctrlB, "\u{02}")
        XCTAssertEqual(TerminalKeys.ctrlG, "\u{07}")
        XCTAssertEqual(TerminalKeys.ctrlX, "\u{18}")
        XCTAssertEqual(TerminalKeys.ctrlZ, "\u{1A}")
    }

    func testSpaceApprovalActionRoundTrips() throws {
        let cmd = RemoteCommand.sendApproval(requestId: "r-space", sessionId: "s1", action: .space)
        let encoded = try JSONEncoder().encode(cmd)
        let json = try JSONSerialization.jsonObject(with: encoded) as? [String: Any]
        XCTAssertEqual(json?["action"] as? String, "space")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: encoded), cmd)
    }

    func testPasteAndCopyCarryPlainText() {
        XCTAssertEqual(TerminalKeys.pasted("ls -la\r\ncd ..\npwd"), "ls -la\rcd ..\rpwd")
        XCTAssertEqual(TerminalKeys.pasted("日本語"), "日本語")
        let lines = TerminalText.lines("\u{1B}[31mred\u{1B}[0m plain\nnext")
        XCTAssertEqual(TerminalText.plain(lines), "red plain\nnext")
    }

    func testWorkspaceMessagesMatchTheHost() throws {
        let command = RemoteCommand.createSession(requestId: "r1", projectId: "abc", agent: "claude")
        let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(command)) as? [String: Any]
        XCTAssertEqual(json?["type"] as? String, "create_session")
        XCTAssertEqual(json?["project_id"] as? String, "abc")
        XCTAssertNil(json?["model"])
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(command)), command)

        let withModel = RemoteCommand.createSession(requestId: "r1m", projectId: "abc", agent: "codex", model: "gpt-6.2-sol")
        let withModelJson = try JSONSerialization.jsonObject(with: JSONEncoder().encode(withModel)) as? [String: Any]
        XCTAssertEqual(withModelJson?["model"] as? String, "gpt-6.2-sol")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(withModel)), withModel)

        let add = RemoteCommand.addProject(requestId: "r2", path: "~/dev/x", groupId: nil)
        let addJson = try JSONSerialization.jsonObject(with: JSONEncoder().encode(add)) as? [String: Any]
        XCTAssertNil(addJson?["group_id"])

        let snapshot = """
        {"type":"snapshot","permission_mode":"full_control","projects":[{"id":"p1","name":"P","unsorted":true}],"sessions":[],
         "groups":[{"id":"g1","name":"Work","projects":["p1"]}],"launch_choices":["terminal","claude"],
         "launch_models":{"claude":[{"id":"opus","label":"Opus"}]}}
        """
        let event = try JSONDecoder().decode(RemoteEvent.self, from: Data(snapshot.utf8))
        guard case .snapshot(_, _, let projects, _, let groups, let choices, let launchModels, _) = event else {
            return XCTFail("not a snapshot")
        }
        XCTAssertTrue(projects[0].unsorted)
        XCTAssertEqual(groups, [RemoteGroupEntry(id: "g1", name: "Work", projects: ["p1"])])
        XCTAssertEqual(choices, ["terminal", "claude"])
        XCTAssertEqual(launchModels, ["claude": [RemoteModelOption(id: "opus", label: "Opus")]])

        let old = #"{"type":"snapshot","permission_mode":"read_only","projects":[{"id":"p","name":"n"}],"sessions":[]}"#
        guard case .snapshot(_, _, let oldProjects, _, let oldGroups, _, let oldModels, _) = try JSONDecoder().decode(RemoteEvent.self, from: Data(old.utf8)) else {
            return XCTFail("not a snapshot")
        }
        XCTAssertFalse(oldProjects[0].unsorted)
        XCTAssertTrue(oldGroups.isEmpty)
        XCTAssertTrue(oldModels.isEmpty)

        let result = #"{"type":"command_result","request_id":"r1","ok":true,"created_id":"s9"}"#
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteEvent.self, from: Data(result.utf8)),
            .commandResult(requestId: "r1", ok: true, code: nil, message: nil, createdId: "s9")
        )
    }

    func testAgentDigestWaitingInboxAndLifecycleCommandsRoundTrip() throws {
        let stop = RemoteCommand.stopSession(requestId: "r10", sessionId: "s1")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(stop)), stop)

        let restart = RemoteCommand.restartSession(requestId: "r11", sessionId: "s1")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(restart)), restart)

        let inboxCmd = RemoteCommand.getWaitingInbox(requestId: "r12")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(inboxCmd)), inboxCmd)

        let approveDigit = RemoteCommand.sendApproval(requestId: "r13", sessionId: "s1", action: .digit2)
        let approveJson = try JSONSerialization.jsonObject(with: JSONEncoder().encode(approveDigit)) as? [String: Any]
        XCTAssertEqual(approveJson?["action"] as? String, "digit_2")
        XCTAssertEqual(try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(approveDigit)), approveDigit)

        let frameJson = """
        {
          "type": "terminal_frame",
          "session_id": "s1",
          "fingerprint": 42,
          "output": "hello",
          "digest": {
            "messages": [{"role": "user", "text": "run tests"}],
            "pending_prompt": {
              "title": "Do you want to proceed?",
              "detail": "cargo test",
              "options": [{"index": 1, "label": "Yes", "selected": true, "action": "digit_1"}]
            },
            "waiting_summary": "Do you want to proceed? — cargo test"
          }
        }
        """
        guard case .terminalFrame(let sid, let fp, let output, _, let digest, let altScreen, _, _, _) = try JSONDecoder().decode(RemoteEvent.self, from: Data(frameJson.utf8)) else {
            return XCTFail("not a terminal frame")
        }
        XCTAssertEqual(sid, "s1")
        XCTAssertEqual(fp, 42)
        XCTAssertEqual(output, "hello")
        XCTAssertFalse(altScreen)
        XCTAssertEqual(digest?.messages.count, 1)
        XCTAssertEqual(digest?.pendingPrompt?.options.first?.approvalAction, .digit1)

        let inboxJson = """
        {
          "type": "waiting_inbox",
          "request_id": "r12",
          "items": [{
            "session_id": "s1",
            "project_id": "p1",
            "project_name": "Operon",
            "session_name": "claude-1",
            "agent": "claude",
            "state": "waiting",
            "summary": "Allow Bash?"
          }]
        }
        """
        guard case .waitingInbox(let reqId, let items) = try JSONDecoder().decode(RemoteEvent.self, from: Data(inboxJson.utf8)) else {
            return XCTFail("not a waiting inbox")
        }
        XCTAssertEqual(reqId, "r12")
        XCTAssertEqual(items.count, 1)
        XCTAssertEqual(items[0].projectName, "Operon")
    }

    func testTrimTrailingBlankLinesHandlesNewSessionsAndStyledSpaces() {
        // Fresh terminal: 1 prompt line + 50 trailing blank lines.
        let freshTerminal = "user@mac ~ % \n" + String(repeating: "\n", count: 50)
        let trimmedTerminal = TerminalText.trimTrailingBlankLines(TerminalText.lines(freshTerminal))
        XCTAssertEqual(TerminalText.plain(trimmedTerminal), "user@mac ~ % ")

        // Fresh agy: 9 lines + 45 blank lines, keeping middle blank lines.
        let freshAgy = "Antigravity CLI\n\n> \n? for shortcuts\n" + String(repeating: "   \n", count: 45)
        let trimmedAgy = TerminalText.trimTrailingBlankLines(TerminalText.lines(freshAgy))
        XCTAssertEqual(TerminalText.plain(trimmedAgy), "Antigravity CLI\n\n> \n? for shortcuts")

        // All blank -> empty.
        let allBlank = String(repeating: " \n", count: 10)
        XCTAssertEqual(TerminalText.trimTrailingBlankLines(TerminalText.lines(allBlank)), [])

        // Trailing line with background colour is kept.
        let styled = TerminalText.lines("prompt\n\u{1B}[44m   \u{1B}[0m\n\n")
        let trimmedStyled = TerminalText.trimTrailingBlankLines(styled)
        XCTAssertEqual(trimmedStyled.count, 2)
    }

    func testScrollTerminalCommandAndAlternateScreenFrameRoundTrip() throws {
        let cmd = RemoteCommand.scrollTerminal(requestId: "r20", sessionId: "S1", lines: 5)
        let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(cmd)) as? [String: Any]
        XCTAssertEqual(json?["type"] as? String, "scroll_terminal")
        XCTAssertEqual(json?["session_id"] as? String, "s1")
        XCTAssertEqual(json?["lines"] as? Int, 5)
        let decoded = try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(cmd))
        XCTAssertEqual(
            decoded,
            .scrollTerminal(requestId: "r20", sessionId: "s1", lines: 5)
        )

        let altJson = """
        {"type":"terminal_frame","session_id":"s1","fingerprint":7,"output":"hi","alternate_screen":true}
        """
        guard case .terminalFrame(_, _, _, _, _, let altOn, _, _, _) = try JSONDecoder().decode(RemoteEvent.self, from: Data(altJson.utf8)) else {
            return XCTFail("not a terminal frame")
        }
        XCTAssertTrue(altOn)

        let legacyJson = """
        {"type":"terminal_frame","session_id":"s1","fingerprint":7,"output":"hi"}
        """
        guard case .terminalFrame(_, _, _, _, _, let altOff, _, _, _) = try JSONDecoder().decode(RemoteEvent.self, from: Data(legacyJson.utf8)) else {
            return XCTFail("not a terminal frame")
        }
        XCTAssertFalse(altOff)
    }

    func testGetTerminalHistoryAndRefreshModelsRoundTrip() throws {
        let history = RemoteCommand.getTerminalHistory(requestId: "h1", sessionId: "S1", beforeLine: 250)
        let historyJson = try JSONSerialization.jsonObject(with: JSONEncoder().encode(history)) as? [String: Any]
        XCTAssertEqual(historyJson?["type"] as? String, "get_terminal_history")
        XCTAssertEqual(historyJson?["session_id"] as? String, "s1")
        XCTAssertEqual(historyJson?["before_line"] as? Int, 250)
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(history)),
            .getTerminalHistory(requestId: "h1", sessionId: "s1", beforeLine: 250)
        )

        let refresh = RemoteCommand.refreshModels(requestId: "m1")
        let refreshJson = try JSONSerialization.jsonObject(with: JSONEncoder().encode(refresh)) as? [String: Any]
        XCTAssertEqual(refreshJson?["type"] as? String, "refresh_models")
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: JSONEncoder().encode(refresh)),
            refresh
        )
    }

    func testTerminalFrameHistoryMetadataAndTerminalHistoryEvent() throws {
        let frameJson = """
        {"type":"terminal_frame","session_id":"s1","fingerprint":9,"output":"tail","has_more_history":true,"omitted_lines":42,"total_lines":100}
        """
        guard case .terminalFrame(_, _, _, _, _, _, let hasMore, let omitted, let total) =
            try JSONDecoder().decode(RemoteEvent.self, from: Data(frameJson.utf8)) else {
            return XCTFail("not a terminal frame")
        }
        XCTAssertTrue(hasMore)
        XCTAssertEqual(omitted, 42)
        XCTAssertEqual(total, 100)

        let historyEvent = RemoteEvent.terminalHistory(
            requestId: "h1",
            sessionId: "s1",
            output: "line-1\nline-2",
            hasMore: true,
            omittedLines: 10,
            totalLines: 100
        )
        let decoded = try JSONDecoder().decode(RemoteEvent.self, from: JSONEncoder().encode(historyEvent))
        XCTAssertEqual(decoded, historyEvent)
    }

    func testRemoteModelOptionExtendedFieldsAndBackwardCompat() throws {
        let fullJson = #"{"id":"claude-sonnet-4-6","label":"Sonnet 4.6","detail":"Balanced","group":"latest","cli_default":true}"#
        let full = try JSONDecoder().decode(RemoteModelOption.self, from: Data(fullJson.utf8))
        XCTAssertEqual(full.id, "claude-sonnet-4-6")
        XCTAssertEqual(full.label, "Sonnet 4.6")
        XCTAssertEqual(full.detail, "Balanced")
        XCTAssertEqual(full.group, "latest")
        XCTAssertTrue(full.cliDefault)

        let legacyJson = #"{"id":"gpt-5","label":"GPT-5"}"#
        let legacy = try JSONDecoder().decode(RemoteModelOption.self, from: Data(legacyJson.utf8))
        XCTAssertNil(legacy.detail)
        XCTAssertNil(legacy.group)
        XCTAssertFalse(legacy.cliDefault)
    }

    func testTwoFingerScrollAccumulator() {
        var acc = TwoFingerScrollAccumulator(deadzone: 6, pointsPerNotch: 8, maxNotchesPerBurst: 15, cooldown: 0.07)
        let t0 = Date(timeIntervalSince1970: 2_000)
        // Below deadzone -> nil.
        XCTAssertNil(acc.consume(deltaY: 4, now: t0))
        // Crosses deadzone (4 + 12 = 16 -> 2 notches up toward older output).
        XCTAssertEqual(acc.consume(deltaY: 12, now: t0.addingTimeInterval(0.01)), 2)
        // Within cooldown -> nil.
        XCTAssertNil(acc.consume(deltaY: 20, now: t0.addingTimeInterval(0.03)))
        // After cooldown -> clamped burst upward.
        XCTAssertEqual(acc.consume(deltaY: 200, now: t0.addingTimeInterval(0.1)), 15)
        // Dragging up emits negative notches (down toward newer output).
        acc.reset()
        XCTAssertEqual(acc.consume(deltaY: -24, now: t0.addingTimeInterval(0.2)), -3)
    }

    func testTerminalHistoryBufferPrependAndMerge() {
        var buffer = TerminalHistoryBuffer()
        let live1 = buffer.mergeLiveTail("L3\nL4\nL5", hasMoreHistory: true, omittedLines: 2, totalLines: 5)
        XCTAssertEqual(live1, "L3\nL4\nL5")
        XCTAssertEqual(buffer.heldLineCount, 3)

        let merged = buffer.prependOlder(
            output: "L1\nL2\nL3",
            liveTail: "L3\nL4\nL5",
            hasMore: false,
            omittedLines: 0,
            totalLines: 5
        )
        XCTAssertEqual(merged, "L1\nL2\nL3\nL4\nL5")
        XCTAssertFalse(buffer.hasMoreHistory)
        XCTAssertEqual(buffer.omittedLines, 0)
        XCTAssertEqual(buffer.heldLineCount, 5)

        // New line appended on live tail merges cleanly with no duplicate overlap.
        let updated = buffer.mergeLiveTail("L4\nL5\nL6", hasMoreHistory: true, omittedLines: 1, totalLines: 6)
        XCTAssertEqual(updated, "L1\nL2\nL3\nL4\nL5\nL6")
        XCTAssertFalse(buffer.hasMoreHistory)
    }

    func testTerminalScrollTrackerFollowAndAlternateScreenOverscroll() {
        var tracker = TerminalScrollTracker()
        let t0 = Date(timeIntervalSince1970: 1_000)

        // Initial layout at bottom of tall content.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -400, bottomMaxY: 592, viewportHeight: 600,
                alternateScreen: false, isFollowing: true, now: t0
            ),
            .none
        )

        // Content grows while following -> must NOT pause follow.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -440, bottomMaxY: 592, viewportHeight: 600,
                alternateScreen: false, isFollowing: true, now: t0.addingTimeInterval(0.1)
            ),
            .none
        )

        // User scrolls up with stable content height -> pause follow.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -300, bottomMaxY: 732, viewportHeight: 600,
                alternateScreen: false, isFollowing: true, now: t0.addingTimeInterval(0.2)
            ),
            .pauseFollow
        )

        // Normal screen pull past top never sends remoteScroll.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: 60, bottomMaxY: 1092, viewportHeight: 600,
                alternateScreen: false, isFollowing: false, now: t0.addingTimeInterval(0.5)
            ),
            .none
        )

        // User scrolls back down to bottom on normal screen -> resume follow.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -440, bottomMaxY: 592, viewportHeight: 600,
                alternateScreen: false, isFollowing: false, now: t0.addingTimeInterval(0.8)
            ),
            .resumeFollow
        )

        // Alternate screen: scrolling back down does not prematurely resume follow.
        tracker.reset()
        _ = tracker.evaluate(
            topMinY: -100, bottomMaxY: 700, viewportHeight: 600,
            alternateScreen: true, isFollowing: false, now: t0
        )
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -200, bottomMaxY: 600, viewportHeight: 600,
                alternateScreen: true, isFollowing: false, now: t0.addingTimeInterval(0.1)
            ),
            .none
        )

        // Alternate screen pull down past top sends +5 and respects cooldown.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: 40, bottomMaxY: 840, viewportHeight: 600,
                alternateScreen: true, isFollowing: false, now: t0.addingTimeInterval(0.5)
            ),
            .remoteScroll(5)
        )
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: 44, bottomMaxY: 844, viewportHeight: 600,
                alternateScreen: true, isFollowing: false, now: t0.addingTimeInterval(0.55)
            ),
            .none
        )
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: 44, bottomMaxY: 844, viewportHeight: 600,
                alternateScreen: true, isFollowing: false, now: t0.addingTimeInterval(0.7)
            ),
            .remoteScroll(5)
        )

        // Tall alternate screen pull up past bottom sends -5.
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -240, bottomMaxY: 560, viewportHeight: 600,
                alternateScreen: true, isFollowing: false, now: t0.addingTimeInterval(1.0)
            ),
            .remoteScroll(-5)
        )

        // Short alternate screen fitting viewport pull up past bottom sends -5.
        tracker.reset()
        XCTAssertEqual(
            tracker.evaluate(
                topMinY: -30, bottomMaxY: 170, viewportHeight: 600,
                alternateScreen: true, isFollowing: true, now: t0
            ),
            .remoteScroll(-5)
        )
    }

    func testPasteChunksNormalizeLineBreaksAndRespectUtf8Ceiling() {
        XCTAssertEqual(TerminalKeys.pasteChunks(""), [])
        XCTAssertEqual(TerminalKeys.pasteChunks("a\r\nb\rc\nd"), ["a\nb\nc\nd"])
        let japanese = String(repeating: "あいう", count: 10) // 90 UTF-8 bytes
        let chunks = TerminalKeys.pasteChunks(japanese, maxBytes: 20)
        XCTAssertTrue(chunks.count > 1)
        XCTAssertEqual(chunks.joined(), japanese)
        XCTAssertTrue(chunks.allSatisfy { $0.utf8.count <= 20 })
        let korean = String(repeating: "한글", count: 5) // 30 UTF-8 bytes
        let koChunks = TerminalKeys.pasteChunks(korean, maxBytes: 12)
        XCTAssertEqual(koChunks.joined(), korean)
        XCTAssertTrue(koChunks.allSatisfy { $0.utf8.count <= 12 })
    }

    func testSendRawInputPasteFlagIsOptionalAndBackwardCompatible() throws {
        let pasteCmd = RemoteCommand.sendRawInput(requestId: "p1", sessionId: "S1", data: "a\nb", paste: true)
        let pasteData = try JSONEncoder().encode(pasteCmd)
        let pasteJson = try JSONSerialization.jsonObject(with: pasteData) as? [String: Any]
        XCTAssertEqual(pasteJson?["paste"] as? Bool, true)
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: pasteData),
            .sendRawInput(requestId: "p1", sessionId: "s1", data: "a\nb", paste: true)
        )

        let rawCmd = RemoteCommand.sendRawInput(requestId: "p2", sessionId: "s1", data: "ls\r")
        let rawData = try JSONEncoder().encode(rawCmd)
        let rawJson = try JSONSerialization.jsonObject(with: rawData) as? [String: Any]
        XCTAssertNil(rawJson?["paste"])

        let legacyJson = #"{"type":"send_raw_input","request_id":"p3","session_id":"s1","data":"ok"}"#
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: Data(legacyJson.utf8)),
            .sendRawInput(requestId: "p3", sessionId: "s1", data: "ok", paste: false)
        )
    }

    func testSelectionUpdateGateFreezesUpdatesUntilSelectionEnds() {
        var gate = SelectionUpdateGate(initial: "v1")
        XCTAssertNil(gate.receive("v1"))
        XCTAssertEqual(gate.receive("v2"), "v2")
        XCTAssertEqual(gate.displayed, "v2")

        XCTAssertNil(gate.setSelecting(true))
        XCTAssertNil(gate.receive("v3"))
        XCTAssertNil(gate.receive("v4"))
        XCTAssertEqual(gate.displayed, "v2")

        XCTAssertEqual(gate.setSelecting(false), "v4")
        XCTAssertEqual(gate.displayed, "v4")
        XCTAssertNil(gate.setSelecting(false))

        XCTAssertNil(gate.setSelecting(true))
        XCTAssertNil(gate.receive("v4"))
        XCTAssertNil(gate.setSelecting(false))

        XCTAssertNil(gate.setSelecting(true))
        XCTAssertNil(gate.receive("v5"))
        gate.reset(to: "other")
        XCTAssertEqual(gate.displayed, "other")
        XCTAssertFalse(gate.isSelecting)
        XCTAssertNil(gate.setSelecting(false))
    }

    func testTerminalScrollOffsetPreservesAndClampsHorizontalPosition() {
        // Live frame with followBottom keeps horizontal pan while snapping y to bottom.
        let followed = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: 260, y: 0),
            contentWidth: 900,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            insetLeft: 0,
            insetRight: 0,
            insetTop: 0,
            insetBottom: 20,
            wrapLines: false,
            followBottom: true
        )
        XCTAssertEqual(followed, TerminalScrollOffset(x: 260, y: 620))

        // Shrinking content clamps horizontal offset to the new maxX.
        let clampedRight = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: 260, y: 100),
            contentWidth: 500,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            insetLeft: 0,
            insetRight: 10,
            insetTop: 0,
            insetBottom: 0,
            wrapLines: false,
            followBottom: true
        )
        XCTAssertEqual(clampedRight, TerminalScrollOffset(x: 120, y: 600))

        // Negative rubber-band x clamps to -insetLeft.
        let clampedLeft = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: -40, y: 50),
            contentWidth: 900,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            insetLeft: 16,
            insetRight: 0,
            insetTop: 0,
            insetBottom: 0,
            wrapLines: false,
            followBottom: true
        )
        XCTAssertEqual(clampedLeft, TerminalScrollOffset(x: -16, y: 600))

        // Wrapping enabled resets x to -insetLeft.
        let wrapped = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: 260, y: 50),
            contentWidth: 900,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            insetLeft: 12,
            insetRight: 0,
            insetTop: 0,
            insetBottom: 0,
            wrapLines: true,
            followBottom: true
        )
        XCTAssertEqual(wrapped, TerminalScrollOffset(x: -12, y: 600))

        // Session switch resetHorizontal resets x to -insetLeft.
        let switched = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: 260, y: 50),
            contentWidth: 900,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            insetLeft: 8,
            insetRight: 0,
            insetTop: 0,
            insetBottom: 0,
            wrapLines: false,
            followBottom: true,
            resetHorizontal: true
        )
        XCTAssertEqual(switched, TerminalScrollOffset(x: -8, y: 600))

        // Non-following mode preserves both x and y clamped.
        let paused = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: 240, y: 310),
            contentWidth: 900,
            contentHeight: 1200,
            viewportWidth: 390,
            viewportHeight: 600,
            wrapLines: false,
            followBottom: false
        )
        XCTAssertEqual(paused, TerminalScrollOffset(x: 240, y: 310))

        // Horizontal drag discrimination.
        XCTAssertTrue(
            TerminalScrollOffset.isHorizontalDrag(
                from: TerminalScrollOffset(x: 0, y: 0),
                to: TerminalScrollOffset(x: 40, y: 12)
            )
        )
        XCTAssertFalse(
            TerminalScrollOffset.isHorizontalDrag(
                from: TerminalScrollOffset(x: 200, y: 0),
                to: TerminalScrollOffset(x: 205, y: -40)
            )
        )
        XCTAssertFalse(
            TerminalScrollOffset.isHorizontalDrag(
                from: TerminalScrollOffset(x: 0, y: 0),
                to: TerminalScrollOffset(x: 4, y: 1)
            )
        )
    }

    func testSelectionUpdateGateDefersUpdatesDuringActiveScroll() {
        var gate = SelectionUpdateGate(initial: "v1")
        XCTAssertNil(gate.setScrolling(true))
        XCTAssertTrue(gate.isScrolling)
        XCTAssertTrue(gate.isPaused)

        XCTAssertNil(gate.receive("v2"))
        XCTAssertNil(gate.receive("v3"))
        XCTAssertEqual(gate.displayed, "v1")

        XCTAssertEqual(gate.setScrolling(false), "v3")
        XCTAssertEqual(gate.displayed, "v3")
        XCTAssertFalse(gate.isPaused)
        XCTAssertNil(gate.setScrolling(false))

        XCTAssertNil(gate.setSelecting(true))
        XCTAssertNil(gate.setScrolling(true))
        XCTAssertNil(gate.receive("v4"))
        XCTAssertNil(gate.setScrolling(false))
        XCTAssertTrue(gate.isPaused)
        XCTAssertEqual(gate.displayed, "v3")
        XCTAssertEqual(gate.setSelecting(false), "v4")
        XCTAssertFalse(gate.isPaused)

        XCTAssertNil(gate.setSelecting(true))
        XCTAssertNil(gate.setScrolling(true))
        gate.reset(to: "fresh")
        XCTAssertFalse(gate.isSelecting)
        XCTAssertFalse(gate.isScrolling)
        XCTAssertFalse(gate.isPaused)
        XCTAssertEqual(gate.displayed, "fresh")
    }
}
