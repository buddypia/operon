import Foundation

public enum AccountUsageMetrics {
    public static let staleAfterSeconds: UInt64 = 30 * 60
    public static let warnRemainingPercent: Double = 20.0
    public static let dangerRemainingPercent: Double = 10.0
}

public enum UsageSeverity: Equatable, Sendable {
    case normal
    case warning
    case danger
    case stale
}

public extension RemoteUsageWindow {
    func effectiveUsedPercent(at nowEpoch: UInt64) -> Double {
        if let resetsAt, resetsAt <= nowEpoch {
            return 0.0
        }
        return min(100.0, max(0.0, Double(usedTenths) / 10.0))
    }

    func remainingPercent(at nowEpoch: UInt64) -> Double {
        min(100.0, max(0.0, 100.0 - effectiveUsedPercent(at: nowEpoch)))
    }
}

public extension RemoteTokenWindow {
    var totalTokens: UInt64 {
        inputTokens + outputTokens
    }

    var isEmpty: Bool {
        calls == 0 && inputTokens == 0 && outputTokens == 0
    }

    var cacheHitPercent: Int? {
        guard inputTokens > 0 else { return nil }
        let (product, overflow) = cachedTokens.multipliedReportingOverflow(by: 100)
        if overflow {
            let ratio = Double(cachedTokens) * 100.0 / Double(inputTokens)
            return min(100, max(0, Int(ratio)))
        }
        return min(100, Int(product / inputTokens))
    }
}

public extension RemoteAccountUsageEntry {
    var canonicalAgent: String {
        AccountUsageFormat.canonicalAgentId(agent)
    }

    func isStale(at nowEpoch: UInt64) -> Bool {
        guard let recordedAt, nowEpoch >= recordedAt else { return false }
        return nowEpoch - recordedAt >= AccountUsageMetrics.staleAfterSeconds
    }

    /// Returns the window closest to exhaustion (`slot`: `0` = 5h, `1` = 7d).
    func tightestWindow(at nowEpoch: UInt64) -> (slot: Int, window: RemoteUsageWindow)? {
        let candidates: [(Int, RemoteUsageWindow)] = [
            fiveHour.map { (0, $0) },
            sevenDay.map { (1, $0) },
        ].compactMap { $0 }
        return candidates.max {
            $0.1.effectiveUsedPercent(at: nowEpoch) < $1.1.effectiveUsedPercent(at: nowEpoch)
        }
    }

    func remainingPercent(at nowEpoch: UInt64) -> Double? {
        tightestWindow(at: nowEpoch)?.window.remainingPercent(at: nowEpoch)
    }

    func recentTokensLabeled() -> (period: String, tokens: UInt64)? {
        if isApi {
            if activeTokens > 0 { return ("active", activeTokens) }
            if let total = providerTokens?.last7d.totalTokens, total > 0 {
                return ("7d", total)
            }
            return nil
        }
        if let total = providerTokens?.last7d.totalTokens, total > 0 {
            return ("7d", total)
        }
        if let total = providerTokens?.last5h.totalTokens, total > 0 {
            return ("5h", total)
        }
        if activeTokens > 0 {
            return ("active", activeTokens)
        }
        return nil
    }

    var hasTokenBreakdown: Bool {
        if activeTokens > 0 { return true }
        guard let p = providerTokens else { return false }
        return !p.last5h.isEmpty || !p.last24h.isEmpty || !p.last7d.isEmpty
    }

    static func severity(remaining: Double, stale: Bool) -> UsageSeverity {
        if stale { return .stale }
        if remaining <= AccountUsageMetrics.dangerRemainingPercent { return .danger }
        if remaining <= AccountUsageMetrics.warnRemainingPercent { return .warning }
        return .normal
    }
}

public enum AccountUsageFormat {
    private static let weekdayKeys: [String] = ["日", "月", "火", "水", "木", "金", "土"]

    public static func canonicalAgentId(_ raw: String) -> String {
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        switch normalized {
        case "claude-code", "claude_code", "claude code":
            return "claude"
        case "antigravity", "antigravity cli", "antigravity-cli", "antigravity_cli", "agy":
            return "gemini"
        case "grok-build", "grok_build", "grok build":
            return "grok"
        case "open-code", "open_code", "open code":
            return "opencode"
        default:
            return normalized
        }
    }

    public static func compactTokens(_ tokens: UInt64) -> String {
        let value = Double(tokens)
        if tokens >= 100_000_000_000 {
            return String(format: "%.0fB", value / 1_000_000_000.0)
        } else if tokens >= 10_000_000_000 {
            return String(format: "%.1fB", value / 1_000_000_000.0)
        } else if tokens >= 1_000_000_000 {
            return String(format: "%.2fB", value / 1_000_000_000.0)
        } else if tokens >= 100_000_000 {
            return String(format: "%.0fM", value / 1_000_000.0)
        } else if tokens >= 10_000_000 {
            return String(format: "%.1fM", value / 1_000_000.0)
        } else if tokens >= 1_000_000 {
            return String(format: "%.2fM", value / 1_000_000.0)
        } else if tokens >= 10_000 {
            return String(format: "%.0fK", value / 1_000.0)
        } else if tokens >= 1_000 {
            return String(format: "%.1fK", value / 1_000.0)
        } else {
            return "\(tokens)"
        }
    }

    public static func usd(milliUsd: Int64) -> String {
        let sign = milliUsd < 0 ? "-" : ""
        let absMilli = milliUsd == Int64.min ? UInt64(Int64.max) + 1 : UInt64(abs(milliUsd))
        let dollars = Double(absMilli) / 1000.0
        if absMilli > 0 && absMilli < 10 {
            return String(format: "%@$%.3f", sign, dollars)
        }
        let fixed = String(format: "%.2f", dollars)
        let parts = fixed.split(separator: ".", maxSplits: 1, omittingEmptySubsequences: false)
        let intPart = String(parts.first ?? "0")
        let fracPart = parts.count > 1 ? String(parts[1]) : "00"
        if intPart.count > 3 {
            var withCommas = ""
            let chars = Array(intPart)
            for (idx, ch) in chars.enumerated() {
                if idx > 0 && (chars.count - idx) % 3 == 0 {
                    withCommas.append(",")
                }
                withCommas.append(ch)
            }
            return "\(sign)$\(withCommas).\(fracPart)"
        }
        return "\(sign)$\(fixed)"
    }

    public static func usd(milliUsd: UInt64) -> String {
        if milliUsd <= UInt64(Int64.max) {
            return usd(milliUsd: Int64(milliUsd))
        }
        let dollars = Double(milliUsd) / 1000.0
        return String(format: "$%.2f", dollars)
    }

    public static func labeledTokensChip(period: String, tokens: UInt64) -> String {
        let value = compactTokens(tokens)
        switch period {
        case "7d":
            return "7d \(value) tok"
        case "5h":
            return "5h \(value) tok"
        default:
            return "\(value) tok"
        }
    }

    public static func bucketLabel(_ raw: String, locale: Locale = .current) -> String {
        switch raw {
        case "5h":
            return KitL10n.string("5 時間枠", locale: locale)
        case "7d":
            return KitL10n.string("7 日枠", locale: locale)
        default:
            return raw
        }
    }

    public static func compactReset(
        resetsAt: UInt64,
        now: UInt64,
        isWeekly: Bool,
        timeZone: TimeZone = .current,
        locale: Locale = .current
    ) -> String {
        guard resetsAt > now else { return KitL10n.string("まもなく", locale: locale) }
        let seconds = resetsAt - now
        guard isWeekly else {
            return compactDuration(seconds: seconds, locale: locale)
        }
        let calendar = gregorianCalendar(timeZone: timeZone)
        let currentDate = Date(timeIntervalSince1970: TimeInterval(now))
        let resetDate = Date(timeIntervalSince1970: TimeInterval(resetsAt))
        let c = calendar.dateComponents([.year, .month, .day], from: currentDate)
        let r = calendar.dateComponents([.year, .month, .day, .weekday, .hour, .minute], from: resetDate)
        let clock = String(format: "%02d:%02d", r.hour ?? 0, r.minute ?? 0)
        if c.year == r.year && c.month == r.month && c.day == r.day && seconds < 86_400 {
            return clock
        }
        let weekday = weekdayLabel(r.weekday, locale: locale)
        return "\(weekday) \(clock)"
    }

    public static func detailedReset(
        resetsAt: UInt64,
        now: UInt64,
        timeZone: TimeZone = .current,
        locale: Locale = .current
    ) -> String {
        guard resetsAt > now else {
            return KitL10n.string("リセット済み（次回応答で更新）", locale: locale)
        }
        let seconds = resetsAt - now
        let countdown = detailedCountdown(seconds: seconds, locale: locale)
        let calendar = gregorianCalendar(timeZone: timeZone)
        let currentDate = Date(timeIntervalSince1970: TimeInterval(now))
        let resetDate = Date(timeIntervalSince1970: TimeInterval(resetsAt))
        let c = calendar.dateComponents([.year, .month, .day], from: currentDate)
        let r = calendar.dateComponents([.year, .month, .day, .weekday, .hour, .minute], from: resetDate)
        let clock = String(format: "%02d:%02d", r.hour ?? 0, r.minute ?? 0)
        let when: String
        if c.year == r.year && c.month == r.month && c.day == r.day && seconds < 86_400 {
            when = clock
        } else {
            let weekday = weekdayLabel(r.weekday, locale: locale)
            let month = r.month ?? 1
            let day = r.day ?? 1
            when = KitL10n.format("%lld/%lld（%@）%@", locale: locale, Int64(month), Int64(day), weekday as NSString, clock as NSString)
        }
        return "\(when) · \(countdown)"
    }

    public static func relativeAge(recordedAt: UInt64, now: UInt64, locale: Locale = .current) -> String {
        guard now > recordedAt else { return KitL10n.string("たった今", locale: locale) }
        let seconds = now - recordedAt
        if seconds < 60 {
            return KitL10n.string("たった今", locale: locale)
        } else if seconds < 3_600 {
            let mins = Int64(seconds / 60)
            return KitL10n.format("%lld 分前", locale: locale, mins)
        } else if seconds < 86_400 {
            let hours = Int64(seconds / 3_600)
            return KitL10n.format("%lld 時間前", locale: locale, hours)
        } else {
            let days = Int64(seconds / 86_400)
            return KitL10n.format("%lld 日前", locale: locale, days)
        }
    }

    private static func compactDuration(seconds: UInt64, locale: Locale) -> String {
        if seconds < 3_600 {
            let mins = Int64((seconds + 59) / 60)
            return KitL10n.format("%lld 分", locale: locale, mins)
        } else if seconds < 86_400 {
            let hours = Int64(seconds / 3_600)
            return KitL10n.format("%lld 時間", locale: locale, hours)
        } else {
            let days = Int64(seconds / 86_400)
            return KitL10n.format("%lld 日", locale: locale, days)
        }
    }

    private static func detailedCountdown(seconds: UInt64, locale: Locale) -> String {
        if seconds == 0 {
            return KitL10n.string("まもなく", locale: locale)
        } else if seconds < 60 {
            let secs = Int64(seconds)
            return KitL10n.format("あと %lld 秒", locale: locale, secs)
        } else if seconds < 3_600 {
            let mins = Int64((seconds + 59) / 60)
            return KitL10n.format("あと %lld 分", locale: locale, mins)
        } else if seconds < 86_400 {
            let hours = Int64(seconds / 3_600)
            let mins = Int64((seconds % 3_600) / 60)
            return mins > 0
                ? KitL10n.format("あと %lld 時間 %lld 分", locale: locale, hours, mins)
                : KitL10n.format("あと %lld 時間", locale: locale, hours)
        } else {
            let days = Int64(seconds / 86_400)
            let hours = Int64((seconds % 86_400) / 3_600)
            return hours > 0
                ? KitL10n.format("あと %lld 日 %lld 時間", locale: locale, days, hours)
                : KitL10n.format("あと %lld 日", locale: locale, days)
        }
    }

    private static func gregorianCalendar(timeZone: TimeZone) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        return calendar
    }

    private static func weekdayLabel(_ calendarWeekday: Int?, locale: Locale) -> String {
        guard let calendarWeekday, (1...7).contains(calendarWeekday) else { return "" }
        return KitL10n.string(weekdayKeys[calendarWeekday - 1], locale: locale)
    }
}
