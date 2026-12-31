import XCTest
@testable import OperonRemoteKit

final class AccountUsageTests: XCTestCase {
    func testSnapshotRoundTripsFullAccountUsage() throws {
        let usage = RemoteAccountUsageEntry(
            id: "claude:11111111-1111-1111-1111-111111111111",
            agent: "claude",
            name: "仕事",
            badge: "work",
            accentRgb: [76, 141, 246],
            isApi: false,
            plan: "Max 20x",
            source: "statusline",
            recordedAt: 1_700_000_000,
            fiveHour: RemoteUsageWindow(usedTenths: 425, resetsAt: 1_700_007_200),
            sevenDay: RemoteUsageWindow(usedTenths: 180, resetsAt: 1_700_400_000),
            buckets: [
                RemoteQuotaBucket(
                    key: "gemini-5h",
                    label: "5h",
                    pool: "Gemini",
                    window: RemoteUsageWindow(usedTenths: 250, resetsAt: 1_700_003_600)
                ),
            ],
            limitReached: false,
            extraUsage: true,
            credits: .balance(milliUsd: 12_345),
            apiCostMilliUsd: nil,
            activeSessions: 2,
            activeTokens: 150_000,
            activeCostMilliUsd: 420,
            providerTokens: RemoteProviderTokens(
                last5h: RemoteTokenWindow(calls: 10, inputTokens: 100_000, cachedTokens: 80_000, outputTokens: 20_000, costMilliUsd: 1_250),
                last24h: RemoteTokenWindow(calls: 30, inputTokens: 500_000, cachedTokens: 400_000, outputTokens: 50_000, costMilliUsd: 5_000),
                last7d: RemoteTokenWindow(calls: 120, inputTokens: 2_000_000, cachedTokens: 1_500_000, outputTokens: 250_000, costMilliUsd: 18_500)
            ),
            reportsUsage: true,
            hasAlternative: true,
            telemetryHint: nil
        )
        let event = RemoteEvent.snapshot(
            requestId: "req-1",
            permissionMode: .readOnly,
            projects: [RemoteProjectEntry(id: "p1", name: "App")],
            sessions: [],
            accountUsage: [usage]
        )
        let encoded = try JSONEncoder().encode(event)
        let decoded = try JSONDecoder().decode(RemoteEvent.self, from: encoded)
        XCTAssertEqual(decoded, event)

        let apiJson = #"""
        {"id":"codex:machine","agent":"codex","name":"API Key","is_api":true,
         "credits":{"kind":"unlimited"},"api_cost_milli_usd":4,"telemetry_hint":"hooks_disabled"}
        """#
        let api = try JSONDecoder().decode(RemoteAccountUsageEntry.self, from: Data(apiJson.utf8))
        XCTAssertTrue(api.isApi)
        XCTAssertEqual(api.credits, .unlimited)
        XCTAssertEqual(api.apiCostMilliUsd, 4)
        XCTAssertEqual(api.telemetryHint, "hooks_disabled")
        XCTAssertTrue(api.buckets.isEmpty)
        XCTAssertEqual(api.activeSessions, 0)
    }

    func testLegacyAndMalformedAccountUsageDoNotBreakSnapshot() throws {
        let legacy = #"{"type":"snapshot","permission_mode":"read_only","projects":[{"id":"p1","name":"App"}],"sessions":[]}"#
        let legacyEvent = try JSONDecoder().decode(RemoteEvent.self, from: Data(legacy.utf8))
        guard case .snapshot(_, _, let projects, _, _, _, _, let usage) = legacyEvent else {
            return XCTFail("Expected snapshot")
        }
        XCTAssertEqual(projects.count, 1)
        XCTAssertTrue(usage.isEmpty)

        let malformed = #"{"type":"snapshot","permission_mode":"read_only","projects":[{"id":"p1","name":"App"}],"sessions":[],"account_usage":[{"broken":true}]}"#
        let badEvent = try JSONDecoder().decode(RemoteEvent.self, from: Data(malformed.utf8))
        guard case .snapshot(_, _, let badProjects, _, _, _, _, let badUsage) = badEvent else {
            return XCTFail("Expected snapshot")
        }
        XCTAssertEqual(badProjects.count, 1)
        XCTAssertTrue(badUsage.isEmpty)
    }

    func testRefreshUsageCommandRoundTrip() throws {
        let cmd = RemoteCommand.refreshUsage(requestId: "r-usage-1")
        let encoded = try JSONEncoder().encode(cmd)
        let dict = try JSONSerialization.jsonObject(with: encoded) as? [String: Any]
        XCTAssertEqual(dict?["type"] as? String, "refresh_usage")
        XCTAssertEqual(dict?["request_id"] as? String, "r-usage-1")
        let decoded = try JSONDecoder().decode(RemoteCommand.self, from: encoded)
        XCTAssertEqual(decoded, cmd)
    }

    func testTokenAndUsdFormattingMatchesMac() {
        XCTAssertEqual(AccountUsageFormat.compactTokens(950), "950")
        XCTAssertEqual(AccountUsageFormat.compactTokens(1_500), "1.5K")
        XCTAssertEqual(AccountUsageFormat.compactTokens(12_300), "12K")
        XCTAssertEqual(AccountUsageFormat.compactTokens(1_620_000), "1.62M")
        XCTAssertEqual(AccountUsageFormat.compactTokens(12_500_000), "12.5M")
        XCTAssertEqual(AccountUsageFormat.compactTokens(929_000_000), "929M")
        XCTAssertEqual(AccountUsageFormat.compactTokens(1_620_000_000), "1.62B")
        XCTAssertEqual(AccountUsageFormat.compactTokens(12_000_000_000), "12.0B")
        XCTAssertEqual(AccountUsageFormat.compactTokens(120_000_000_000), "120B")

        XCTAssertEqual(AccountUsageFormat.usd(milliUsd: Int64(0)), "$0.00")
        XCTAssertEqual(AccountUsageFormat.usd(milliUsd: Int64(4)), "$0.004")
        XCTAssertEqual(AccountUsageFormat.usd(milliUsd: Int64(420)), "$0.42")
        XCTAssertEqual(AccountUsageFormat.usd(milliUsd: Int64(7_288_910)), "$7,288.91")
        XCTAssertEqual(AccountUsageFormat.usd(milliUsd: Int64(-1_234_560)), "-$1,234.56")
        XCTAssertEqual(AccountUsageFormat.labeledTokensChip(period: "7d", tokens: 929_000_000), "7d 929M tok")
        XCTAssertEqual(AccountUsageFormat.labeledTokensChip(period: "5h", tokens: 12_300_000), "5h 12.3M tok")
        XCTAssertEqual(AccountUsageFormat.labeledTokensChip(period: "active", tokens: 420_000), "420K tok")
    }

    func testWindowsExpirationStalenessAndResets() {
        let now: UInt64 = 1_700_000_000
        let active5h = RemoteUsageWindow(usedTenths: 850, resetsAt: now + 3_660)
        let expired7d = RemoteUsageWindow(usedTenths: 990, resetsAt: now - 10)

        XCTAssertEqual(expired7d.effectiveUsedPercent(at: now), 0.0)
        XCTAssertEqual(expired7d.remainingPercent(at: now), 100.0)
        XCTAssertEqual(active5h.effectiveUsedPercent(at: now), 85.0)
        XCTAssertEqual(active5h.remainingPercent(at: now), 15.0)

        let entry = RemoteAccountUsageEntry(
            id: "claude:machine",
            agent: "claude-code",
            name: "Login",
            recordedAt: now - 1_800,
            fiveHour: active5h,
            sevenDay: expired7d,
            providerTokens: RemoteProviderTokens(
                last5h: RemoteTokenWindow(calls: 1, inputTokens: 100, cachedTokens: 80, outputTokens: 20),
                last24h: .empty,
                last7d: RemoteTokenWindow(calls: 5, inputTokens: 500, cachedTokens: 400, outputTokens: 100)
            )
        )
        XCTAssertEqual(entry.canonicalAgent, "claude")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("Antigravity"), "gemini")
        XCTAssertEqual(AccountUsageFormat.canonicalAgentId("agy"), "gemini")
        XCTAssertTrue(entry.isStale(at: now))
        XCTAssertFalse(entry.isStale(at: now - 1))

        let tight = entry.tightestWindow(at: now)
        XCTAssertEqual(tight?.slot, 0)
        XCTAssertEqual(entry.remainingPercent(at: now), 15.0)
        XCTAssertEqual(entry.recentTokensLabeled()?.period, "7d")
        XCTAssertEqual(entry.recentTokensLabeled()?.tokens, 600)
        XCTAssertEqual(entry.providerTokens?.last5h.cacheHitPercent, 80)

        let ja = Locale(identifier: "ja")
        let tokyo = TimeZone(secondsFromGMT: 9 * 3600)!
        // 2023-11-14 22:13:20 UTC = 2023-11-15 07:13:20 JST; +900s = 07:28:20 JST.
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now + 900, now: now, isWeekly: false, timeZone: tokyo, locale: ja), "07:28")
        // Crossing midnight: +17h -> 2023-11-16 00:13:20 JST.
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now + 17 * 3600, now: now, isWeekly: false, timeZone: tokyo, locale: ja), "00:13")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now, now: now, isWeekly: false, timeZone: tokyo, locale: ja), "まもなく")
        XCTAssertEqual(AccountUsageFormat.detailedReset(resetsAt: now - 1, now: now, timeZone: tokyo, locale: ja), "リセット済み（次回応答で更新）")
        XCTAssertTrue(AccountUsageFormat.detailedReset(resetsAt: now + 7_260, now: now, timeZone: tokyo, locale: ja).contains("あと 2 時間 1 分"))
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 180, now: now, locale: ja), "3 分前")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 30, now: now, locale: ja), "たった今")
    }

    func testAccountUsageFormattingLocalization() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")
        let utc = TimeZone(secondsFromGMT: 0)!
        // 2023-11-14 22:13:20 UTC (Tuesday)
        let now: UInt64 = 1_700_000_000
        // +2 days 1 hour -> 2023-11-16 23:13:20 UTC (Thursday)
        let weeklyReset = now + 2 * 86_400 + 3_600

        XCTAssertEqual(AccountUsageFormat.bucketLabel("5h", locale: ja), "5 時間枠")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("5h", locale: en), "5-hour window")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("5h", locale: ko), "5시간 한도")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("7d", locale: ja), "7 日枠")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("7d", locale: en), "7-day window")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("7d", locale: ko), "7일 한도")
        XCTAssertEqual(AccountUsageFormat.bucketLabel("custom", locale: en), "custom")

        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now, now: now, isWeekly: false, timeZone: utc, locale: en), "in a moment")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now, now: now, isWeekly: false, timeZone: utc, locale: ko), "곧")
        // 2023-11-14 22:13:20 UTC + 900s = 22:28:20 UTC; +7200s crosses midnight to 00:13:20 UTC.
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now + 900, now: now, isWeekly: false, timeZone: utc, locale: en), "22:28")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now + 900, now: now, isWeekly: false, timeZone: utc, locale: ko), "22:28")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: now + 7_200, now: now, isWeekly: false, timeZone: utc, locale: ja), "00:13")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: weeklyReset, now: now, isWeekly: false, timeZone: utc, locale: ja), "木 23:13")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: weeklyReset, now: now, isWeekly: true, timeZone: utc, locale: ja), "木 23:13")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: weeklyReset, now: now, isWeekly: true, timeZone: utc, locale: en), "Thu 23:13")
        XCTAssertEqual(AccountUsageFormat.compactReset(resetsAt: weeklyReset, now: now, isWeekly: true, timeZone: utc, locale: ko), "목 23:13")

        XCTAssertEqual(AccountUsageFormat.detailedReset(resetsAt: now, now: now, timeZone: utc, locale: en), "Reset (updates on next response)")
        XCTAssertEqual(AccountUsageFormat.detailedReset(resetsAt: now, now: now, timeZone: utc, locale: ko), "초기화됨(다음 응답에서 갱신)")
        XCTAssertEqual(
            AccountUsageFormat.detailedReset(resetsAt: weeklyReset, now: now, timeZone: utc, locale: ja),
            "11/16（木）23:13 · あと 2 日 1 時間"
        )
        XCTAssertEqual(
            AccountUsageFormat.detailedReset(resetsAt: weeklyReset, now: now, timeZone: utc, locale: en),
            "11/16 Thu 23:13 · in 2 d 1 h"
        )
        XCTAssertEqual(
            AccountUsageFormat.detailedReset(resetsAt: weeklyReset, now: now, timeZone: utc, locale: ko),
            "11/16(목) 23:13 · 2일 1시간 후"
        )

        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 10, now: now, locale: en), "Just now")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 10, now: now, locale: ko), "방금")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 180, now: now, locale: en), "3 min ago")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 180, now: now, locale: ko), "3분 전")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 7_200, now: now, locale: en), "2 h ago")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 7_200, now: now, locale: ko), "2시간 전")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 172_800, now: now, locale: en), "2 d ago")
        XCTAssertEqual(AccountUsageFormat.relativeAge(recordedAt: now - 172_800, now: now, locale: ko), "2일 전")
    }
}
