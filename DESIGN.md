---
version: alpha
name: Operon
description: >-
  The design system for Operon, a local-first macOS workspace for
  coding-agent sessions. Three themes — Dark, Light, and a high-contrast dark —
  share one set of semantic roles, so a colour is chosen by what it means and
  the theme decides what it looks like.
omitted:
  - section: components
    reason: >-
      Components are egui immediate-mode calls rather than a component library,
      so there is nothing stable to reference by name. The roles below are what
      a call site actually picks from.
colors:
  # Brand. These four name the identity; every role below is mixed from them or
  # from the neutral ramp, and each theme re-mixes them for its own surfaces.
  primary: "#FF9438"
  secondary: "#78AFFF"
  tertiary: "#37D2A1"
  neutral: "#1B1B1B"

  # ---- Dark: the default theme ----
  dark-window: "#1B1B1B"
  dark-panel: "#1B1B1B"
  dark-raised: "#191919"
  dark-card: "#1E1E1E"
  dark-inset: "#0A0A0A"
  dark-row-selected: "#383838"
  dark-scrim: "#000000DC"
  dark-on-scrim: "#FFBE5A"
  dark-control: "#3C3C3C"
  dark-control-hovered: "#464646"
  dark-control-active: "#373737"
  dark-selection: "#383838"
  dark-selection-border: "#DCDCDC"
  dark-border-subtle: "#3C3C3C"
  dark-border: "#767676"
  dark-border-strong: "#FFFFFF"
  dark-text-strong: "#F2F2F2"
  dark-text: "#CDCDCD"
  dark-text-muted: "#A0A0A0"
  dark-text-faint: "#999999"
  dark-branch: "#C8C8C8"
  dark-link: "#5AAAFF"
  dark-code-bg: "#404040"
  dark-accent: "#FF9438"
  dark-accent-text: "#FF9438"
  dark-accent-soft: "#FFBE5A"
  dark-on-accent: "#1A1004"
  dark-info: "#78AFFF"
  dark-success: "#37D2A1"
  dark-calm: "#7EC4B0"
  dark-warning: "#F6BB37"
  dark-danger: "#EE6666"
  dark-sand: "#B49678"
  dark-diff-added-bg: "#10281C"
  dark-diff-added: "#5AD79B"
  dark-diff-removed-bg: "#2E1618"
  dark-diff-removed: "#FF8A85"
  dark-diff-added-emphasis: "#1A5138"
  dark-diff-removed-emphasis: "#722D31"
  dark-agent-codex: "#30B8A7"
  dark-agent-claude: "#DE7748"
  dark-agent-antigravity: "#6996F4"
  dark-agent-opencode: "#E6B450"
  dark-agent-grok: "#A78BFA"
  dark-agent-unknown: "#92929E"
  dark-terminal-bg: "#0A0C10"
  dark-terminal-border: "#2D313A"
  dark-terminal-fg: "#CED4DE"
  dark-ansi-black: "#7B8494"
  dark-ansi-red: "#EE6666"
  dark-ansi-green: "#37D2A1"
  dark-ansi-yellow: "#F6BB37"
  dark-ansi-blue: "#78AFFF"
  dark-ansi-magenta: "#C184FC"
  dark-ansi-cyan: "#3ACDDE"
  dark-ansi-white: "#CED4DE"
  dark-ansi-bright-black: "#A6AEBC"
  dark-ansi-bright-red: "#FF8080"
  dark-ansi-bright-green: "#68E8B1"
  dark-ansi-bright-yellow: "#FFD261"
  dark-ansi-bright-blue: "#97C4FF"
  dark-ansi-bright-magenta: "#D5A8FF"
  dark-ansi-bright-cyan: "#64E1EF"
  dark-ansi-bright-white: "#F5F7FA"

  # ---- Light ----
  light-window: "#FAF9F7"
  light-panel: "#F7F5F2"
  light-raised: "#FFFFFF"
  light-card: "#EFECE6"
  light-inset: "#FFFFFF"
  light-row-selected: "#B4D6FA"
  light-scrim: "#000000C8"
  light-on-scrim: "#FFCD82"
  light-control: "#E6E2DB"
  light-control-hovered: "#DCD7CF"
  light-control-active: "#CFC9C0"
  light-selection: "#B4D6FA"
  light-selection-border: "#00537D"
  light-border-subtle: "#DCD7CF"
  light-border: "#877F72"
  light-border-strong: "#1A1C1E"
  light-text-strong: "#0F1113"
  light-text: "#24282C"
  light-text-muted: "#565C63"
  light-text-faint: "#5F656C"
  light-branch: "#1D4E98"
  light-link: "#1F5FBF"
  light-code-bg: "#ECE8E1"
  light-accent: "#E1701A"
  light-accent-text: "#A9490F"
  light-accent-soft: "#8A5310"
  light-on-accent: "#FFFCF8"
  light-info: "#1F5FBF"
  light-success: "#0B704F"
  light-calm: "#2E6A5A"
  light-warning: "#855C00"
  light-danger: "#B3261E"
  light-sand: "#7A5A34"
  light-diff-added-bg: "#DDF3E4"
  light-diff-added: "#0B6E3F"
  light-diff-removed-bg: "#FBE3E2"
  light-diff-removed: "#A62019"
  light-diff-added-emphasis: "#85CF9D"
  light-diff-removed-emphasis: "#F3A5A0"
  light-agent-codex: "#0D6E64"
  light-agent-claude: "#A6441B"
  light-agent-antigravity: "#2B4EBA"
  light-agent-opencode: "#8A5A00"
  light-agent-grok: "#5B3FC4"
  light-agent-unknown: "#545460"
  light-terminal-bg: "#FCFBF8"
  light-terminal-border: "#D5CFC6"
  light-terminal-fg: "#24282C"
  light-ansi-black: "#2B3036"
  light-ansi-red: "#B3261E"
  light-ansi-green: "#0B704F"
  light-ansi-yellow: "#855C00"
  light-ansi-blue: "#1F5FBF"
  light-ansi-magenta: "#783D9E"
  light-ansi-cyan: "#0D6975"
  light-ansi-white: "#565C63"
  light-ansi-bright-black: "#4A5057"
  light-ansi-bright-red: "#9B1E18"
  light-ansi-bright-green: "#095F43"
  light-ansi-bright-yellow: "#714E00"
  light-ansi-bright-blue: "#1950A3"
  light-ansi-bright-magenta: "#663288"
  light-ansi-bright-cyan: "#0B5A64"
  light-ansi-bright-white: "#1A1C1E"

  # ---- High contrast (dark) ----
  contrast-window: "#0C0D0F"
  contrast-panel: "#141416"
  contrast-raised: "#1C1D21"
  contrast-card: "#222328"
  contrast-inset: "#040507"
  contrast-row-selected: "#0A6E96"
  contrast-scrim: "#000000EB"
  contrast-on-scrim: "#FFD08A"
  contrast-control: "#33363D"
  contrast-control-hovered: "#3E424B"
  contrast-control-active: "#2A2D34"
  contrast-selection: "#0A6E96"
  contrast-selection-border: "#DCEEFF"
  contrast-border-subtle: "#4A4F5A"
  contrast-border: "#7A8290"
  contrast-border-strong: "#FFFFFF"
  contrast-text-strong: "#FFFFFF"
  contrast-text: "#F5F7FA"
  contrast-text-muted: "#D6DAE0"
  contrast-text-faint: "#A9AFB8"
  contrast-branch: "#B4D2FF"
  contrast-link: "#8CC4FF"
  contrast-code-bg: "#2A2E36"
  contrast-accent: "#FFA45C"
  contrast-accent-text: "#FFB26E"
  contrast-accent-soft: "#FFD08A"
  contrast-on-accent: "#100A02"
  contrast-info: "#A6C8FF"
  contrast-success: "#5BE8BE"
  contrast-calm: "#A0D8C8"
  contrast-warning: "#FFD35C"
  contrast-danger: "#FF8A8A"
  contrast-sand: "#D6BA98"
  contrast-diff-added-bg: "#0B3324"
  contrast-diff-added: "#7EEEBC"
  contrast-diff-removed-bg: "#3A1A1C"
  contrast-diff-removed: "#FFA8A4"
  contrast-diff-added-emphasis: "#136E4A"
  contrast-diff-removed-emphasis: "#7D3236"
  contrast-agent-codex: "#5EDCCC"
  contrast-agent-claude: "#FF9E6E"
  contrast-agent-antigravity: "#96B8FF"
  contrast-agent-opencode: "#FFD27A"
  contrast-agent-grok: "#C9B8FF"
  contrast-agent-unknown: "#BEBECA"
  contrast-terminal-bg: "#040507"
  contrast-terminal-border: "#606876"
  contrast-terminal-fg: "#F5F7FA"
  contrast-ansi-black: "#7E8696"
  contrast-ansi-red: "#FF8A8A"
  contrast-ansi-green: "#5BE8BE"
  contrast-ansi-yellow: "#FFD35C"
  contrast-ansi-blue: "#A6C8FF"
  contrast-ansi-magenta: "#D6A8FF"
  contrast-ansi-cyan: "#78E2F0"
  contrast-ansi-white: "#F5F7FA"
  contrast-ansi-bright-black: "#A8B0BE"
  contrast-ansi-bright-red: "#FFB4B4"
  contrast-ansi-bright-green: "#96F5D6"
  contrast-ansi-bright-yellow: "#FFE494"
  contrast-ansi-bright-blue: "#C8DEFF"
  contrast-ansi-bright-magenta: "#E8CAFF"
  contrast-ansi-bright-cyan: "#AAF0FA"
  contrast-ansi-bright-white: "#FFFFFF"
typography:
  display:
    fontFamily: Sarasa UI J
    fontSize: 38px
    fontWeight: 400
    lineHeight: 1.1
  title:
    fontFamily: Sarasa UI J
    fontSize: 24px
    fontWeight: 600
    lineHeight: 1.25
  heading:
    fontFamily: Sarasa UI J
    fontSize: 20px
    fontWeight: 600
    lineHeight: 1.3
  metric:
    fontFamily: Sarasa UI J
    fontSize: 28px
    fontWeight: 400
    lineHeight: 1.1
  section:
    fontFamily: Sarasa UI J
    fontSize: 15px
    fontWeight: 600
    lineHeight: 1.35
  action:
    fontFamily: Sarasa UI J
    fontSize: 15px
    fontWeight: 600
    lineHeight: 1.3
  control:
    fontFamily: Sarasa UI J
    fontSize: 13.5px
    fontWeight: 400
    lineHeight: 1.3
  body-lg:
    fontFamily: Sarasa UI J
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.5
  body:
    fontFamily: Sarasa UI J
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: Sarasa UI J
    fontSize: 12.5px
    fontWeight: 400
    lineHeight: 1.4
  caption:
    fontFamily: Sarasa UI J
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.4
  chip:
    fontFamily: Sarasa UI J
    fontSize: 11.5px
    fontWeight: 400
    lineHeight: 1.3
  terminal:
    fontFamily: Sarasa Mono J
    fontSize: 15px
    fontWeight: 400
    lineHeight: 1.0
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 18px
  xl: 26px
  gutter: 10px
  page-gutter: 26px
  control-height: 28px
  control-height-small: 24px
  toolbar-height: 52px
  traffic-light-inset: 78px
  status-column: 104px
rounded:
  control: 6px
  card: 10px
  window: 12px
---

# Operon Design Tokens

Machine-checked token SSOT for `src/theme.rs` and typography/control-height tests in `src/tests.rs`.

The native iOS workspace uses the dark palette. The selected session uses
`dark-row-selected` (#383838) with an orange leading bar, and the active tab
uses an orange underline. The idle label uses `dark-calm` (#7EC4B0). Pair
each status colour with a label or symbol and keep the working indicator
still when Reduce Motion is on. Project accents decorate the mark and edge,
leaving the text readable with any custom colour.
