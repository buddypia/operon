use crate::*;
use egui::epaint::text::{FallbackRequest, FontInsert, FontProvider};

/// The bundled Nerd Font symbols face, third in the monospace chain.
pub(crate) const TERMINAL_SYMBOLS_FACE: &str = "symbols-nerd-font-mono";

/// The face a terminal app ships for private-use icons (change 334). Only the
/// bytes are registered here: `configure_macos_fonts` places it in the chain.
///
/// A private-use codepoint means whatever the face that defines it says, so
/// asking the system for "a face that has U+F418" draws an unrelated glyph from
/// whichever font happens to map it (Wingdings 3, Uchen). The icons CLIs print
/// there — a branch, a folder, a Powerline separator — are Nerd Fonts', so the
/// terminal carries that face itself, as WezTerm and Ghostty do. Its icons are
/// a full em wide, like Sarasa J's ↻ and ◕, so they take the room of two cells
/// as those already do.
pub(crate) fn add_terminal_symbols_face(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert(
        TERMINAL_SYMBOLS_FACE.to_owned(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/SymbolsNerdFontMono-Regular.ttf"
        ))
        .into(),
    );
}

/// Lets the terminal draw every character macOS can draw (change 334).
///
/// A CLI's output is not Operon's copy: a status line prints emoji (🌿 💎 🤖
/// 🟢) and symbols no bundled face covers, and egui 0.37 no longer puts its
/// emoji faces in the monospace chain, so each became a `.notdef` box where a
/// terminal app shows the glyph. A terminal does not keep a list of the
/// symbols it supports; it asks the system's font cascade for any it lacks, so
/// Operon asks CoreText too, through fontique. Only the monospace family is
/// answered: the UI stays on its single Sarasa face, which is what keeping
/// eframe's `system_fonts` off protects (change 295).
pub(crate) fn install_terminal_font_fallback(ctx: &egui::Context) {
    ctx.set_font_providers(vec![Arc::new(TerminalFontFallback(
        egui_system_font_provider::SystemFontProvider::new(),
    ))]);
}

/// Hands only the terminal's misses to the system font provider.
pub(crate) struct TerminalFontFallback<P>(pub(crate) P);

impl<P: FontProvider> FontProvider for TerminalFontFallback<P> {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        if *request.family != egui::FontFamily::Monospace {
            return None;
        }
        let mut insert = self.0.font_for(request)?;
        // The face joins the monospace chain and no other.
        insert
            .families
            .retain(|entry| entry.family == egui::FontFamily::Monospace);
        Some(insert)
    }
}
