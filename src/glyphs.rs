use crate::*;

/// Operon's icon vocabulary. One glyph per action, reused everywhere that
/// action appears, so each symbol only has to be learned once. Every icon-only
/// control carries the wording it replaced as hover text — an icon nobody can
/// decode is worse than the long button it saves space over.
///
/// Every glyph is drawn from Phosphor Icons (MIT), bundled as `phosphor` in the
/// proportional font chain. The previous vocabulary was assorted Unicode
/// symbols — an arrow from one block, a box-drawing mark from another, a
/// fullwidth plus — which no two faces draw at the same weight, stroke, or
/// optical size. One icon family means one stroke width across the whole app,
/// and the licence is one a shipped binary can carry.
///
/// Phosphor's codepoints sit in the private use area, so they resolve from that
/// face alone: a name that is not in `egui_phosphor::regular` renders as a
/// blank box. `every_icon_resolves_from_the_bundled_icon_font` holds that.
pub(crate) const ICON_REFRESH: &str = icons::ARROWS_CLOCKWISE;
pub(crate) const ICON_OPEN_EXTERNAL: &str = icons::ARROW_SQUARE_OUT;
pub(crate) const ICON_SHOW: &str = icons::TERMINAL_WINDOW;
pub(crate) const ICON_COPY: &str = icons::COPY;
pub(crate) const ICON_PASTE: &str = icons::CLIPBOARD;
pub(crate) const ICON_START: &str = icons::PLAY;
pub(crate) const ICON_STOP: &str = icons::STOP;
pub(crate) const ICON_CLOSE: &str = icons::X;
pub(crate) const ICON_RESUME: &str = icons::ARROW_COUNTER_CLOCKWISE;
pub(crate) const ICON_RESTORE: &str = icons::ARROWS_LEFT_RIGHT;
pub(crate) const ICON_ADD: &str = icons::PLUS;
pub(crate) const ICON_SETTINGS: &str = icons::GEAR;
pub(crate) const ICON_SEARCH: &str = icons::MAGNIFYING_GLASS;
pub(crate) const ICON_PROJECT: &str = icons::FOLDER;
pub(crate) const ICON_BRANCH: &str = icons::GIT_BRANCH;
pub(crate) const ICON_BACK: &str = icons::ARROW_LEFT;
pub(crate) const ICON_DEPENDS_ON: &str = icons::ARROW_LEFT;
pub(crate) const ICON_DISCLOSURE_OPEN: &str = icons::CARET_DOWN;
pub(crate) const ICON_DISCLOSURE_CLOSED: &str = icons::CARET_RIGHT;
pub(crate) const ICON_AVAILABLE: &str = icons::CHECK;
pub(crate) const ICON_UNAVAILABLE: &str = icons::X;
pub(crate) const ICON_SKILL: &str = icons::SPARKLE;
pub(crate) const ICON_NOTICE: &str = icons::INFO;
/// Account profile badges, lock, and login icons.
pub(crate) const ICON_ACCOUNT_USER: &str = icons::USER;
pub(crate) const ICON_ACCOUNT_WORK: &str = icons::BRIEFCASE;
pub(crate) const ICON_ACCOUNT_PERSONAL: &str = icons::HOUSE;
pub(crate) const ICON_ACCOUNT_API: &str = icons::KEY;
pub(crate) const ICON_ACCOUNT_TEAM: &str = icons::USERS;
pub(crate) const ICON_ACCOUNT_STAR: &str = icons::STAR;
pub(crate) const ICON_ACCOUNT_SHIELD: &str = icons::SHIELD;
pub(crate) const ICON_LOCK: &str = icons::LOCK_SIMPLE;
pub(crate) const ICON_LOGIN: &str = icons::SIGN_IN;

/// The editor's own marks. A file gets one of three faces — plain text,
/// Markdown, or source — because that is the distinction a person makes when
/// they scan a project tree, and no more: a per-extension icon set would be a
/// vocabulary nobody could finish and nobody asked for.
pub(crate) const ICON_FILE: &str = icons::FILE_TEXT;
pub(crate) const ICON_FILE_MARKDOWN: &str = icons::FILE_MD;
pub(crate) const ICON_FILE_CODE: &str = icons::FILE_CODE;
pub(crate) const ICON_WEB: &str = icons::GLOBE;
pub(crate) const ICON_IMAGE: &str = icons::IMAGE;
pub(crate) const ICON_VIDEO: &str = icons::FILM_STRIP;
pub(crate) const ICON_AUDIO: &str = icons::SPEAKER_HIGH;
pub(crate) const ICON_FOLDER_CLOSED: &str = icons::FOLDER;
pub(crate) const ICON_FOLDER_OPEN: &str = icons::FOLDER_OPEN;
/// The folder above the one listed, in the folder picker.
pub(crate) const ICON_PARENT_FOLDER: &str = icons::ARROW_UP;
/// The folder picker's history and order (change 328).
pub(crate) const ICON_HISTORY_BACK: &str = icons::CARET_LEFT;
pub(crate) const ICON_HISTORY_FORWARD: &str = icons::CARET_RIGHT;
pub(crate) const ICON_SORT_ASCENDING: &str = icons::CARET_UP;
pub(crate) const ICON_SORT_DESCENDING: &str = icons::CARET_DOWN;
/// The folder picker's usual places.
pub(crate) const ICON_PLACE_HOME: &str = icons::HOUSE;
pub(crate) const ICON_PLACE_DESKTOP: &str = icons::DESKTOP;
pub(crate) const ICON_PLACE_DOCUMENTS: &str = icons::FILE_TEXT;
pub(crate) const ICON_PLACE_DOWNLOADS: &str = icons::DOWNLOAD_SIMPLE;
pub(crate) const ICON_EDIT: &str = icons::PENCIL_SIMPLE;
pub(crate) const ICON_PREVIEW: &str = icons::EYE;
pub(crate) const ICON_DIFF: &str = icons::GIT_DIFF;
/// The 注釈 view: who last changed each line (change 307).
pub(crate) const ICON_ANNOTATE: &str = icons::USER_LIST;
/// 前の変更 / 次の変更 in a diff, as an IDE's change navigation draws them.
pub(crate) const ICON_CHANGE_PREVIOUS: &str = icons::ARROW_UP;
pub(crate) const ICON_CHANGE_NEXT: &str = icons::ARROW_DOWN;
pub(crate) const ICON_SAVE: &str = icons::FLOPPY_DISK;
/// A file the change creates, and one it deletes. A file it merely edits keeps
/// `ICON_FILE`: a modified file is still just a file, and inventing a fourth
/// mark for it would say less than the `+12 −3` already beside the name.
pub(crate) const ICON_FILE_ADDED: &str = icons::FILE_PLUS;
pub(crate) const ICON_FILE_REMOVED: &str = icons::FILE_MINUS;
/// A checklist item in rendered Markdown, done and not done. These are the one
/// place a mark stands in for text the author actually wrote — `[x]` and `[ ]`
/// — and they earn it because a checklist is the shape an agent's plan comes
/// in, and a page of literal brackets is the raw syntax the rendered view
/// exists to replace. A square rather than a circle: a circle is this app's
/// enclosure for a status, and a step somebody has to do is not a status.
pub(crate) const ICON_TASK_DONE: &str = icons::CHECK_SQUARE;
pub(crate) const ICON_TASK_TODO: &str = icons::SQUARE;
/// Edits that are in the editor but not yet on disk. A ring rather than
/// Phosphor's `dot` for the reason the status marks give: at the size a tab is
/// drawn, a dot is a smudge and a ring is a shape.
pub(crate) const ICON_UNSAVED: &str = icons::CIRCLE;
/// A state that needs the person: an agent stopped on a question, or work that
/// cannot start.
pub(crate) const ICON_ATTENTION: &str = icons::WARNING;
/// The phones and tablets connected to this Mac.
pub(crate) const ICON_REMOTE: &str = icons::DEVICE_MOBILE;
pub(crate) const ICON_PENDING: &str = icons::HOURGLASS_MEDIUM;

/// The marks a status chip leads with. A status is not an action, so none of
/// these is a bare action: a circle or circular arrows give the mark its
/// status enclosure, with pause, check, cross or minus distinguishing states.
/// That keeps a chip from reading as a button in the same row, and it survives being the wrong colour for a person who cannot use the
/// colour to tell running from idle.
///
/// Phosphor's own `dot` is not one of these: its ink is three pixels across at
/// the size a chip is drawn, which is a smudge rather than a state.
pub(crate) const ICON_STATUS_RUNNING: &str = icons::ARROWS_CLOCKWISE;
pub(crate) const ICON_STATUS_IDLE: &str = icons::PAUSE_CIRCLE;
/// Idle with no request yet (change 308): a ring holding a dot, the chip form
/// of `StatusMark::Dot`. Its dot is filled and its ring is the enclosure, so
/// it does not smudge the way the bare `dot` above does.
pub(crate) const ICON_STATUS_NOT_STARTED: &str = icons::RECORD;
pub(crate) const ICON_STATUS_STARTING: &str = icons::POWER;
pub(crate) const ICON_STATUS_QUEUED: &str = icons::PLAY_CIRCLE;
pub(crate) const ICON_STATUS_DONE: &str = icons::CHECK_CIRCLE;
pub(crate) const ICON_STATUS_FAILED: &str = icons::X_CIRCLE;
pub(crate) const ICON_STATUS_LOST: &str = icons::MINUS_CIRCLE;
pub(crate) const ICON_STATUS_UNKNOWN: &str = icons::QUESTION;
/// The main working tree and the worktrees added beside it.
pub(crate) const ICON_TREE_MAIN: &str = icons::HOUSE;
pub(crate) const ICON_TREE_EXTRA: &str = icons::FOLDER_SIMPLE;
/// The rest of what a row can do. Every action behind it is either rare or
/// irreversible, which is the only reason to spend a second click on one — the
/// actions a person reaches for while scanning stay on the row itself.
pub(crate) const ICON_MORE: &str = icons::DOTS_THREE;

/// Drag handle grip on draggable tabs and panels.
pub(crate) const ICON_DRAG_HANDLE: &str = icons::DOTS_SIX_VERTICAL;

/// A note a person wrote against a line of a diff. It marks the line in the
/// review pane and counts the set in the footer, which is two places, which is
/// why it is a constant rather than a glyph at a call site.
pub(crate) const ICON_COMMENT: &str = icons::CHAT_TEXT;

/// Stepping backwards and forwards through the places a search found. Two
/// marks rather than words, because they sit on a bar that is one row.
pub(crate) const ICON_PREVIOUS: &str = icons::CARET_UP;
pub(crate) const ICON_NEXT: &str = icons::CARET_DOWN;
/// The ナレッジ tab, and a knowledge entry kept by hand (change 157).
pub(crate) const ICON_KNOWLEDGE: &str = icons::LIGHTBULB;
pub(crate) const ICON_PIN: &str = icons::PUSH_PIN;
/// 「ピン留めを外す」 in a session's menu (change 331).
pub(crate) const ICON_UNPIN: &str = icons::PUSH_PIN_SLASH;
/// Marks a session unread again: a message not opened yet.
pub(crate) const ICON_MARK_UNREAD: &str = icons::ENVELOPE_SIMPLE;
/// 「プロジェクトへ移動」: a session going to another project (change 331).
pub(crate) const ICON_MOVE: &str = icons::ARROW_BEND_UP_RIGHT;
/// 「サイドパネルを表示」.
pub(crate) const ICON_PANEL_SHOW: &str = icons::SIDEBAR;
/// 「パネルの配置を変更」.
pub(crate) const ICON_PANEL_PLACEMENT: &str = icons::SIDEBAR_SIMPLE;
/// The 「未分類」 group, where sessions without a project wait (change 331).
pub(crate) const ICON_UNSORTED: &str = icons::TRAY;
/// 「プロジェクトを追加…」 (change 331).
pub(crate) const ICON_ADD_PROJECT: &str = icons::FOLDER_PLUS;
/// 「フォルダなしでプロジェクトを作成…」 (change 410).
pub(crate) const ICON_ADD_PATHLESS_PROJECT: &str = icons::FOLDER_DASHED;
/// 「プロジェクトを削除…」, drawn in the danger colour (change 331).
pub(crate) const ICON_DELETE: &str = icons::TRASH;
/// A project group's heading and its 「グループへ移動」 entries (change 353).
pub(crate) const ICON_GROUP: &str = icons::FOLDERS;
/// 「グループを作成」 (change 353).
pub(crate) const ICON_ADD_GROUP: &str = icons::FOLDER_SIMPLE_PLUS;
/// 「アイコンと色を変更…」 (change 406).
pub(crate) const ICON_APPEARANCE: &str = icons::PALETTE;
/// 「全体を表示」 on the knowledge map: fit every point in view.
pub(crate) const ICON_FIT: &str = icons::ARROWS_OUT;
/// Semantic marks for usage windows, tokens, prompt cache, cost, plan tier,
/// quota gauge, and passive local-only telemetry source.
pub(crate) const ICON_WINDOW_5H: &str = icons::CLOCK_COUNTDOWN;
pub(crate) const ICON_WINDOW_24H: &str = icons::CLOCK;
pub(crate) const ICON_WINDOW_7D: &str = icons::CALENDAR_DOTS;
pub(crate) const ICON_TOKENS: &str = icons::COINS;
pub(crate) const ICON_CACHE: &str = icons::LIGHTNING;
pub(crate) const ICON_COST: &str = icons::CURRENCY_CIRCLE_DOLLAR;
pub(crate) const ICON_PLAN: &str = icons::CROWN_SIMPLE;
pub(crate) const ICON_QUOTA: &str = icons::GAUGE;
pub(crate) const ICON_LOCAL_SAFE: &str = icons::SHIELD_CHECK;
pub(crate) const ICON_SPLIT: &str = icons::SPLIT_HORIZONTAL;
#[allow(dead_code)]
pub(crate) const ICON_BROWSER: &str = icons::COMPASS;
#[allow(dead_code)]
pub(crate) const ICON_PDF: &str = icons::FILE_PDF;
#[allow(dead_code)]
pub(crate) const ICON_ARCHIVE: &str = icons::FILE_ARCHIVE;
#[allow(dead_code)]
pub(crate) const ICON_TABLE: &str = icons::TABLE;
#[allow(dead_code)]
pub(crate) const ICON_HEX: &str = icons::BINARY;
#[allow(dead_code)]
pub(crate) const ICON_FORWARD: &str = icons::ARROW_RIGHT;
#[allow(dead_code)]
pub(crate) const ICON_ZOOM_IN: &str = icons::MAGNIFYING_GLASS_PLUS;
#[allow(dead_code)]
pub(crate) const ICON_ZOOM_OUT: &str = icons::MAGNIFYING_GLASS_MINUS;
#[allow(dead_code)]
pub(crate) const ICON_PAUSE: &str = icons::PAUSE;
#[allow(dead_code)]
pub(crate) const ICON_SVG: &str = icons::FILE_SVG;
#[allow(dead_code)]
pub(crate) const ICON_TREE_DATA: &str = icons::TREE_STRUCTURE;

/// The whole vocabulary, so a test can check it rather than trusting that every
/// name above happens to be spelled the way Phosphor spells it. A glyph missing
/// from the font is a blank box at runtime and nothing at compile time.
#[cfg(test)]
pub(crate) const ICON_VOCABULARY: &[(&str, &str)] = &[
    ("ICON_MARK_UNREAD", ICON_MARK_UNREAD),
    ("ICON_COMMENT", ICON_COMMENT),
    ("ICON_PREVIOUS", ICON_PREVIOUS),
    ("ICON_NEXT", ICON_NEXT),
    ("ICON_REFRESH", ICON_REFRESH),
    ("ICON_OPEN_EXTERNAL", ICON_OPEN_EXTERNAL),
    ("ICON_SHOW", ICON_SHOW),
    ("ICON_COPY", ICON_COPY),
    ("ICON_PASTE", ICON_PASTE),
    ("ICON_START", ICON_START),
    ("ICON_STOP", ICON_STOP),
    ("ICON_CLOSE", ICON_CLOSE),
    ("ICON_RESUME", ICON_RESUME),
    ("ICON_RESTORE", ICON_RESTORE),
    ("ICON_ADD", ICON_ADD),
    ("ICON_SETTINGS", ICON_SETTINGS),
    ("ICON_SEARCH", ICON_SEARCH),
    ("ICON_PROJECT", ICON_PROJECT),
    ("ICON_BRANCH", ICON_BRANCH),
    ("ICON_BACK", ICON_BACK),
    ("ICON_DEPENDS_ON", ICON_DEPENDS_ON),
    ("ICON_DISCLOSURE_OPEN", ICON_DISCLOSURE_OPEN),
    ("ICON_DISCLOSURE_CLOSED", ICON_DISCLOSURE_CLOSED),
    ("ICON_AVAILABLE", ICON_AVAILABLE),
    ("ICON_UNAVAILABLE", ICON_UNAVAILABLE),
    ("ICON_SKILL", ICON_SKILL),
    ("ICON_NOTICE", ICON_NOTICE),
    ("ICON_ACCOUNT_USER", ICON_ACCOUNT_USER),
    ("ICON_ACCOUNT_WORK", ICON_ACCOUNT_WORK),
    ("ICON_ACCOUNT_PERSONAL", ICON_ACCOUNT_PERSONAL),
    ("ICON_ACCOUNT_API", ICON_ACCOUNT_API),
    ("ICON_ACCOUNT_TEAM", ICON_ACCOUNT_TEAM),
    ("ICON_ACCOUNT_STAR", ICON_ACCOUNT_STAR),
    ("ICON_ACCOUNT_SHIELD", ICON_ACCOUNT_SHIELD),
    ("ICON_LOCK", ICON_LOCK),
    ("ICON_LOGIN", ICON_LOGIN),
    ("ICON_FILE", ICON_FILE),
    ("ICON_FILE_MARKDOWN", ICON_FILE_MARKDOWN),
    ("ICON_FILE_CODE", ICON_FILE_CODE),
    ("ICON_WEB", ICON_WEB),
    ("ICON_IMAGE", ICON_IMAGE),
    ("ICON_VIDEO", ICON_VIDEO),
    ("ICON_AUDIO", ICON_AUDIO),
    ("ICON_FOLDER_CLOSED", ICON_FOLDER_CLOSED),
    ("ICON_FOLDER_OPEN", ICON_FOLDER_OPEN),
    ("ICON_PARENT_FOLDER", ICON_PARENT_FOLDER),
    ("ICON_HISTORY_BACK", ICON_HISTORY_BACK),
    ("ICON_HISTORY_FORWARD", ICON_HISTORY_FORWARD),
    ("ICON_SORT_ASCENDING", ICON_SORT_ASCENDING),
    ("ICON_SORT_DESCENDING", ICON_SORT_DESCENDING),
    ("ICON_PLACE_HOME", ICON_PLACE_HOME),
    ("ICON_PLACE_DESKTOP", ICON_PLACE_DESKTOP),
    ("ICON_PLACE_DOCUMENTS", ICON_PLACE_DOCUMENTS),
    ("ICON_PLACE_DOWNLOADS", ICON_PLACE_DOWNLOADS),
    ("ICON_EDIT", ICON_EDIT),
    ("ICON_PREVIEW", ICON_PREVIEW),
    ("ICON_DIFF", ICON_DIFF),
    ("ICON_ANNOTATE", ICON_ANNOTATE),
    ("ICON_CHANGE_PREVIOUS", ICON_CHANGE_PREVIOUS),
    ("ICON_CHANGE_NEXT", ICON_CHANGE_NEXT),
    ("ICON_SAVE", ICON_SAVE),
    ("ICON_FILE_ADDED", ICON_FILE_ADDED),
    ("ICON_FILE_REMOVED", ICON_FILE_REMOVED),
    ("ICON_TASK_DONE", ICON_TASK_DONE),
    ("ICON_TASK_TODO", ICON_TASK_TODO),
    ("ICON_UNSAVED", ICON_UNSAVED),
    ("ICON_ATTENTION", ICON_ATTENTION),
    ("ICON_REMOTE", ICON_REMOTE),
    ("ICON_PENDING", ICON_PENDING),
    ("ICON_STATUS_RUNNING", ICON_STATUS_RUNNING),
    ("ICON_STATUS_IDLE", ICON_STATUS_IDLE),
    ("ICON_STATUS_NOT_STARTED", ICON_STATUS_NOT_STARTED),
    ("ICON_STATUS_STARTING", ICON_STATUS_STARTING),
    ("ICON_STATUS_QUEUED", ICON_STATUS_QUEUED),
    ("ICON_STATUS_DONE", ICON_STATUS_DONE),
    ("ICON_STATUS_FAILED", ICON_STATUS_FAILED),
    ("ICON_STATUS_LOST", ICON_STATUS_LOST),
    ("ICON_STATUS_UNKNOWN", ICON_STATUS_UNKNOWN),
    ("ICON_TREE_MAIN", ICON_TREE_MAIN),
    ("ICON_TREE_EXTRA", ICON_TREE_EXTRA),
    ("ICON_MORE", ICON_MORE),
    ("ICON_DRAG_HANDLE", ICON_DRAG_HANDLE),
    ("ICON_KNOWLEDGE", ICON_KNOWLEDGE),
    ("ICON_PIN", ICON_PIN),
    ("ICON_UNPIN", ICON_UNPIN),
    ("ICON_MOVE", ICON_MOVE),
    ("ICON_PANEL_SHOW", ICON_PANEL_SHOW),
    ("ICON_PANEL_PLACEMENT", ICON_PANEL_PLACEMENT),
    ("ICON_UNSORTED", ICON_UNSORTED),
    ("ICON_ADD_PROJECT", ICON_ADD_PROJECT),
    ("ICON_ADD_PATHLESS_PROJECT", ICON_ADD_PATHLESS_PROJECT),
    ("ICON_GROUP", ICON_GROUP),
    ("ICON_ADD_GROUP", ICON_ADD_GROUP),
    ("ICON_APPEARANCE", ICON_APPEARANCE),
    ("ICON_DELETE", ICON_DELETE),
    ("ICON_FIT", ICON_FIT),
    ("ICON_WINDOW_5H", ICON_WINDOW_5H),
    ("ICON_WINDOW_24H", ICON_WINDOW_24H),
    ("ICON_WINDOW_7D", ICON_WINDOW_7D),
    ("ICON_TOKENS", ICON_TOKENS),
    ("ICON_CACHE", ICON_CACHE),
    ("ICON_COST", ICON_COST),
    ("ICON_PLAN", ICON_PLAN),
    ("ICON_QUOTA", ICON_QUOTA),
    ("ICON_LOCAL_SAFE", ICON_LOCAL_SAFE),
    ("ICON_SPLIT", ICON_SPLIT),
    ("ICON_BROWSER", ICON_BROWSER),
    ("ICON_PDF", ICON_PDF),
    ("ICON_ARCHIVE", ICON_ARCHIVE),
    ("ICON_TABLE", ICON_TABLE),
    ("ICON_HEX", ICON_HEX),
    ("ICON_FORWARD", ICON_FORWARD),
    ("ICON_ZOOM_IN", ICON_ZOOM_IN),
    ("ICON_ZOOM_OUT", ICON_ZOOM_OUT),
    ("ICON_PAUSE", ICON_PAUSE),
    ("ICON_SVG", ICON_SVG),
    ("ICON_TREE_DATA", ICON_TREE_DATA),
];

/// Each CLI's own product mark, so a card names an agent the way its vendor
/// does instead of asking a person to learn which colour means which tool. The
/// text stays beside every mark: a logo alone only names a product to someone
/// who already recognises it.
///
/// All three are 128x128 PNGs of the icon macOS shows for that vendor's app,
/// cropped to the rounded square itself. One silhouette for all three is what
/// stops the row reading as three unrelated shapes.
/// `assets/agent-icons/SOURCES.md` records where each one came from.
pub(crate) const AGENT_ICON_CLAUDE: &[u8] = include_bytes!("../assets/agent-icons/claude-code.png");
pub(crate) const AGENT_ICON_CODEX: &[u8] = include_bytes!("../assets/agent-icons/codex.png");
pub(crate) const AGENT_ICON_ANTIGRAVITY: &[u8] =
    include_bytes!("../assets/agent-icons/antigravity.png");
pub(crate) const AGENT_ICON_OPENCODE: &[u8] = include_bytes!("../assets/agent-icons/opencode.png");
pub(crate) const AGENT_ICON_GROK: &[u8] = include_bytes!("../assets/agent-icons/grok.png");

/// Operon's own mark, drawn the same way the vendor marks are: as artwork, not
/// as a glyph. A logo is not part of the icon vocabulary above — that vocabulary
/// is one stroke weight of outlines standing for actions, and a mark set in it
/// reads as a character rather than as a product, which is what this replaced.
///
/// Derived from `assets/operon-icon-1024.png`, the bundle master, by keying its
/// dark plate out of the alpha channel and resampling to 128x128 — the size the
/// three vendor marks already ship at. The plate is dropped rather than kept so
/// the mark carries no tile of its own onto the light theme.
pub(crate) const BRAND_MARK: &[u8] = include_bytes!("../assets/operon-mark-128.png");

/// The mark a plain or recovered terminal shows where an agent session shows
/// its vendor's (change 267). A shell has no vendor, so this one is Operon's
/// own artwork, covered by the repository's licence and kept out of
/// `assets/agent-icons/`, which holds only third-party marks. It takes their
/// shape — a full-bleed rounded square at 128x128 — so a terminal tab beside
/// an Antigravity tab reads as the same kind of thing. The light plate holds a
/// dark screen so the mark keeps an edge on the dark theme and a body on the
/// light one. Rendered from `assets/terminal-mark.svg` with
/// `rsvg-convert -w 1024` and a Lanczos resize to 128.
pub(crate) const TERMINAL_MARK: &[u8] = include_bytes!("../assets/terminal-mark-128.png");

/// How large a session's CLI mark is drawn beside its 12-point tab title, and
/// in the tab strip's + menu. Change 273 took it from 16 to 14 with the state
/// mark beside it, so a tab is no taller than the 28px row it sits in.
pub(crate) const SESSION_MARK_SIZE: f32 = 14.0;

/// How large a session row in the left column draws its CLI mark — the 16px
/// a vendor mark has there beside 12-point text (change 283).
pub(crate) const COLUMN_SESSION_MARK_SIZE: f32 = 16.0;

/// The state badge on a session's CLI mark (change 283), as a fraction of the
/// mark: about 9px across a 14px tab mark, one size for every state, large
/// enough to hold the state's `StatusMark` glyph (change 284) — a 5px dot was
/// told apart by colour alone. `STATUS_DOT_RING` is the width of the ring in
/// the surface colour that keeps the badge off the artwork.
pub(crate) const STATUS_DOT_RATIO: f32 = 0.64;
pub(crate) const STATUS_DOT_RING: f32 = 1.5;

/// The share of a badge's radius the glyph's 4-unit half body spans
/// (change 284): enough to read at 9px, with a margin of the badge's ink
/// around it.
pub(crate) const STATUS_BADGE_GLYPH_RATIO: f32 = 0.6;

/// How large the left column's per-project state counts draw their circled
/// state mark beside the count (change 284), in place of a font glyph.
pub(crate) const STATUS_COUNT_MARK_SIZE: f32 = 12.0;

/// Generated vector vocabulary for compact session status badges. All marks
/// share an enclosure, so they read as status indicators rather than actions.
/// The 18-point grid uses geometry instead of a font or scaled raster asset.
pub(crate) const STATUS_ICON_SIZE: f32 = 18.0;

/// The size a session tab draws its state mark at (change 273). The geometry
/// stays on the 18-point grid above and scales to this, so every centre keeps
/// its proportions; 14 matches the CLI mark beside it.
pub(crate) const TAB_STATUS_MARK_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusMark {
    Progress,
    Pause,
    /// Idle with no request yet (change 308): a dot where the pause bars are.
    Dot,
    Attention,
    Power,
    Play,
    Hourglass,
    Check,
    Cross,
    Stop,
    Minus,
    Question,
}

impl StatusMark {
    /// The circled mark: the enclosure and its glyph, on the 18-unit grid
    /// scaled to `rect`.
    pub(crate) fn paint(self, painter: &egui::Painter, rect: egui::Rect, ink: Color32) {
        let center = rect.center();
        let scale = rect.width().min(rect.height()) / STATUS_ICON_SIZE;
        painter.circle_stroke(center, 8.0 * scale, egui::Stroke::new(1.5 * scale, ink));
        self.paint_glyph(painter, center, scale, 1.5 * scale, ink);
    }

    /// The glyph alone inside a filled badge of `radius` (change 284): no
    /// enclosure, since the badge is one, and a stroke a little heavier than
    /// the grid's so the shape survives at a few pixels.
    pub(crate) fn paint_badge(
        self,
        painter: &egui::Painter,
        center: egui::Pos2,
        radius: f32,
        ink: Color32,
    ) {
        let scale = radius * STATUS_BADGE_GLYPH_RATIO / 4.0;
        self.paint_glyph(painter, center, scale, (2.0 * scale).max(1.0), ink);
    }

    fn paint_glyph(
        self,
        painter: &egui::Painter,
        center: egui::Pos2,
        scale: f32,
        width: f32,
        ink: Color32,
    ) {
        let stroke = egui::Stroke::new(width, ink);
        let point = |[x, y]: [f32; 2]| center + egui::vec2(x, y) * scale;
        let line = |a, b| {
            painter.line_segment([point(a), point(b)], stroke);
        };
        let path = |points: &[[f32; 2]]| {
            for edge in points.windows(2) {
                line(edge[0], edge[1]);
            }
        };
        match self {
            Self::Progress => {
                path(&[
                    [-3.8, -0.8],
                    [-2.7, -3.0],
                    [0.0, -4.0],
                    [2.8, -3.0],
                    [3.8, -0.8],
                ]);
                path(&[[1.6, -1.7], [3.8, -0.8], [4.4, -3.0]]);
                path(&[[3.8, 0.8], [2.7, 3.0], [0.0, 4.0], [-2.8, 3.0], [-3.8, 0.8]]);
                path(&[[-1.6, 1.7], [-3.8, 0.8], [-4.4, 3.0]]);
            }
            Self::Pause => {
                line([-2.0, -3.5], [-2.0, 3.5]);
                line([2.0, -3.5], [2.0, 3.5]);
            }
            Self::Dot => {
                painter.circle_filled(center, 2.2 * scale, ink);
            }
            Self::Attention => {
                line([0.0, -4.0], [0.0, 0.5]);
                painter.circle_filled(point([0.0, 3.3]), 0.9 * scale, ink);
            }
            Self::Power => {
                path(&[
                    [-3.0, -2.0],
                    [-3.8, 0.0],
                    [-2.8, 2.8],
                    [0.0, 3.8],
                    [2.8, 2.8],
                    [3.8, 0.0],
                    [3.0, -2.0],
                ]);
                line([0.0, -4.2], [0.0, 0.0]);
            }
            Self::Play => path(&[[-2.3, -3.8], [3.5, 0.0], [-2.3, 3.8], [-2.3, -3.8]]),
            Self::Hourglass => path(&[
                [-3.0, -3.5],
                [3.0, -3.5],
                [2.5, -2.0],
                [-2.5, 2.0],
                [-3.0, 3.5],
                [3.0, 3.5],
                [2.5, 2.0],
                [-2.5, -2.0],
                [-3.0, -3.5],
            ]),
            Self::Check => path(&[[-3.8, -0.2], [-1.0, 2.8], [4.0, -3.0]]),
            Self::Cross => {
                line([-3.0, -3.0], [3.0, 3.0]);
                line([3.0, -3.0], [-3.0, 3.0]);
            }
            Self::Stop => {
                painter.rect_filled(
                    egui::Rect::from_center_size(center, egui::vec2(6.0, 6.0) * scale),
                    0.8,
                    ink,
                );
            }
            Self::Minus => line([-3.5, 0.0], [3.5, 0.0]),
            Self::Question => {
                path(&[
                    [-2.6, -2.8],
                    [-1.5, -4.0],
                    [1.5, -4.0],
                    [2.6, -2.8],
                    [2.6, -1.3],
                    [0.0, 0.3],
                    [0.0, 1.0],
                ]);
                painter.circle_filled(point([0.0, 3.5]), 0.9 * scale, ink);
            }
        }
    }
}
