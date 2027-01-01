import XCTest
@testable import OperonRemoteKit

final class WorkspaceColumnTests: XCTestCase {
    private let projects = [
        RemoteProjectEntry(id: "a", name: "A"),
        RemoteProjectEntry(id: "b", name: "B"),
        RemoteProjectEntry(id: "c", name: "C"),
        RemoteProjectEntry(id: "misc", name: "未分類", unsorted: true),
    ]
    private let groups = [
        RemoteGroupEntry(id: "work", name: "仕事", projects: ["missing", "c", "b"], position: 1),
        RemoteGroupEntry(id: "empty", name: "空", projects: [], position: 2),
    ]

    private func session(_ id: String, _ state: String, project: String = "a",
                         agent: String = "codex", unread: Bool = false) -> RemoteSessionEntry {
        RemoteSessionEntry(id: id, project_id: project, name: id, agent: agent, branch: nil,
                           state: state, working_since: 1000, unread: unread)
    }

    func testWithoutMetersIgnoresOnlyTheContextAndTheTimeWorked() {
        func entry(name: String = "S", state: String = "working", since: UInt64? = 1000,
                   context: UInt8? = 10, unread: Bool = false, pinned: Bool = false,
                   archived: Bool = false, branch: String? = "main") -> RemoteSessionEntry {
            RemoteSessionEntry(id: "s", project_id: "a", name: name, agent: "codex", branch: branch,
                               state: state, working_since: since, context_percent: context,
                               archived: archived, pinned: pinned, unread: unread)
        }
        let base = entry().withoutMeters
        XCTAssertEqual(entry(since: 2000, context: 55).withoutMeters, base)
        XCTAssertEqual(entry(since: nil, context: nil), base)
        for changed in [entry(name: "T"), entry(state: "idle"), entry(unread: true), entry(pinned: true),
                        entry(archived: true), entry(branch: nil)] {
            XCTAssertNotEqual(changed.withoutMeters, base)
        }
    }

    func testWireAppearanceAndLegacyRows() throws {
        let json = #"""
        {"type":"snapshot","permission_mode":"read_only",
         "projects":[{"id":"a","name":"A","appearance":{"art":"animals_fox","rgb":[76,141,246]}},
                     {"id":"b","name":"B"},
                     {"id":"misc","name":"未分類","unsorted":true,"appearance":{"art":"dev_code"}}],
         "groups":[{"id":"g","name":"G","projects":["b"],"position":1,"appearance":{"glyph":"\ue0a2"}}],
         "sessions":[{"id":"s","project_id":"a","name":"S","agent":"codex","state":"idle","pinned":true,"unread":true},
                     {"id":"t","project_id":"b","name":"T","agent":"claude","state":"working"}]}
        """#
        let event = try JSONDecoder().decode(RemoteEvent.self, from: Data(json.utf8))
        guard case .snapshot(_, _, let projects, let sessions, let groups, _, _, _) = event else {
            return XCTFail("Expected a snapshot")
        }
        XCTAssertEqual(projects[0].appearance?.art, "animals_fox")
        XCTAssertEqual(projects[0].appearance?.rgb, [76, 141, 246])
        XCTAssertNil(projects[1].appearance)
        XCTAssertNil(projects[2].appearance)
        XCTAssertEqual(groups[0].position, 1)
        XCTAssertEqual(groups[0].appearance?.glyph, "\u{e0a2}")
        XCTAssertTrue(sessions[0].pinned && sessions[0].unread)
        XCTAssertFalse(sessions[1].pinned || sessions[1].unread)
        XCTAssertEqual(try JSONDecoder().decode(RemoteEvent.self, from: JSONEncoder().encode(event)), event)
    }

    func testBadArtAndUnknownHintsAreNotPathsOrFatal() throws {
        let bad = #"{"id":"p","name":"P","appearance":{"art":"../private","glyph":"hi","rgb":[300],"thumbnail":42}}"#
        let project = try JSONDecoder().decode(RemoteProjectEntry.self, from: Data(bad.utf8))
        XCTAssertEqual(project.id, "p")
        XCTAssertNil(project.appearance?.art)
        XCTAssertNil(project.appearance?.glyph)
        XCTAssertNil(project.appearance?.rgb)
        XCTAssertNil(project.appearance?.thumbnail)
        let future = #"{"id":"p","name":"P","appearance":42}"#
        XCTAssertNil(try JSONDecoder().decode(RemoteProjectEntry.self, from: Data(future.utf8)).appearance)
    }

    func testInvalidPresentationHintsDoNotHideTheProjectOrSession() throws {
        let preview = String(repeating: "A", count: 8193)
        let json = """
        {"type":"snapshot","permission_mode":"read_only",
         "projects":[{"id":"a","name":"A","appearance":{"thumbnail":"\(preview)","rgb":[1,2,3]}}],
         "groups":[{"id":"g","name":"G","projects":["a"],"appearance":{"glyph":"x"},"position":-1}],
         "sessions":[{"id":"s","project_id":"a","name":"S","agent":"terminal","state":"running",
                      "pinned":1,"unread":"no"}]}
        """
        let event = try JSONDecoder().decode(RemoteEvent.self, from: Data(json.utf8))
        guard case .snapshot(_, _, let projects, let sessions, let groups, _, _, _) = event else {
            return XCTFail("Expected a snapshot")
        }
        XCTAssertNil(projects.first?.appearance?.thumbnail)
        XCTAssertEqual(projects.first?.appearance?.rgb, [1, 2, 3])
        XCTAssertNil(groups.first?.appearance?.glyph)
        let column = WorkspaceColumn(projects: projects, groups: groups, openSessions: sessions, filter: WorkspaceFilter())
        XCTAssertEqual(column.orderedProjects, projects)
        XCTAssertEqual(column.sessions["a"]?.first?.pinned, false)
        XCTAssertEqual(column.sessions["a"]?.first?.unread, false)
    }

    func testClearingFiltersRestoresGroupsAndHostOrder() {
        let sessions = [
            session("one", "working", project: "b", agent: "claude"),
            session("two", "waiting", project: "c"),
            session("three", "working", project: "c", unread: true)
        ]
        var filter = WorkspaceFilter()
        func list() -> WorkspaceColumn {
            WorkspaceColumn(projects: projects, groups: groups, openSessions: sessions, filter: filter)
        }
        let original = list()
        filter.statuses = [.busy, .needsYou]
        filter.agents = [.codex]
        XCTAssertEqual(list().orderedProjects.map(\.id), ["c"])
        XCTAssertEqual(list().sessions["c"]?.map(\.id), ["two", "three"])
        XCTAssertEqual(list().matchCount, 2, "An unread working session still has only one row")
        filter.statuses = [.idle]
        XCTAssertTrue(list().items.isEmpty)
        filter = WorkspaceFilter()
        XCTAssertEqual(list().items, original.items)
        XCTAssertEqual(list().sessions, original.sessions)
    }

    func testColumnHonoursHostOrderAndKeepsEmptyGroupsUntilFiltering() {
        let sessions = [session("first", "working", project: "c"), session("next", "idle", project: "c")]
        let column = WorkspaceColumn(projects: projects, groups: groups, openSessions: sessions, filter: WorkspaceFilter())
        XCTAssertEqual(column.items.map(\.id), ["misc", "a", "work", "empty"])
        XCTAssertEqual(column.orderedProjects.map(\.id), ["misc", "a", "c", "b"])
        XCTAssertEqual(column.items[2], .group(groups[0], [projects[2], projects[1]]))
        XCTAssertEqual(column.sessions["c"]?.map(\.id), ["first", "next"])
        let old = [RemoteGroupEntry(id: "old", name: "Old", projects: ["b"])]
        let legacy = WorkspaceColumn(projects: projects, groups: old, openSessions: [], filter: WorkspaceFilter())
        XCTAssertEqual(legacy.items.map(\.id), ["misc", "old", "a", "c"])
    }

    /// An unread session whose agent is idle needs a person and is idle, on a
    /// heading as on the tiles.
    func testHeadingsCountAsTheTilesDo() {
        let sessions = [
            session("read", "idle", unread: true), session("broken", "failed"), session("new", "not-started"),
        ]
        let column = WorkspaceColumn(projects: projects, groups: groups, openSessions: sessions, filter: WorkspaceFilter())
        XCTAssertEqual(WorkspaceStatus.counts(of: sessions), [.needsYou: 2, .busy: 0, .idle: 2])
        XCTAssertEqual(column.counts, WorkspaceStatus.counts(of: sessions))
    }

    func testStatusCountsFollowAgentsAndFiltersExposeOnlyMatchingBranches() {
        let sessions = [
            session("first", "working", project: "c"), session("next", "idle", project: "c", unread: true),
            session("failed", "failed", agent: "claude"), session("queued", "queued", agent: "terminal"),
        ]
        var filter = WorkspaceFilter()
        filter.agents = [.codex]
        filter.statuses = [.needsYou]
        let column = WorkspaceColumn(projects: projects, groups: groups, openSessions: sessions, filter: filter)
        XCTAssertEqual(column.counts, [.needsYou: 1, .busy: 1, .idle: 1])
        XCTAssertEqual(column.matchCount, 1)
        XCTAssertEqual(column.items, [.group(groups[0], [projects[2]])])
        XCTAssertEqual(column.sessions["c"]?.map(\.id), ["next"])
        filter.agents.insert(.other)
        filter.statuses.insert(.busy)
        XCTAssertEqual(sessions.filter(filter.matches).map(\.id), ["first", "next", "queued"])
        filter.agents.removeAll()
        XCTAssertTrue(filter.matches(sessions[2]))
        for state in ["starting", "working", "stopping", "running", "ready", "queued", "checking"] {
            XCTAssertTrue(WorkspaceStatus.busy.includes(session("s", state)), state)
        }
        for state in ["blocked", "lost", "failed", "waiting"] {
            XCTAssertTrue(WorkspaceStatus.needsYou.includes(session("s", state)), state)
        }
        XCTAssertTrue(WorkspaceStatus.idle.includes(session("s", "not-started")))
    }

    func testWorkingTimeFollowsTheMacAndStopsWithTheTurn() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")
        let working = session("s", "working")
        XCTAssertNil(working.workingTime(at: Date(timeIntervalSince1970: 900), locale: ja))
        XCTAssertNil(working.workingTime(at: Date(timeIntervalSince1970: 1059), locale: ja))
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 1060), locale: ja), "1 分")
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 4600), locale: ja), "1 時間")
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 1060), locale: en), "1 min")
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 4600), locale: en), "1 h")
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 1060), locale: ko), "1분")
        XCTAssertEqual(working.workingTime(at: Date(timeIntervalSince1970: 4600), locale: ko), "1시간")
        XCTAssertNil(session("s", "idle").workingTime(at: Date(timeIntervalSince1970: 4600), locale: ja))
    }

    func testSessionBreadcrumbResolution() {
        let sInGroup = session("fix-scroll", "working", project: "b")
        let bcGrouped = SessionBreadcrumb.resolve(session: sInGroup, projects: projects, groups: groups)
        XCTAssertEqual(bcGrouped.groupName, "仕事")
        XCTAssertEqual(bcGrouped.projectName, "B")
        XCTAssertEqual(bcGrouped.sessionName, "fix-scroll")
        XCTAssertEqual(bcGrouped.locationText, "仕事 › B")

        let sStandalone = session("shell-1", "idle", project: "a")
        let bcStandalone = SessionBreadcrumb.resolve(session: sStandalone, projects: projects, groups: groups)
        XCTAssertNil(bcStandalone.groupName)
        XCTAssertEqual(bcStandalone.locationText, "A")
    }

    func testModelOptionSectionGroupingAndFiltering() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")
        let options = [
            RemoteModelOption(id: "old-1", label: "Legacy Model", group: "earlier"),
            RemoteModelOption(id: "plain-1", label: "Plain Model", group: ""),
            RemoteModelOption(id: "new-1", label: "Frontier", detail: "Fast & capable", group: "latest", cliDefault: true),
            RemoteModelOption(id: "custom-1", label: "Typed", group: "typed"),
        ]
        let sectionsJa = ModelOptionSection.sections(from: options, locale: ja)
        XCTAssertEqual(sectionsJa.map(\.title), ["以前のバージョン", "最新", "モデル", "入力したモデル"])
        let sectionsEn = ModelOptionSection.sections(from: options, locale: en)
        XCTAssertEqual(sectionsEn.map(\.title), ["Earlier versions", "Latest", "Model", "Entered models"])
        let sectionsKo = ModelOptionSection.sections(from: options, locale: ko)
        XCTAssertEqual(sectionsKo.map(\.title), ["이전 버전", "최신", "모델", "입력한 모델"])

        let filtered = ModelOptionSection.sections(from: options, query: "frontier fast", locale: ja)
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].options.map(\.id), ["new-1"])

        XCTAssertEqual(ModelOptionSection.typedEntry(for: "gpt-5.4-mini", existing: options), "gpt-5.4-mini")
        XCTAssertNil(ModelOptionSection.typedEntry(for: "new-1", existing: options))
        XCTAssertNil(ModelOptionSection.typedEntry(for: "has space", existing: options))
        XCTAssertNil(ModelOptionSection.typedEntry(for: "--flag", existing: options))
    }

    func testCanonicalAgentIdAliases() {
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("claude_code"), "claude")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("Claude Code"), "claude")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("Antigravity CLI"), "gemini")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("grok-build"), "grok")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("Grok Build"), "grok")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("open-code"), "opencode")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("Open Code"), "opencode")
    }
}
