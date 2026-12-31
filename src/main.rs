#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::dbg_macro,
        clippy::undocumented_unsafe_blocks,
        clippy::disallowed_methods,
    )
)]
// Kani's CBMC assert macros discard format-string arguments under `cfg(kani)`,
// which trips unused-variable warnings across `src/tests.rs` under CI's
// `RUSTFLAGS=-D warnings`. Non-Kani builds (build, clippy, test) remain strict.
#![cfg_attr(kani, allow(warnings))]

use crate::prelude::*;

mod agents;
mod app;
mod cli;
mod config;
mod exec;
mod files;
mod font_fallback;
mod git;
mod glyphs;
mod handoff;
mod history;
mod i18n;
mod i18n_tables;
mod knowledge;
mod markdown;
mod meter;
mod models;
mod prelude;
mod remote;
mod store;
mod sys;
mod terminal;
#[cfg(test)]
mod tests;
mod text_input;
mod theme;
mod tmux;
mod transcript;
mod ui;
mod util;
mod viewer;

pub(crate) use agents::*;
pub(crate) use app::*;
pub(crate) use cli::*;
pub(crate) use config::*;
pub(crate) use exec::*;
pub(crate) use files::*;
pub(crate) use font_fallback::*;
pub(crate) use git::*;
pub(crate) use glyphs::*;
pub(crate) use handoff::*;
pub(crate) use history::*;
pub(crate) use knowledge::*;
pub(crate) use markdown::*;
pub(crate) use meter::*;
pub(crate) use models::*;
pub(crate) use remote::*;
pub(crate) use store::*;
pub(crate) use sys::*;
pub(crate) use terminal::*;
pub(crate) use theme::*;
pub(crate) use tmux::*;
pub(crate) use transcript::*;
pub(crate) use ui::*;
pub(crate) use util::*;
#[allow(unused_imports)]
pub(crate) use viewer::*;

fn main() -> eframe::Result<()> {
    // `Operon knowledge search "…"`, for agents (change 157). Before the PATH
    // setup and the instance lock: a command-line run opens no window, takes
    // no lock, and uses the caller's own PATH.
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().map(String::as_str) == Some(KNOWLEDGE_CLI_SUBCOMMAND) {
        let code = run_cli(&arguments[1..]);
        release_shared_embedder();
        std::process::exit(code);
    }
    // `Operon agents list|read|send|wait`, for agents (change 309): the same
    // windowless path as `knowledge`.
    if arguments.first().map(String::as_str) == Some(AGENTS_CLI_SUBCOMMAND) {
        std::process::exit(run_agents_cli(&arguments[1..]));
    }
    let command_path_notice = configure_command_path();
    // Widget-catalog showcase mode for `scripts/capture-screens.py` (`--widgets`)
    // (change 346, #7): renders `src/ui/widgets.rs` in the requested theme
    // without touching user data or instance locks.
    if let Some(theme) = std::env::var(WIDGET_CATALOG_THEME_ENV)
        .ok()
        .as_deref()
        .and_then(parse_widget_catalog_theme)
    {
        return run_widget_catalog(theme);
    }
    let data_file = app_data_file();
    let instance_locks = match acquire_instance_locks(&data_file) {
        Ok(locks) => locks,
        Err(error) => {
            if let InstanceLockError::AlreadyRunning(path) = &error {
                if hand_off_to_running_instance(path) {
                    return Ok(());
                }
            }
            let (title, guidance) = match &error {
                InstanceLockError::AlreadyRunning(_) => (
                    tr("Operon は既に開いています"),
                    tr("もう一方の Operon を閉じてから、もう一度お試しください。"),
                ),
                InstanceLockError::Unavailable(_) => (
                    tr("Operon はローカルデータを開けませんでした"),
                    tr("データフォルダの権限と空き容量を確認してから、もう一度お試しください。"),
                ),
            };
            let _ = rfd::MessageDialog::new()
                .set_title(title)
                .set_description(tf!(
                    "Operon はローカルデータを安全に開けませんでした。{guidance}\n\n{error}",
                    error = error,
                    guidance = guidance
                ))
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            return Ok(());
        }
    };
    let migration = match import_legacy_store_if_available(&data_file) {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = rfd::MessageDialog::new()
                .set_title(tr("Operon は既存データを取り込めませんでした"))
                .set_description(tf!("既存データは変更していません。データフォルダの権限と空き容量を確認してから、もう一度お試しください。\n\n{error}", error = error))
                .set_level(rfd::MessageLevel::Error)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            return Ok(());
        }
    };
    let options = native_options();
    let handoff_socket = instance_lock_file(&data_file)
        .ok()
        .map(|lock| instance_socket_file(&lock));
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |creation| {
            install_terminal_font_fallback(&creation.egui_ctx);
            if !sys::install_text_input(&creation.egui_ctx) {
                eprintln!("Operon: the keyboard is read through winit (view not recognised)");
            }
            let mut app =
                OperonApp::new_with_instance_locks(instance_locks, migration, command_path_notice);
            app.notification_clicks = watch_notification_clicks(&creation.egui_ctx);
            if let Some(socket) = handoff_socket {
                match InstanceListener::bind(&socket, Some(creation.egui_ctx.clone())) {
                    Ok((listener, handoffs)) => {
                        app.instance_listener = Some(listener);
                        app.handoffs = Some(handoffs);
                    }
                    Err(error) => {
                        eprintln!("Operon: could not bind instance handoff socket: {error}");
                    }
                }
            }
            Ok(Box::new(app))
        }),
    );
    // `on_exit` already did this when eframe ran it; a second call is a no-op.
    release_shared_embedder();
    result
}

struct WidgetCatalogApp {
    theme: AppTheme,
    configured: bool,
}

impl eframe::App for WidgetCatalogApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.configured {
            self.configured = true;
            configure_macos_fonts(&ctx, TerminalFont::default());
            apply_interface_metrics(&ctx);
            ctx.set_visuals(self.theme.visuals());
        }
        let palette = self.theme.palette();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.global_style())
                    .fill(palette.panel)
                    .inner_margin(egui::Margin::same(SPACE_LG as i8)),
            )
            .show(ui, |ui| {
                ui_widget_catalog_showcase(ui, palette, self.theme);
            });
    }
}

fn run_widget_catalog(theme: AppTheme) -> eframe::Result<()> {
    let mut options = native_options();
    options.viewport = egui::ViewportBuilder::default()
        .with_inner_size([920.0, 560.0])
        .with_min_inner_size([720.0, 440.0])
        .with_icon(egui::IconData::default());
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |_creation| {
            Ok(Box::new(WidgetCatalogApp {
                theme,
                configured: false,
            }))
        }),
    )
}

fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        // Eframe restores the raw global coordinates from the last monitor.
        // Those coordinates can point above or beside the current desktop
        // after a display is disconnected, making the app appear to vanish.
        persist_window: false,
        // eframe's own fallback would answer for the UI too; Operon installs
        // a terminal-only one at creation instead (change 334).
        system_font_fallback: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([760.0, 540.0])
            // The toolbar *is* the title bar. macOS keeps the traffic lights
            // and the drag region where a person expects them, and the app
            // stops spending a 28px strip on repeating the name that is
            // already in the Dock, the menu bar, and the window itself.
            // `ui_topbar` reserves `TRAFFIC_LIGHT_INSET` on its left for the
            // three buttons that now sit inside it.
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            // The bundle's `Operon.icns` is the only source of the app icon.
            // Left unset, eframe hands its own bundled egui logo to
            // `NSApplication.setApplicationIconImage`, so the Dock tile of the
            // running app stops matching the bundle it was launched from. The
            // empty `IconData` is eframe's documented way to ask for the
            // platform icon instead.
            .with_icon(egui::IconData::default()),
        ..Default::default()
    }
}

static MACOS_MONOSPACE_FONT: std::sync::OnceLock<Option<Arc<[u8]>>> = std::sync::OnceLock::new();
static MACOS_SYMBOLS_FONT: std::sync::OnceLock<Option<Arc<[u8]>>> = std::sync::OnceLock::new();

fn bundled_sarasa_font_bytes(name: &str) -> Option<&'static [u8]> {
    match name {
        "sarasa-mono-j" => {
            Some(include_bytes!("../assets/fonts/SarasaMonoJ-Regular.ttf").as_slice())
        }
        "sarasa-mono-k" => {
            Some(include_bytes!("../assets/fonts/SarasaMonoK-Regular.ttf").as_slice())
        }
        "sarasa-term-j" => {
            Some(include_bytes!("../assets/fonts/SarasaTermJ-Regular.ttf").as_slice())
        }
        "sarasa-fixed-j" => {
            Some(include_bytes!("../assets/fonts/SarasaFixedJ-Regular.ttf").as_slice())
        }
        "sarasa-ui-j" => Some(include_bytes!("../assets/fonts/SarasaUiJ-Regular.ttf").as_slice()),
        _ => None,
    }
}

fn cached_system_font(
    cache: &'static std::sync::OnceLock<Option<Arc<[u8]>>>,
    path: &str,
) -> Option<&'static [u8]> {
    cache
        .get_or_init(|| fs::read(path).ok().map(Arc::from))
        .as_deref()
}

fn build_macos_font_definitions(terminal_font: TerminalFont) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    // These copies are bundled so a Finder-launched app has the same readable
    // Japanese, Korean, and English terminal font as a shell-launched app.
    // Sarasa Mono is distributed under the SIL Open Font License 1.1; see
    // assets/fonts/LICENSE-SARASA.txt. Only register the active primary,
    // fallback, and UI faces so unused bundled fonts (~49 MB) stay out of
    // egui's font registry.
    for name in [
        terminal_font.font_name(),
        terminal_font.fallback_font_name(),
        "sarasa-ui-j",
    ] {
        if let Some(data) = bundled_sarasa_font_bytes(name) {
            fonts
                .font_data
                .entry(name.to_owned())
                .or_insert_with(|| egui::FontData::from_static(data).into());
        }
    }

    add_icon_face(&mut fonts);
    add_terminal_symbols_face(&mut fonts);

    if let Some(fonts_in_family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        // Right after Sarasa, so a private-use icon comes from Nerd Fonts and
        // not from egui's own icons, which reuse Nerd Fonts' Seti codepoints
        // (U+E61F, U+E624) for other marks (change 334).
        fonts_in_family.insert(0, TERMINAL_SYMBOLS_FACE.to_owned());
        fonts_in_family.insert(0, terminal_font.fallback_font_name().to_owned());
        fonts_in_family.insert(0, terminal_font.font_name().to_owned());
    }

    for (name, path, cache, family, first) in [
        (
            "macos-monospace",
            "/System/Library/Fonts/SFNSMono.ttf",
            &MACOS_MONOSPACE_FONT,
            egui::FontFamily::Monospace,
            false,
        ),
        (
            "macos-symbols",
            "/System/Library/Fonts/Apple Symbols.ttf",
            &MACOS_SYMBOLS_FONT,
            egui::FontFamily::Proportional,
            false,
        ),
    ] {
        let Some(bytes) = cached_system_font(cache, path) else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_owned(), egui::FontData::from_static(bytes).into());
        if let Some(fonts_in_family) = fonts.families.get_mut(&family) {
            if first {
                fonts_in_family.insert(0, name.to_owned());
            } else {
                fonts_in_family.push(name.to_owned());
            }
        }
    }
    if let Some(fonts_in_family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        // Every ordinary UI glyph must come from the *same* face. Keeping SF
        // and Hiragino in this chain lets egui substitute individual Japanese
        // glyphs and produces the baseline drift visible in mixed text.
        // Sarasa UI J contains Japanese, Korean, Latin, and common UI marks;
        // Apple Symbols is intentionally retained only as a final icon fallback.
        *fonts_in_family = proportional_ui_font_chain();
    }
    fonts
}

fn configure_macos_fonts(ctx: &egui::Context, terminal_font: TerminalFont) {
    static FONT_DEFS_CACHE: std::sync::OnceLock<
        std::sync::Mutex<Vec<(TerminalFont, egui::FontDefinitions)>>,
    > = std::sync::OnceLock::new();
    let cache = FONT_DEFS_CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new()));
    let fonts = if let Ok(mut guard) = cache.lock() {
        if let Some((_, defs)) = guard.iter().find(|(f, _)| *f == terminal_font) {
            defs.clone()
        } else {
            let defs = build_macos_font_definitions(terminal_font);
            guard.push((terminal_font, defs.clone()));
            defs
        }
    } else {
        build_macos_font_definitions(terminal_font)
    };
    ctx.set_fonts(fonts);
}

/// The name the icon face is registered under and the font chain asks for.
pub(crate) const ICON_FACE: &str = "phosphor";

/// The icon vocabulary's own face. Only the bytes are registered here:
/// `proportional_ui_font_chain` decides the order and names the face itself.
/// egui-phosphor's `add_to_fonts` is not used because the release targets an
/// older egui than the app's, so its `FontDefinitions` is another type
/// (change 295).
pub(crate) fn add_icon_face(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert(
        ICON_FACE.to_owned(),
        egui::FontData::from_static(egui_phosphor::Variant::Regular.font_bytes()).into(),
    );
}

/// Text first, icons second. Phosphor only claims private-use codepoints, so it
/// can never take a letter away from Sarasa; putting it ahead of Apple Symbols
/// keeps every icon on one stroke weight instead of letting the system face
/// answer for whichever mark Phosphor happens not to define.
fn proportional_ui_font_chain() -> Vec<String> {
    vec![
        "sarasa-ui-j".to_owned(),
        ICON_FACE.to_owned(),
        "macos-symbols".to_owned(),
    ]
}

static RUNTIME_COMMAND_PATH: std::sync::OnceLock<std::sync::RwLock<Option<std::ffi::OsString>>> =
    std::sync::OnceLock::new();

fn runtime_command_path_lock() -> &'static std::sync::RwLock<Option<std::ffi::OsString>> {
    RUNTIME_COMMAND_PATH.get_or_init(|| std::sync::RwLock::new(None))
}

/// Replaces the app-held runtime command `PATH` without mutating process-global
/// environment variables (change 346, #11).
pub(crate) fn set_command_path(path: Option<std::ffi::OsString>) {
    if let Ok(mut guard) = runtime_command_path_lock().write() {
        *guard = path;
    }
}

/// The runtime-overridden `PATH`, or `None` when not configured (for example
/// in CLI subcommands or unit tests that use the inherited environment).
pub(crate) fn current_command_path_override() -> Option<std::ffi::OsString> {
    runtime_command_path_lock()
        .read()
        .ok()
        .and_then(|guard| guard.clone())
}

/// The active command search `PATH`: the runtime-resolved login shell `PATH`
/// when configured or refreshed, otherwise the inherited process `PATH`.
pub(crate) fn current_command_path() -> Option<std::ffi::OsString> {
    current_command_path_override().or_else(|| std::env::var_os("PATH"))
}

/// Gives the app the `PATH` the person's terminal has (changes 327, 346).
///
/// An app opened from Finder or the Dock inherits launchd's short `PATH`, so a
/// CLI installed through mise, nvm, asdf, volta, pnpm, bun, or a folder only a
/// shell profile adds is invisible, and an older copy elsewhere may run in its
/// place. Kept in app state (`RUNTIME_COMMAND_PATH`) rather than mutating the
/// process environment with `set_var`, so 「ツールを再確認」 can safely re-read
/// the login shell's `PATH` on a background thread without restarting Operon.
/// Returns the notice to show when the shell could not be read.
fn configure_command_path() -> Option<String> {
    use std::io::IsTerminal;
    let started_with = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    let fixed = command_path_candidates()
        .into_iter()
        .filter(|candidate| candidate.is_dir())
        .collect::<Vec<_>>();
    let shell = login_shell();
    let (paths, notice) = resolve_command_path(
        std::io::stdin().is_terminal(),
        &started_with,
        &fixed,
        || read_login_shell_path(&shell, LOGIN_SHELL_TIMEOUT),
    );
    if let Ok(path) = std::env::join_paths(paths) {
        set_command_path(Some(path));
    }
    notice
}

/// Re-reads the login shell's `PATH` and updates `RUNTIME_COMMAND_PATH` so
/// `tool_available`, `session_variables`, and spawned child commands pick up
/// newly added folders without restarting Operon (change 346, #11).
pub(crate) fn refresh_command_path() -> Option<String> {
    let started_with = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    let fixed = command_path_candidates()
        .into_iter()
        .filter(|candidate| candidate.is_dir())
        .collect::<Vec<_>>();
    let shell = login_shell();
    refresh_command_path_with(&started_with, &fixed, || {
        read_login_shell_path(&shell, LOGIN_SHELL_TIMEOUT)
    })
}

pub(crate) fn refresh_command_path_with(
    started_with: &[PathBuf],
    fixed: &[PathBuf],
    read: impl FnOnce() -> Result<std::ffi::OsString, String>,
) -> Option<String> {
    let (paths, notice) = resolve_command_path(false, started_with, fixed, read);
    if let Ok(path) = std::env::join_paths(paths) {
        set_command_path(Some(path));
    }
    notice
}

/// The shell whose profile decides `PATH`: `$SHELL`, which launchd sets from
/// the account even for an app opened from Finder, else the macOS default.
fn login_shell() -> PathBuf {
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|shell| shell.is_absolute())
        .unwrap_or_else(|| PathBuf::from(LOGIN_SHELL_FALLBACK))
}

/// Decides the process `PATH` from what it was started with, the fixed install
/// folders that exist, and — only when not started from a terminal — the login
/// shell's, read by `read`. The notice says why the shell's could not be used.
pub(crate) fn resolve_command_path(
    started_from_terminal: bool,
    started_with: &[PathBuf],
    fixed: &[PathBuf],
    read: impl FnOnce() -> Result<std::ffi::OsString, String>,
) -> (Vec<PathBuf>, Option<String>) {
    if started_from_terminal {
        return (merged_command_path(&[], started_with, fixed), None);
    }
    match read() {
        Ok(path) => {
            let shell = std::env::split_paths(&path).collect::<Vec<_>>();
            (merged_command_path(&shell, started_with, fixed), None)
        }
        Err(reason) => (
            merged_command_path(&[], started_with, fixed),
            Some(tf!(
                "シェルの PATH を読み取れませんでした（{reason}）。標準の場所（Homebrew など）だけで CLI を探します。",
                reason = reason
            )),
        ),
    }
}

/// The shell's entries in their order, then entries the process was started
/// with that the shell lacked, then the fixed folders still missing. Empty
/// entries are dropped; none appears twice.
pub(crate) fn merged_command_path(
    shell: &[PathBuf],
    started_with: &[PathBuf],
    fixed: &[PathBuf],
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for path in shell.iter().chain(started_with).chain(fixed) {
        if !path.as_os_str().is_empty() && !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    paths
}

/// The flags that make `shell` read the person's profile and run one command.
/// csh and tcsh refuse `-l` beside other flags, so they get `-i -c` and read
/// `.tcshrc`/`.cshrc` without `.login`.
pub(crate) fn login_shell_arguments(shell: &Path) -> &'static [&'static str] {
    let name = shell
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if matches!(name, "csh" | "tcsh") {
        &["-i", "-c"]
    } else {
        &["-i", "-l", "-c"]
    }
}

/// What the login shell runs: `env` into the file the resolving variable names.
/// `env` prints the exported `PATH` colon-joined in every shell, fish included;
/// the absolute path skips aliases and functions, and the redirect keeps
/// whatever a profile prints away from the parser.
pub(crate) fn login_shell_script() -> String {
    format!("/usr/bin/env > \"${LOGIN_SHELL_RESOLVING_VARIABLE}\"")
}

/// Runs `shell` as a login, interactive shell and reads back its `PATH`.
///
/// The answer comes through a file in a private directory, named but not yet
/// created so a profile's `noclobber` cannot refuse the redirect. The shell's
/// own stdio is `/dev/null`: a profile may start a program that keeps it, and
/// nothing here waits on it.
pub(crate) fn read_login_shell_path(
    shell: &Path,
    timeout: Duration,
) -> Result<std::ffi::OsString, String> {
    let directory = std::env::temp_dir().join(format!("{APP_NAME}-shell-path-{}", Uuid::new_v4()));
    // Owner-only: `env` prints every exported variable, tokens included, and
    // `TMPDIR` may point somewhere other users can list.
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .map_err(|error| error.to_string())?;
    }
    let file = directory.join("env");
    let mut command = Command::new(shell);
    command
        .args(login_shell_arguments(shell))
        .arg(login_shell_script())
        .env(LOGIN_SHELL_RESOLVING_VARIABLE, &file)
        // oh-my-zsh reads this, as VS Code and `shell-env` set it: no update
        // prompt inside a shell nobody is looking at.
        .env("DISABLE_AUTO_UPDATE", "true");
    // Pass the inherited process PATH explicitly so a refresh probe rebuilds
    // PATH from the user's profile rather than inheriting the previous cache.
    if let Some(inherited) = std::env::var_os("PATH") {
        command.env("PATH", inherited);
    }
    let ran = run_command_silently_with_timeout(&mut command, timeout);
    let mut bytes = Vec::new();
    let read = fs::File::open(&file).and_then(|opened| {
        opened
            .take(LOGIN_SHELL_OUTPUT_MAX_BYTES)
            .read_to_end(&mut bytes)
    });
    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&directory);
    ran.map_err(|error| error.to_string())?;
    let no_path = || tr("PATH の出力がありませんでした").to_owned();
    read.map_err(|_| no_path())?;
    parse_login_shell_path(&bytes)
        .map(std::ffi::OsString::from)
        .ok_or_else(no_path)
}

/// The value of the first line of `env` output that starts `PATH=`, when it is
/// not empty. A multi-line value of another variable could fake one only by
/// holding a line that starts `PATH=`.
pub(crate) fn parse_login_shell_path(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .lines()
        .find_map(|line| line.strip_prefix("PATH="))
        .filter(|path| !path.trim().is_empty())
        .map(str::to_owned)
}

fn command_path_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".local").join("bin"));
        candidates.push(home.join(".cargo").join("bin"));
    }
    candidates
}
