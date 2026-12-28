import OperonRemoteKit
import SwiftUI

/// Persists recently used slash commands per CLI agent (up to 4 items).
enum RecentSlashCommandsStore {
    private static let maxItems = 4

    private static func key(for agent: String) -> String {
        let normalized = agent == "agy" ? "gemini" : agent
        return "operon.recent_slash_commands.\(normalized)"
    }

    static func load(for agent: String, defaults: UserDefaults = .standard) -> [String] {
        defaults.stringArray(forKey: key(for: agent)) ?? []
    }

    static func record(_ command: String, for agent: String, defaults: UserDefaults = .standard) {
        var current = load(for: agent, defaults: defaults).filter { $0 != command }
        current.insert(command, at: 0)
        if current.count > maxItems {
            current = Array(current.prefix(maxItems))
        }
        defaults.set(current, forKey: key(for: agent))
    }
}

/// Searchable, categorized catalog of slash commands for the current CLI agent.
struct SlashCommandSheet: View {
    @Environment(\.dismiss) private var dismiss
    let agent: String
    let onSelect: (SlashCommand, _ insertOnly: Bool) -> Void

    @State private var query = ""
    @State private var selectedCategory: SlashCommandCategory?
    @State private var recentIds: [String] = []

    private var allCommands: [SlashCommand] {
        SlashCommandCatalog.commands(for: agent)
    }

    private var availableCategories: [SlashCommandCategory] {
        SlashCommandCategory.allCases.filter { category in
            allCommands.contains { $0.category == category }
        }
    }

    private var filteredCommands: [SlashCommand] {
        let searched = SlashCommandCatalog.search(query, for: agent)
        guard query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let selectedCategory else {
            return searched
        }
        return searched.filter { $0.category == selectedCategory }
    }

    private var recentCommands: [SlashCommand] {
        let byId = Dictionary(uniqueKeysWithValues: allCommands.map { ($0.id, $0) })
        return recentIds.compactMap { byId[$0] }
    }

    private var showRecentSection: Bool {
        query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && selectedCategory == nil
            && !recentCommands.isEmpty
    }

    var body: some View {
        NavigationStack {
            List {
                if showRecentSection {
                    Section("最近使った") {
                        ForEach(recentCommands) { command in
                            commandRow(command)
                        }
                    }
                    .listRowBackground(OperonPalette.bgCard)
                }

                let groups = SlashCommandCatalog.grouped(filteredCommands)
                if groups.isEmpty {
                    Text("該当するコマンドがありません。")
                        .font(.subheadline)
                        .foregroundStyle(OperonPalette.textMuted)
                        .listRowBackground(OperonPalette.bgWindow)
                } else {
                    ForEach(groups, id: \.category) { group in
                        Section(group.category.title) {
                            ForEach(group.commands) { command in
                                commandRow(command)
                            }
                        }
                        .listRowBackground(OperonPalette.bgCard)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(OperonPalette.bgWindow)
            .searchable(
                text: $query,
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "コマンド名・用途で検索（例: swarm, 圧縮）"
            )
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .safeAreaInset(edge: .top, spacing: 0) {
                if query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && availableCategories.count > 1 {
                    categoryFilterBar
                }
            }
            .navigationTitle("\(agentLabel(agent)) のコマンド")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .onAppear {
            recentIds = RecentSlashCommandsStore.load(for: agent)
        }
    }

    private var categoryFilterBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                categoryChip(title: "すべて", category: nil)
                ForEach(availableCategories) { category in
                    categoryChip(title: category.title, category: category)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
        }
        .background(OperonPalette.bgCard)
        .overlay(alignment: .bottom) {
            Divider().opacity(0.4)
        }
    }

    private func categoryChip(title: String, category: SlashCommandCategory?) -> some View {
        let active = selectedCategory == category
        return Button {
            selectedCategory = category
        } label: {
            Text(title)
                .font(.caption.weight(.semibold))
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .foregroundStyle(active ? OperonPalette.bgWindow : OperonPalette.text)
                .background(
                    active ? OperonPalette.accent : OperonPalette.bgElevated,
                    in: Capsule()
                )
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private func commandRow(_ command: SlashCommand) -> some View {
        HStack(spacing: 8) {
            Button {
                choose(command, insertOnly: false)
            } label: {
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 6) {
                        Text(command.command)
                            .font(.body.monospaced().weight(.semibold))
                            .foregroundStyle(
                                command.confirms
                                    ? OperonPalette.warning
                                    : (command.cliSpecific ? OperonPalette.accent : OperonPalette.info)
                            )
                        if command.cliSpecific {
                            badge("専用", color: OperonPalette.accent)
                        }
                        if command.takesArgument {
                            badge("入力", color: OperonPalette.info)
                        }
                        if command.opensPicker {
                            badge("一覧", color: OperonPalette.textMuted)
                        }
                        if command.confirms {
                            badge("確認", color: OperonPalette.warning)
                        }
                    }
                    HStack(spacing: 6) {
                        Text(command.label)
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(OperonPalette.text)
                        if !command.detail.isEmpty {
                            Text(command.detail)
                                .font(.caption)
                                .foregroundStyle(OperonPalette.textMuted)
                                .lineLimit(2)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 4)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(command.label)（\(command.command)）")
            .accessibilityHint(command.takesArgument ? "入力欄に挿入します" : "すぐに送信します")

            if !command.takesArgument {
                Button {
                    choose(command, insertOnly: true)
                } label: {
                    Image(systemName: "text.badge.plus")
                        .font(.body)
                        .foregroundStyle(OperonPalette.textMuted)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("入力欄に入れる")
            }
        }
    }

    private func badge(_ title: String, color: Color) -> some View {
        Text(title)
            .font(.system(size: 10, weight: .semibold))
            .foregroundStyle(color)
            .padding(.horizontal, 5)
            .padding(.vertical, 1)
            .background(color.opacity(0.14), in: Capsule())
    }

    private func choose(_ command: SlashCommand, insertOnly: Bool) {
        RecentSlashCommandsStore.record(command.id, for: agent)
        recentIds = RecentSlashCommandsStore.load(for: agent)
        dismiss()
        onSelect(command, insertOnly)
    }
}
