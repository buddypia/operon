import OperonRemoteKit
import SwiftUI

struct UsageSheetTarget: Identifiable, Hashable {
    let id = UUID()
    let selectionId: String?
}

/// Horizontal toolbar-style strip matching the Mac app's leading "プラン" pill
/// and clickable per-login quota chips.
struct AccountUsageStrip: View {
    let entries: [RemoteAccountUsageEntry]
    let onOpen: (String?) -> Void

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { tick in
            let nowEpoch = UInt64(max(0, tick.date.timeIntervalSince1970))
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Button {
                        onOpen(nil)
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "gauge.with.dots.needle.67percent")
                                .font(.caption.weight(.semibold))
                            Text("プラン")
                                .font(.caption.weight(.semibold))
                        }
                        .foregroundStyle(OperonPalette.text)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 44)
                        .background(OperonPalette.control, in: RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous))
                        .overlay {
                            RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous)
                                .strokeBorder(OperonPalette.borderSubtle, lineWidth: 1)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("AI プラン・使用量を開く")

                    ForEach(entries) { entry in
                        UsageStripChip(entry: entry, nowEpoch: nowEpoch) {
                            onOpen(entry.id)
                        }
                    }
                }
                .padding(.vertical, 2)
            }
        }
    }
}

private struct UsageStripChip: View {
    let entry: RemoteAccountUsageEntry
    let nowEpoch: UInt64
    let action: () -> Void

    var body: some View {
        let stale = entry.isStale(at: nowEpoch)
        let accent = entry.accentColor
        Button(action: action) {
            HStack(spacing: 6) {
                AgentMark(agent: entry.agent, size: 18)
                if entry.hasAlternative || (entry.badge != nil && entry.badge != "desktop") {
                    Image(systemName: AccountBadgeSymbol.systemName(for: entry.badge))
                        .font(.caption2)
                        .foregroundStyle(accent)
                }
                chipContent(stale: stale)
            }
            .font(.caption.weight(.medium))
            .padding(.horizontal, 9)
            .frame(minHeight: 44)
            .background(accent.opacity(0.08), in: RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous)
                    .strokeBorder(accent.opacity(0.32), lineWidth: 1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func chipContent(stale: Bool) -> some View {
        if let w5 = entry.fiveHour, let w7 = entry.sevenDay {
            windowSegment(label: "5h", window: w5, isWeekly: false, stale: stale)
            Rectangle()
                .fill(OperonPalette.borderSubtle)
                .frame(width: 1, height: 14)
            windowSegment(label: "7d", window: w7, isWeekly: true, stale: stale)
        } else if let w5 = entry.fiveHour {
            windowSegment(label: "5h", window: w5, isWeekly: false, stale: stale)
        } else if let w7 = entry.sevenDay {
            windowSegment(label: "7d", window: w7, isWeekly: true, stale: stale)
        } else if entry.isApi {
            Label("API", systemImage: "key.fill")
                .foregroundStyle(OperonPalette.textMuted)
            if let cost = entry.apiCostMilliUsd {
                divider
                Text(AccountUsageFormat.usd(milliUsd: cost))
                    .monospacedDigit()
                    .foregroundStyle(OperonPalette.textMuted)
            } else if let recent = entry.recentTokensLabeled() {
                divider
                Text(AccountUsageFormat.labeledTokensChip(period: recent.period, tokens: recent.tokens))
                    .monospacedDigit()
                    .foregroundStyle(OperonPalette.textMuted)
            }
        } else if let plan = entry.plan {
            Text(plan)
                .foregroundStyle(OperonPalette.textMuted)
            if let recent = entry.recentTokensLabeled() {
                divider
                Text(AccountUsageFormat.labeledTokensChip(period: recent.period, tokens: recent.tokens))
                    .monospacedDigit()
                    .foregroundStyle(OperonPalette.textMuted)
            }
        } else if let recent = entry.recentTokensLabeled() {
            Text(AccountUsageFormat.labeledTokensChip(period: recent.period, tokens: recent.tokens))
                .monospacedDigit()
                .foregroundStyle(OperonPalette.textMuted)
        } else if !entry.reportsUsage {
            Text("非対応")
                .foregroundStyle(OperonPalette.textMuted)
        } else {
            Text("—")
                .foregroundStyle(OperonPalette.textMuted)
        }
    }

    private var divider: some View {
        Rectangle()
            .fill(OperonPalette.borderSubtle)
            .frame(width: 1, height: 14)
    }

    private func windowSegment(label: String, window: RemoteUsageWindow, isWeekly: Bool, stale: Bool) -> some View {
        let remaining = window.remainingPercent(at: nowEpoch)
        let color = OperonPalette.usageColor(remaining: remaining, stale: stale)
        return HStack(spacing: 4) {
            Text(label)
                .foregroundStyle(color)
            MiniUsageBar(remaining: remaining, color: color)
            Text("\(Int(remaining.rounded()))%")
                .monospacedDigit()
                .fontWeight(.semibold)
                .foregroundStyle(color)
            if let resetsAt = window.resetsAt, resetsAt > nowEpoch {
                HStack(spacing: 2) {
                    Image(systemName: "arrow.clockwise")
                        .fontWeight(.semibold)
                        .imageScale(.small)
                    Text(AccountUsageFormat.compactReset(resetsAt: resetsAt, now: nowEpoch, isWeekly: isWeekly))
                        .monospacedDigit()
                }
                .font(.caption2)
                .foregroundStyle(OperonPalette.textMuted)
            }
        }
    }
}

private struct MiniUsageBar: View {
    let remaining: Double
    let color: Color

    var body: some View {
        ZStack(alignment: .leading) {
            RoundedRectangle(cornerRadius: 2)
                .fill(OperonPalette.borderSubtle)
            RoundedRectangle(cornerRadius: 2)
                .fill(color)
                .frame(width: max(0, 18 * CGFloat(remaining / 100.0)))
        }
        .frame(width: 18, height: 5)
        .accessibilityHidden(true)
    }
}

/// Interactive detail sheet mirroring the Mac's AI plan & usage popover.
struct AccountUsageSheet: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss
    @State private var selectedId: String?

    init(initialSelectionId: String? = nil) {
        _selectedId = State(initialValue: initialSelectionId)
    }

    var body: some View {
        let entries = manager.accountUsage
        let effectiveSelection = selectedId.flatMap { id in
            entries.contains(where: { $0.id == id }) ? id : nil
        }
        NavigationStack {
            TimelineView(.periodic(from: .now, by: 30)) { tick in
                let nowEpoch = UInt64(max(0, tick.date.timeIntervalSince1970))
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack(spacing: 6) {
                            Image(systemName: "lock.shield")
                                .foregroundStyle(OperonPalette.textMuted)
                            Text(syncCaption(nowEpoch: nowEpoch))
                                .foregroundStyle(OperonPalette.textMuted)
                        }
                        .font(.caption)

                        if entries.count > 1 {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 6) {
                                    tabPill(
                                        agent: nil,
                                        title: String(localized: "すべて \(entries.count)"),
                                        selected: effectiveSelection == nil
                                    ) {
                                        selectedId = nil
                                    }
                                    ForEach(entries) { entry in
                                        let duplicates = entries.filter { $0.canonicalAgent == entry.canonicalAgent }.count > 1
                                        let label = agentLabel(entry.agent)
                                        let title = duplicates
                                            ? String(localized: "\(label)（\(entry.name)）")
                                            : label
                                        tabPill(
                                            agent: entry.agent,
                                            title: title,
                                            selected: effectiveSelection == entry.id
                                        ) {
                                            selectedId = entry.id
                                        }
                                    }
                                }
                            }
                        }

                        let shown = effectiveSelection.map { id in
                            entries.filter { $0.id == id }
                        } ?? entries
                        if shown.isEmpty {
                            Text("表示できるプラン・使用量データはありません。")
                                .font(.subheadline)
                                .foregroundStyle(OperonPalette.textMuted)
                                .padding(.vertical, 24)
                                .frame(maxWidth: .infinity, alignment: .center)
                        } else {
                            ForEach(shown) { entry in
                                AccountUsageDetailCard(
                                    entry: entry,
                                    nowEpoch: nowEpoch,
                                    highlighted: effectiveSelection == entry.id
                                )
                            }
                        }
                    }
                    .padding(14)
                }
                .background(OperonPalette.bgWindow)
            }
            .navigationTitle("AI プラン・使用量")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        manager.refreshUsage()
                    } label: {
                        if manager.isRefreshingUsage {
                            ProgressView()
                        } else {
                            Image(systemName: "arrow.clockwise")
                        }
                    }
                    .disabled(!manager.phase.isOnline || manager.isRefreshingUsage)
                    .accessibilityLabel("今すぐ更新")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func syncCaption(nowEpoch: UInt64) -> String {
        if manager.isRefreshingUsage {
            return String(localized: "ローカル取得 · 更新中…")
        }
        if let updatedAt = manager.lastUsageUpdatedAt {
            let age = AccountUsageFormat.relativeAge(
                recordedAt: UInt64(max(0, updatedAt.timeIntervalSince1970)),
                now: nowEpoch
            )
            return String(localized: "ローカル取得 · Mac から E2EE 同期 · 最終確認 \(age)")
        }
        return String(localized: "ローカル取得 · Mac から E2EE 同期")
    }

    private func tabPill(agent: String?, title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if let agent {
                    AgentMark(agent: agent, size: 16)
                } else {
                    Image(systemName: "gauge.with.dots.needle.67percent")
                        .font(.caption.weight(.semibold))
                }
                Text(title)
                    .font(.caption.weight(.semibold))
                    .lineLimit(1)
            }
            .foregroundStyle(selected ? OperonPalette.textStrong : OperonPalette.textMuted)
            .padding(.horizontal, 10)
            .frame(minHeight: 44)
            .background(selected ? OperonPalette.rowSelected : OperonPalette.bgCard,
                        in: RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: OperonRadius.control, style: .continuous)
                    .strokeBorder(selected ? OperonPalette.selectionBorder : OperonPalette.borderSubtle)
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct AccountUsageDetailCard: View {
    let entry: RemoteAccountUsageEntry
    let nowEpoch: UInt64
    let highlighted: Bool

    var body: some View {
        let stale = entry.isStale(at: nowEpoch)
        let hasWindows = entry.fiveHour != nil || entry.sevenDay != nil || !entry.buckets.isEmpty
        VStack(alignment: .leading, spacing: 10) {
            header(stale: stale)
            if hasWindows {
                windowsSection(stale: stale)
            } else if !entry.isApi {
                missingLimitsNotice
            }
            metadataSection
            if entry.hasTokenBreakdown {
                Divider().background(OperonPalette.borderSubtle)
                tokenBreakdownSection
            }
        }
        .operonCard(borderColor: highlighted ? OperonPalette.selectionBorder : OperonPalette.borderSubtle)
    }

    private func header(stale: Bool) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                AgentMark(agent: entry.agent, size: 22)
                Text(agentLabel(entry.agent))
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(OperonPalette.text)
                if entry.isApi {
                    badgePill(symbol: "key.fill", text: "API")
                } else if let plan = entry.plan {
                    badgePill(symbol: "creditcard", text: plan)
                }
                Spacer()
            }
            HStack(spacing: 6) {
                Image(systemName: AccountBadgeSymbol.systemName(for: entry.badge))
                    .font(.caption)
                    .foregroundStyle(entry.accentColor)
                Text(entry.name)
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                Spacer()
                if let recordedAt = entry.recordedAt {
                    let sourceText = sourceLabel(entry.source)
                    let ageText = AccountUsageFormat.relativeAge(recordedAt: recordedAt, now: nowEpoch)
                    HStack(spacing: 3) {
                        Image(systemName: "lock.shield")
                        Text(sourceText.isEmpty ? ageText : "\(sourceText) · \(ageText)")
                    }
                    .font(.caption2)
                    .foregroundStyle(stale ? OperonPalette.warning : OperonPalette.textMuted)
                }
            }
        }
    }

    private func badgePill(symbol: String, text: String) -> some View {
        HStack(spacing: 4) {
            Image(systemName: symbol).font(.caption2)
            Text(text).font(.caption.weight(.medium))
        }
        .foregroundStyle(OperonPalette.text)
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(OperonPalette.control, in: RoundedRectangle(cornerRadius: OperonRadius.control))
        .overlay {
            RoundedRectangle(cornerRadius: OperonRadius.control)
                .strokeBorder(OperonPalette.borderSubtle, lineWidth: 1)
        }
    }

    @ViewBuilder
    private func windowsSection(stale: Bool) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if !entry.buckets.isEmpty {
                ForEach(entry.buckets) { bucket in
                    windowRow(
                        pool: bucket.pool,
                        label: AccountUsageFormat.bucketLabel(bucket.label),
                        isWeekly: bucket.label.lowercased().contains("7d") || bucket.label.lowercased().contains("week"),
                        window: bucket.window,
                        stale: stale
                    )
                }
            } else {
                if let w5 = entry.fiveHour {
                    windowRow(pool: nil, label: AccountUsageFormat.bucketLabel("5h"), isWeekly: false, window: w5, stale: stale)
                }
                if let w7 = entry.sevenDay {
                    windowRow(pool: nil, label: AccountUsageFormat.bucketLabel("7d"), isWeekly: true, window: w7, stale: stale)
                }
            }
            if stale {
                Label("古い値の可能性があります。", systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.warning)
            }
            if let remaining = entry.remainingPercent(at: nowEpoch),
               remaining <= AccountUsageMetrics.dangerRemainingPercent,
               entry.hasAlternative {
                Label("上限が近いです。リセットを待つか、別のアカウントでセッションを起動できます。", systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.warning)
            }
        }
    }

    private func windowRow(pool: String?, label: String, isWeekly: Bool, window: RemoteUsageWindow, stale: Bool) -> some View {
        let used = window.effectiveUsedPercent(at: nowEpoch)
        let remaining = window.remainingPercent(at: nowEpoch)
        let color = OperonPalette.usageColor(remaining: remaining, stale: stale)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 5) {
                if let pool {
                    PoolAgentMarks(pool: pool, size: 13)
                    Text("\(pool) ·")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                }
                Image(systemName: isWeekly ? "calendar" : "clock")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                Text(label)
                    .font(.caption)
                    .foregroundStyle(OperonPalette.text)
                Spacer()
                Text("残り \(Int(remaining.rounded()))%（使用 \(Int(used.rounded()))%）")
                    .font(.caption.weight(.semibold))
                    .monospacedDigit()
                    .foregroundStyle(color)
            }
            GeometryReader { proxy in
                ZStack(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 3.5)
                        .fill(OperonPalette.borderSubtle)
                    RoundedRectangle(cornerRadius: 3.5)
                        .fill(color)
                        .frame(width: max(0, proxy.size.width * CGFloat(remaining / 100.0)))
                }
            }
            .frame(height: 7)
            .accessibilityHidden(true)
            HStack(spacing: 4) {
                Image(systemName: "arrow.clockwise").font(.caption2)
                if let resetsAt = window.resetsAt {
                    Text(AccountUsageFormat.detailedReset(resetsAt: resetsAt, now: nowEpoch))
                } else {
                    Text("リセット時刻なし")
                }
            }
            .font(.caption2)
            .monospacedDigit()
            .foregroundStyle(OperonPalette.textMuted)
        }
    }

    @ViewBuilder
    private var missingLimitsNotice: some View {
        if entry.telemetryHint == "statusline_user_owned" && entry.reportsUsage {
            Label(
                "既存の StatusLine を保持しているため、リアルタイム残量とリセット時刻を取得できていません。",
                systemImage: "exclamationmark.triangle"
            )
            .font(.caption)
            .foregroundStyle(OperonPalette.warning)
        } else if entry.telemetryHint == "hooks_disabled" {
            Text("CLI フックが無効なため、リアルタイム残量を取得できていません。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
        } else if entry.canonicalAgent == "codex" && entry.plan == "Business" {
            Text("Business プランのログには残量パーセンテージが含まれないため、下にローカル集計のトークン量を表示しています。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
        } else if !entry.reportsUsage {
            Text("この CLI は残り使用量とリセット時刻を報告しないため、表示できません。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
        } else {
            Text("使用量はまだ報告されていません。このアカウントのセッションが 1 回応答すると表示されます。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
        }
    }

    @ViewBuilder
    private var metadataSection: some View {
        VStack(alignment: .leading, spacing: 4) {
            if entry.limitReached {
                Label("利用上限に達しています。", systemImage: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.danger)
            }
            if let extra = entry.extraUsage {
                Text(extra
                     ? String(localized: "追加使用: オン（上限後は従量課金で継続）")
                     : String(localized: "追加使用: オフ（上限に達すると次のリセットまで停止）"))
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
            }
            if let credits = entry.credits {
                switch credits {
                case .unlimited:
                    Text("クレジット: 無制限")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                case .balance(let milli):
                    Text("クレジット残高: \(AccountUsageFormat.usd(milliUsd: milli))")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(OperonPalette.textMuted)
                case .available:
                    Text("クレジット: あり（上限後も利用可）")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                }
            }
            if entry.isApi {
                Text("API キー課金: プランの上限はなく、使った分だけ請求されます。")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                if let cost = entry.apiCostMilliUsd {
                    Text("開いているセッションの推定コスト: \(AccountUsageFormat.usd(milliUsd: cost))")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(OperonPalette.text)
                }
            }
        }
    }

    private var tokenBreakdownSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("ローカルログ集計トークン")
                .font(.caption.weight(.semibold))
                .foregroundStyle(OperonPalette.textMuted)
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 6) {
                GridRow {
                    Text("期間")
                    Text("入力 / 出力")
                    Text("キャッシュ").gridColumnAlignment(.trailing)
                    Text(entry.isApi ? String(localized: "推定コスト") : String(localized: "API 換算")).gridColumnAlignment(.trailing)
                }
                .font(.caption2)
                .foregroundStyle(OperonPalette.textMuted)

                if let tokens = entry.providerTokens {
                    if !tokens.last5h.isEmpty {
                        tokenRow(label: "直近 5 時間", symbol: "clock", window: tokens.last5h)
                    }
                    if !tokens.last24h.isEmpty {
                        tokenRow(label: "直近 24 時間", symbol: "clock.arrow.circlepath", window: tokens.last24h)
                    }
                    if !tokens.last7d.isEmpty {
                        tokenRow(label: "直近 7 日間", symbol: "calendar", window: tokens.last7d)
                    }
                }
                if entry.activeSessions > 0 && entry.activeTokens > 0 {
                    GridRow {
                        HStack(spacing: 4) {
                            Image(systemName: "play.circle.fill")
                                .font(.caption2)
                                .foregroundStyle(OperonPalette.success)
                            Text("実行中 \(entry.activeSessions)")
                                .foregroundStyle(OperonPalette.textMuted)
                        }
                        Text(AccountUsageFormat.compactTokens(entry.activeTokens))
                            .monospacedDigit()
                            .foregroundStyle(OperonPalette.text)
                        Text("—")
                            .foregroundStyle(OperonPalette.textMuted)
                        Text(entry.activeCostMilliUsd > 0 ? AccountUsageFormat.usd(milliUsd: entry.activeCostMilliUsd) : "—")
                            .monospacedDigit()
                            .foregroundStyle(entry.activeCostMilliUsd > 0 ? OperonPalette.text : OperonPalette.textMuted)
                    }
                    .font(.caption)
                }
            }
        }
    }

    private func tokenRow(label: LocalizedStringKey, symbol: String, window: RemoteTokenWindow) -> some View {
        GridRow {
            HStack(spacing: 4) {
                Image(systemName: symbol).font(.caption2)
                Text(label)
            }
            .foregroundStyle(OperonPalette.textMuted)
            Text("\(AccountUsageFormat.compactTokens(window.inputTokens)) / \(AccountUsageFormat.compactTokens(window.outputTokens))")
                .monospacedDigit()
                .foregroundStyle(OperonPalette.text)
            if let cache = window.cacheHitPercent {
                Text("\(cache)%")
                    .monospacedDigit()
                    .foregroundStyle(cache >= 75 ? OperonPalette.success : OperonPalette.textMuted)
            } else {
                Text("—").foregroundStyle(OperonPalette.textMuted)
            }
            Text(window.costMilliUsd > 0 ? AccountUsageFormat.usd(milliUsd: window.costMilliUsd) : "—")
                .monospacedDigit()
                .foregroundStyle(window.costMilliUsd > 0 ? OperonPalette.text : OperonPalette.textMuted)
        }
        .font(.caption)
    }

    private func sourceLabel(_ source: String?) -> String {
        switch source {
        case "statusline": return "StatusLine"
        case "codex_log": return String(localized: "Codex ログ")
        default: return ""
        }
    }
}

/// Compact usage summary placed under each CLI row in ProjectView's New Session
/// section and at the top of LaunchModelSheet.
struct AgentLaunchUsageSubtitle: View {
    let entries: [RemoteAccountUsageEntry]

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { tick in
            let nowEpoch = UInt64(max(0, tick.date.timeIntervalSince1970))
            VStack(alignment: .leading, spacing: 2) {
                ForEach(entries) { entry in
                    line(for: entry, nowEpoch: nowEpoch)
                }
            }
        }
    }

    private func line(for entry: RemoteAccountUsageEntry, nowEpoch: UInt64) -> some View {
        let stale = entry.isStale(at: nowEpoch)
        let worstRemaining = entry.remainingPercent(at: nowEpoch)
        let ink = worstRemaining.map { OperonPalette.usageColor(remaining: $0, stale: stale) } ?? OperonPalette.textMuted
        return Text(summaryText(for: entry, nowEpoch: nowEpoch, showName: entries.count > 1))
            .font(.caption)
            .monospacedDigit()
            .foregroundStyle(ink)
            .lineLimit(2)
    }

    private func summaryText(for entry: RemoteAccountUsageEntry, nowEpoch: UInt64, showName: Bool) -> String {
        var parts: [String] = []
        if showName {
            parts.append(entry.name)
        }
        if entry.isApi {
            parts.append("API")
        } else if let plan = entry.plan {
            parts.append(plan)
        }
        if let w5 = entry.fiveHour {
            let pct = Int(w5.remainingPercent(at: nowEpoch).rounded())
            if let resetsAt = w5.resetsAt, resetsAt > nowEpoch {
                let reset = AccountUsageFormat.compactReset(resetsAt: resetsAt, now: nowEpoch, isWeekly: false)
                parts.append(String(localized: "5h 残\(pct)%（↻\(reset)）"))
            } else {
                parts.append(String(localized: "5h 残\(pct)%"))
            }
        }
        if let w7 = entry.sevenDay {
            let pct = Int(w7.remainingPercent(at: nowEpoch).rounded())
            if let resetsAt = w7.resetsAt, resetsAt > nowEpoch {
                let reset = AccountUsageFormat.compactReset(resetsAt: resetsAt, now: nowEpoch, isWeekly: true)
                parts.append(String(localized: "7d 残\(pct)%（↻\(reset)）"))
            } else {
                parts.append(String(localized: "7d 残\(pct)%"))
            }
        }
        if entry.fiveHour == nil && entry.sevenDay == nil {
            if let cost = entry.apiCostMilliUsd {
                parts.append(AccountUsageFormat.usd(milliUsd: cost))
            } else if let recent = entry.recentTokensLabeled() {
                parts.append(AccountUsageFormat.labeledTokensChip(period: recent.period, tokens: recent.tokens))
            }
        }
        return parts.joined(separator: " · ")
    }
}
