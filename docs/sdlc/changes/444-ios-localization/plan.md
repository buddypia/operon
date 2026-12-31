# Plan: Support Japanese, English, and Korean in the iPhone and iPad app

## Goal
1. The iPhone and iPad app (`ios/OperonRemoteApp` and `ios/OperonRemoteKit`) switches automatically among Japanese (`ja`), English (`en`), and Korean (`ko`) following the device language (falling back to `ja` for unsupported languages).
2. Shared labels match the Mac app's terminology in `src/i18n_tables.rs`, and `InfoPlist.xcstrings` localizes camera and Face ID permission prompts.
3. `ios/project.yml` drops the unsupported top-level `knownRegions` key so `xcodegen generate` runs with zero unknown-key warnings while XcodeGen preserves `developmentRegion = ja` and `knownRegions = (Base, en, ja, ko)` in `project.pbxproj`.
4. `README.md`, `README.ko.md`, `README.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md`, `docs/MANUAL.ja.md`, and `ios/README.md` reflect 3-language iOS support.

## Files that change

| File | Role |
|---|---|
| `ios/OperonRemoteApp/InfoPlist.xcstrings` | Camera and Face ID permission strings in `ja`, `en`, `ko` |
| `ios/OperonRemoteApp/Localizable.xcstrings` | App UI String Catalog (`sourceLanguage: "ja"`) with `ja`, `en`, `ko` entries |
| `ios/OperonRemoteApp/*.swift`, `ios/OperonRemoteApp/Views/*.swift` | Replace hardcoded Japanese UI copy with localized strings |
| `ios/OperonRemoteKit/Package.swift` | Set `defaultLocalization: "ja"` and bundle `Resources` |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/KitL10n.swift` | Locale resolver and String Catalog helper for `ja`/`en`/`ko` |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/Resources/Localizable.xcstrings` | Kit String Catalog for formatting, slash commands, links, and errors |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/*.swift` | Route user-facing strings through `KitL10n` |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/*.swift` | Assert `ja`/`en`/`ko` formatting and error localization |
| `ios/project.yml` | Set `options.developmentLanguage: ja` without invalid top-level `knownRegions` |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | Regenerated via `xcodegen generate` |
| `ios/README.md`, `README.md`, `README.ko.md`, `README.ja.md` | Document 3-language iPhone/iPad support |
| `docs/MANUAL.md`, `docs/MANUAL.ko.md`, `docs/MANUAL.ja.md` | Document 3-language iPhone/iPad support |
| `docs/features/settings/spec.md` | Requirement 32 documenting iOS 3-language support |
| `src/tests.rs` | `ios_175_string_catalogs_are_valid_and_aligned_with_mac_terminology` |

## Decisions
- Kept `ja` as `sourceLanguage` and fallback language to match the Mac app and Web client.
- Removed the invalid top-level `knownRegions` block from `ios/project.yml` so `xcodegen generate` emits no `Unknown key` warning; `project.pbxproj` continues to declare `en`, `ja`, and `ko` from the `.xcstrings` catalogs.
- Left `README.md` / `README.ko.md` table notes `(Japanese)` / `(일본어)` on the `ios/README.md` link because `ios/README.md` itself remains Japanese.
