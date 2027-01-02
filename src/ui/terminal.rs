use crate::*;
use std::cell::RefCell;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct TerminalTextStyle {
    pub(crate) foreground: Option<Color32>,
    pub(crate) background: Option<Color32>,
    pub(crate) bright: bool,
    pub(crate) inverse: bool,
}

/// The 16 ANSI colours in their standard order — black, red, green, yellow,
/// blue, magenta, cyan, white — mixed for the theme that is on. A CLI paints
/// `SGR 31` because it means "red", so the table has to answer with the theme's
/// red rather than with a fixed one that a light terminal cannot show.
pub(crate) fn terminal_ansi_color(index: u8, bright: bool, palette: &Palette) -> Color32 {
    let table = if bright {
        &palette.ansi_bright
    } else {
        &palette.ansi
    };
    table[usize::from(index.min(7))]
}

const ANSI_256_CUBE: [[u8; 3]; 216] = {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let mut table = [[0u8; 3]; 216];
    let mut i = 0usize;
    while i < 216 {
        table[i] = [LEVELS[i / 36], LEVELS[(i / 6) % 6], LEVELS[i % 6]];
        i += 1;
    }
    table
};

pub(crate) fn terminal_ansi_256_color(index: u8, palette: &Palette) -> Color32 {
    match index {
        0..=7 => terminal_ansi_color(index, false, palette),
        8..=15 => terminal_ansi_color(index - 8, true, palette),
        16..=231 => {
            let [r, g, b] = ANSI_256_CUBE[usize::from(index - 16)];
            Color32::from_rgb(r, g, b)
        }
        _ => {
            // The 24-step grey ramp is the one part of the 256-colour space
            // that CLIs use for a *relationship* rather than a colour: a high
            // step is "dimmer than my text", which every agent uses for the
            // grey it writes hints and diffs in. Those steps were picked
            // against a black terminal, so on paper they are white on white.
            // Mirroring the ramp keeps "dim" meaning dim. The 216-colour cube
            // above is left exactly as asked, because mirroring a hue would
            // answer a request for red with cyan.
            let gray = 8 + (index - 232) * 10;
            Color32::from_gray(if palette.dark { gray } else { 255 - gray })
        }
    }
}

fn parse_extended_sgr_color(
    parameters: &[u16],
    index: usize,
    palette: &Palette,
) -> (Option<Color32>, usize) {
    let last = parameters.len().saturating_sub(1);
    match parameters.get(index + 1).copied() {
        Some(5) => {
            let color = parameters
                .get(index + 2)
                .map(|&value| terminal_ansi_256_color(value.min(255) as u8, palette));
            (color, (index + 2).min(last))
        }
        Some(2) => {
            let color = match (
                parameters.get(index + 2),
                parameters.get(index + 3),
                parameters.get(index + 4),
            ) {
                (Some(&red), Some(&green), Some(&blue)) => Some(Color32::from_rgb(
                    red.min(255) as u8,
                    green.min(255) as u8,
                    blue.min(255) as u8,
                )),
                _ => None,
            };
            (color, (index + 4).min(last))
        }
        _ => (None, index),
    }
}

fn apply_colon_sgr_subparameters(token: &str, style: &mut TerminalTextStyle, palette: &Palette) {
    let mut stack = [None; 16];
    let mut len = 0usize;
    let mut overflow: Option<Vec<Option<u16>>> = None;
    for part in token.split(':') {
        let parsed = part.parse::<u16>().ok();
        if let Some(vec) = overflow.as_mut() {
            vec.push(parsed);
        } else if len < stack.len() {
            stack[len] = parsed;
            len += 1;
        } else {
            let mut vec = Vec::with_capacity(len + 4);
            vec.extend_from_slice(&stack[..len]);
            vec.push(parsed);
            overflow = Some(vec);
        }
    }
    let parts: &[Option<u16>] = overflow.as_deref().unwrap_or(&stack[..len]);
    let parse_color = |parts: &[Option<u16>]| -> Option<Color32> {
        match parts.get(1).copied().flatten() {
            Some(5) => parts
                .get(2)
                .copied()
                .flatten()
                .map(|value| terminal_ansi_256_color(value.min(255) as u8, palette)),
            Some(2) => {
                let rgb = if parts.len() >= 6 {
                    (parts.get(3), parts.get(4), parts.get(5))
                } else {
                    (parts.get(2), parts.get(3), parts.get(4))
                };
                match rgb {
                    (Some(Some(r)), Some(Some(g)), Some(Some(b))) => Some(Color32::from_rgb(
                        (*r).min(255) as u8,
                        (*g).min(255) as u8,
                        (*b).min(255) as u8,
                    )),
                    _ => None,
                }
            }
            _ => None,
        }
    };
    match parts.first().copied().flatten() {
        Some(0) | None => *style = TerminalTextStyle::default(),
        Some(38) => {
            if let Some(color) = parse_color(parts) {
                style.foreground = Some(color);
            }
        }
        Some(48) => {
            if let Some(color) = parse_color(parts) {
                style.background = Some(color);
            }
        }
        _ => {}
    }
}

fn apply_numeric_sgr_parameters(numeric: &[u16], style: &mut TerminalTextStyle, palette: &Palette) {
    let mut index = 0;
    while index < numeric.len() {
        match numeric[index] {
            0 => *style = TerminalTextStyle::default(),
            1 => style.bright = true,
            7 => style.inverse = true,
            22 => style.bright = false,
            27 => style.inverse = false,
            30..=37 => {
                style.foreground = Some(terminal_ansi_color(
                    (numeric[index] - 30) as u8,
                    false,
                    palette,
                ))
            }
            38 => {
                let (color, next) = parse_extended_sgr_color(numeric, index, palette);
                if let Some(color) = color {
                    style.foreground = Some(color);
                }
                index = next;
            }
            39 => style.foreground = None,
            40..=47 => {
                style.background = Some(terminal_ansi_color(
                    (numeric[index] - 40) as u8,
                    false,
                    palette,
                ))
            }
            48 => {
                let (color, next) = parse_extended_sgr_color(numeric, index, palette);
                if let Some(color) = color {
                    style.background = Some(color);
                }
                index = next;
            }
            49 => style.background = None,
            58 => {
                let (_, next) = parse_extended_sgr_color(numeric, index, palette);
                index = next;
            }
            90..=97 => {
                style.foreground = Some(terminal_ansi_color(
                    (numeric[index] - 90) as u8,
                    true,
                    palette,
                ))
            }
            100..=107 => {
                style.background = Some(terminal_ansi_color(
                    (numeric[index] - 100) as u8,
                    true,
                    palette,
                ))
            }
            _ => {}
        }
        index += 1;
    }
}

pub(crate) fn apply_terminal_sgr(
    parameters: &str,
    style: &mut TerminalTextStyle,
    palette: &Palette,
) {
    let bytes = parameters.as_bytes();
    if bytes.is_empty() || bytes == b"0" {
        *style = TerminalTextStyle::default();
        return;
    }
    if !bytes.contains(&b':') {
        #[derive(Clone, Copy)]
        enum ExtState {
            None,
            NeedMode(u8),
            Need256(u8),
            NeedRgbR(u8),
            NeedRgbG(u8, u8),
            NeedRgbB(u8, u8, u8),
        }
        let mut ext = ExtState::None;
        let mut i = 0usize;
        loop {
            let start = i;
            let mut val: u32 = 0;
            let mut valid = true;
            if i < bytes.len() && bytes[i] == b'+' {
                // Match `str::parse::<u16>()`: a leading '+' requires at least one digit.
                i += 1;
                if i >= bytes.len() || bytes[i] == b';' {
                    valid = false;
                }
            }
            while i < bytes.len() && bytes[i] != b';' {
                let b = bytes[i];
                if b.is_ascii_digit() {
                    if valid {
                        val = val * 10 + u32::from(b - b'0');
                        if val > u32::from(u16::MAX) {
                            valid = false;
                        }
                    }
                } else {
                    valid = false;
                }
                i += 1;
            }
            if valid {
                let num = if i == start { 0u16 } else { val as u16 };
                let mut reprocess = false;
                match ext {
                    ExtState::None => reprocess = true,
                    ExtState::NeedMode(kind) => match num {
                        5 => ext = ExtState::Need256(kind),
                        2 => ext = ExtState::NeedRgbR(kind),
                        _ => {
                            ext = ExtState::None;
                            reprocess = true;
                        }
                    },
                    ExtState::Need256(kind) => {
                        let color = terminal_ansi_256_color(num.min(255) as u8, palette);
                        if kind == 38 {
                            style.foreground = Some(color);
                        } else if kind == 48 {
                            style.background = Some(color);
                        }
                        ext = ExtState::None;
                    }
                    ExtState::NeedRgbR(kind) => {
                        ext = ExtState::NeedRgbG(kind, num.min(255) as u8);
                    }
                    ExtState::NeedRgbG(kind, r) => {
                        ext = ExtState::NeedRgbB(kind, r, num.min(255) as u8);
                    }
                    ExtState::NeedRgbB(kind, r, g) => {
                        let color = Color32::from_rgb(r, g, num.min(255) as u8);
                        if kind == 38 {
                            style.foreground = Some(color);
                        } else if kind == 48 {
                            style.background = Some(color);
                        }
                        ext = ExtState::None;
                    }
                }
                if reprocess {
                    match num {
                        0 => *style = TerminalTextStyle::default(),
                        1 => style.bright = true,
                        7 => style.inverse = true,
                        22 => style.bright = false,
                        27 => style.inverse = false,
                        30..=37 => {
                            style.foreground =
                                Some(terminal_ansi_color((num - 30) as u8, false, palette))
                        }
                        38 => ext = ExtState::NeedMode(38),
                        39 => style.foreground = None,
                        40..=47 => {
                            style.background =
                                Some(terminal_ansi_color((num - 40) as u8, false, palette))
                        }
                        48 => ext = ExtState::NeedMode(48),
                        49 => style.background = None,
                        58 => ext = ExtState::NeedMode(58),
                        90..=97 => {
                            style.foreground =
                                Some(terminal_ansi_color((num - 90) as u8, true, palette))
                        }
                        100..=107 => {
                            style.background =
                                Some(terminal_ansi_color((num - 100) as u8, true, palette))
                        }
                        _ => {}
                    }
                }
            }
            if i >= bytes.len() {
                break;
            }
            i += 1; // skip ';'
        }
        return;
    }
    let mut stack = [0u16; 16];
    let mut len = 0usize;
    let mut overflow: Option<Vec<u16>> = None;
    for token in parameters.split(';') {
        if token.contains(':') {
            if let Some(vec) = overflow.as_mut() {
                if !vec.is_empty() {
                    apply_numeric_sgr_parameters(vec, style, palette);
                    vec.clear();
                }
            } else if len > 0 {
                apply_numeric_sgr_parameters(&stack[..len], style, palette);
                len = 0;
            }
            apply_colon_sgr_subparameters(token, style, palette);
            continue;
        }
        let value = if token.is_empty() {
            0
        } else if let Ok(value) = token.parse::<u16>() {
            value
        } else {
            continue;
        };
        if let Some(vec) = overflow.as_mut() {
            vec.push(value);
        } else if len < stack.len() {
            stack[len] = value;
            len += 1;
        } else {
            let mut vec = Vec::with_capacity(len + 8);
            vec.extend_from_slice(&stack[..len]);
            vec.push(value);
            overflow = Some(vec);
            len = 0;
        }
    }
    if let Some(vec) = overflow.as_deref() {
        if !vec.is_empty() {
            apply_numeric_sgr_parameters(vec, style, palette);
        }
    } else if len > 0 {
        apply_numeric_sgr_parameters(&stack[..len], style, palette);
    }
}

/// Whether `ab_glyph` can shape `character` without substituting a `.notdef`
/// box or standalone spacing glyph that would break the terminal's column grid.
///
/// `SarasaMonoJ` carries zero-advance combining glyphs for Latin (`U+0300..=0x036F`)
/// and kana voiced marks (`U+3099..=0x309A`), whereas variation selectors,
/// zero-width format/control codepoints, and uncomposed Hangul jungseong/jongseong
/// have `terminal_character_columns(c) == 0` yet would render with non-zero
/// advance in `egui`'s non-GSUB shaper.
pub(crate) fn is_drawable_terminal_char(character: char) -> bool {
    terminal_character_columns(character) > 0
        || matches!(character as u32, 0x0300..=0x036F | 0x3099..=0x309A)
}

/// Writes conjoining Hangul jamo as the syllables they spell, by the Unicode
/// algorithm. macOS file names arrive decomposed, and the vowel and final are
/// zero-width, so drawn as they are only the leading consonant shows.
pub(crate) fn compose_hangul(text: &str) -> Cow<'_, str> {
    const BASE: u32 = 0xAC00;
    // Every code point in U+1161..=U+11C2 encodes in UTF-8 with lead byte 0xE1.
    if text.is_ascii() || !text.as_bytes().contains(&0xE1) {
        return Cow::Borrowed(text);
    }
    let jamo =
        |c: char, first: u32, count: u32| (c as u32).checked_sub(first).filter(|i| *i < count);
    if !text.chars().any(|c| ('\u{1161}'..='\u{11C2}').contains(&c)) {
        return Cow::Borrowed(text);
    }
    let mut out: Vec<char> = Vec::with_capacity(text.len() / 3);
    for c in text.chars() {
        let last = out.last().copied();
        let joined = last.and_then(|last| {
            if let (Some(l), Some(v)) = (jamo(last, 0x1100, 19), jamo(c, 0x1161, 21)) {
                return char::from_u32(BASE + (l * 21 + v) * 28);
            }
            // Only a syllable with no final takes one.
            let open = jamo(last, BASE, 11_172).is_some_and(|s| s % 28 == 0);
            let t = jamo(c, 0x11A8, 27).filter(|_| open)?;
            char::from_u32(last as u32 + t + 1)
        });
        match (joined, out.last_mut()) {
            (Some(joined), Some(last)) => *last = joined,
            _ => out.push(c),
        }
    }
    Cow::Owned(out.into_iter().collect())
}

/// `job` as it is drawn. The layouts keep the original bytes for copy and
/// search; only the shaped copy is composed.
fn drawn_terminal_job(job: &LayoutJob) -> LayoutJob {
    if matches!(compose_hangul(&job.text), Cow::Borrowed(_)) {
        return job.clone();
    }
    let mut drawn = job.clone();
    drawn.text.clear();
    drawn.sections.clear();
    let mut from = 0;
    for (index, section) in job.sections.iter().enumerate() {
        // Up to the next section, so the jamo no section covers come along.
        let to = job
            .sections
            .get(index + 1)
            .map_or(job.text.len(), |next| next.byte_range.start.0);
        append_terminal_job_text(&mut drawn, &job.text[from..to], section.format.clone());
        from = to;
    }
    drawn
}

/// Append `text` as it is drawn: Hangul composed, and sections only where a
/// glyph may go. For jobs nothing copies from.
pub(crate) fn append_terminal_job_text(job: &mut LayoutJob, text: &str, format: TextFormat) {
    append_terminal_verbatim(job, &compose_hangul(text), format);
}

/// Append `text` into `job.text` verbatim (preserving copy and search byte-for-byte)
/// while emitting `LayoutSection`s only over codepoints `is_drawable_terminal_char`
/// accepts so zero-width selectors never drift subsequent columns or overflow a caret.
fn append_terminal_verbatim(job: &mut LayoutJob, text: &str, format: TextFormat) {
    if text.is_empty() {
        return;
    }
    // `append` may widen the last section of the same format, which would draw
    // the uncovered bytes before this text.
    let covered = job
        .sections
        .last()
        .is_none_or(|section| section.byte_range.end.0 == job.text.len());
    if covered
        && (text.bytes().all(|b| (0x20..0x7f).contains(&b))
            || text.chars().all(is_drawable_terminal_char))
    {
        job.append(text, 0.0, format);
        return;
    }
    let base_offset = job.text.len();
    job.text.push_str(text);
    let mut run_start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_drawable_terminal_char(ch) {
            run_start.get_or_insert(idx);
        } else if let Some(start) = run_start.take() {
            job.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(base_offset + start)
                    ..egui::text::ByteIndex(base_offset + idx),
                format: format.clone(),
            });
        }
    }
    if let Some(start) = run_start {
        job.sections.push(egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: egui::text::ByteIndex(base_offset + start)
                ..egui::text::ByteIndex(base_offset + text.len()),
            format,
        });
    }
}

#[inline]
fn resolve_terminal_colors(style: TerminalTextStyle, palette: &Palette) -> (Color32, Color32) {
    let foreground = style.foreground.unwrap_or(if style.bright {
        palette.ansi_bright[7]
    } else {
        palette.terminal_fg
    });
    if style.inverse {
        (style.background.unwrap_or(palette.terminal_bg), foreground)
    } else {
        (foreground, style.background.unwrap_or(Color32::TRANSPARENT))
    }
}

#[inline]
fn append_terminal_text_fast(
    job: &mut LayoutJob,
    text: &str,
    all_printable_ascii: bool,
    style: TerminalTextStyle,
    palette: &Palette,
) {
    if text.is_empty() {
        return;
    }
    let (color, background) = resolve_terminal_colors(style, palette);
    if all_printable_ascii {
        let base_offset = job.text.len();
        let covered = job
            .sections
            .last()
            .is_none_or(|section| section.byte_range.end.0 == base_offset);
        if covered {
            job.text.push_str(text);
            let end = egui::text::ByteIndex(job.text.len());
            if let Some(last) = job.sections.last_mut() {
                if last.format.color == color
                    && last.format.background == background
                    && last.format.font_id == FontId::monospace(MONOSPACE_SIZE)
                    && !last.format.italics
                    && last.format.underline == egui::Stroke::NONE
                    && last.format.strikethrough == egui::Stroke::NONE
                {
                    last.byte_range.end = end;
                    return;
                }
            }
            job.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(base_offset)..end,
                format: TextFormat {
                    font_id: FontId::monospace(MONOSPACE_SIZE),
                    color,
                    background,
                    ..Default::default()
                },
            });
            return;
        }
    }
    append_terminal_verbatim(
        job,
        text,
        TextFormat {
            font_id: FontId::monospace(MONOSPACE_SIZE),
            color,
            background,
            ..Default::default()
        },
    );
}

/// Lay out one captured line, returning the SGR state the next line starts in.
/// A colour a CLI opens on one line stays open until it resets it, so the style
/// has to survive the line break the same way it does in a real terminal.
pub(crate) fn append_terminal_line(
    job: &mut LayoutJob,
    line: &str,
    mut style: TerminalTextStyle,
    palette: &Palette,
) -> TerminalTextStyle {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut text_start = 0;
    let mut index = 0;
    let mut run_printable_ascii = true;

    while index < len {
        let b = bytes[index];
        if b != 0x1b {
            if !(0x20..0x7f).contains(&b) {
                run_printable_ascii = false;
            }
            index += 1;
            continue;
        }
        let esc_index = index;
        if esc_index + 1 < len && bytes[esc_index + 1] == b'[' {
            let sequence_start = esc_index + 2;
            let mut sequence_end = sequence_start;
            while sequence_end < len && !(0x40..=0x7e).contains(&bytes[sequence_end]) {
                sequence_end += 1;
            }
            if sequence_end >= len {
                run_printable_ascii = false;
                break;
            }
            if esc_index > text_start {
                append_terminal_text_fast(
                    job,
                    &line[text_start..esc_index],
                    run_printable_ascii,
                    style,
                    palette,
                );
            }
            if bytes[sequence_end] == b'm' {
                apply_terminal_sgr(&line[sequence_start..sequence_end], &mut style, palette);
            }
            index = sequence_end + 1;
            text_start = index;
            run_printable_ascii = true;
        } else if esc_index + 1 < len && bytes[esc_index + 1] == b']' {
            // OSC: a hyperlink (`ESC ]8;;URL ESC \`), a window title, and the
            // like. None of it is text. Dropping only the `ESC` left
            // `]8;id=…;https://…\` on screen beside the link's own label.
            if esc_index > text_start {
                append_terminal_text_fast(
                    job,
                    &line[text_start..esc_index],
                    run_printable_ascii,
                    style,
                    palette,
                );
            }
            let Some(end) = crate::util::operating_system_command_end(bytes, esc_index + 2) else {
                // Cut off by the end of the line: the rest is not text either.
                return style;
            };
            index = end;
            text_start = index;
            run_printable_ascii = true;
        } else {
            run_printable_ascii = false;
            index = esc_index + 1;
        }
    }
    if text_start < len {
        append_terminal_text_fast(
            job,
            &line[text_start..],
            run_printable_ascii,
            style,
            palette,
        );
    }
    style
}

/// The OSC 8 hyperlinks on one captured line: where each label sits, in the
/// cells the pane draws, and the URL it points at.
///
/// The label is what a terminal shows and what a click on it opens, so the URL
/// has to come from the raw line — the laid-out row no longer carries it. Only
/// `http`/`https` are kept: a label is chosen by whatever printed it, and an
/// arbitrary scheme behind a friendly label is not something to hand to `open`.
pub(crate) fn terminal_hyperlinks(line: &str) -> Vec<TerminalTarget> {
    let bytes = line.as_bytes();
    let mut links = Vec::new();
    let mut column = 0usize;
    let mut open: Option<(usize, String)> = None;
    let mut text_start = 0;
    let mut index = 0;
    let mut close = |open: &mut Option<(usize, String)>, column: usize| {
        if let Some((start, url)) = open.take() {
            if column > start {
                links.push(TerminalTarget {
                    column: start,
                    columns: column - start,
                    kind: TerminalTargetKind::Url(url),
                });
            }
        }
    };

    while let Some(esc_offset) = bytes[index..].iter().position(|&byte| byte == 0x1b) {
        let esc_index = index + esc_offset;
        column += terminal_display_columns(&line[text_start..esc_index]);
        match bytes.get(esc_index + 1) {
            Some(b'[') => {
                let Some(offset) = bytes[esc_index + 2..]
                    .iter()
                    .position(|byte| (0x40..=0x7e).contains(byte))
                else {
                    // As `append_terminal_line` does: the rest is drawn as text.
                    text_start = esc_index;
                    break;
                };
                index = esc_index + 2 + offset + 1;
            }
            Some(b']') => {
                let Some(end) = crate::util::operating_system_command_end(bytes, esc_index + 2)
                else {
                    close(&mut open, column);
                    return links;
                };
                let body = line[esc_index + 2..end]
                    .trim_end_matches('\u{7}')
                    .trim_end_matches("\u{1b}\\");
                if let Some(rest) = body.strip_prefix("8;") {
                    // `8;params;URI` — an empty URI closes the link.
                    let uri = rest.split_once(';').map_or("", |(_, uri)| uri);
                    close(&mut open, column);
                    let web = uri.starts_with("https://") || uri.starts_with("http://");
                    if web && !uri.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
                        open = Some((column, uri.to_owned()));
                    }
                }
                index = end;
            }
            _ => index = esc_index + 1,
        }
        text_start = index;
    }
    column += terminal_display_columns(&line[text_start..]);
    close(&mut open, column);
    links
}

fn layout_terminal_chunk(
    chunk: &str,
    mut style: TerminalTextStyle,
    palette: &Palette,
) -> (Vec<LayoutJob>, TerminalTextStyle) {
    let mut jobs = Vec::with_capacity(chunk.len() / 64 + 1);
    for raw_line in chunk.split('\n') {
        let line = clean_terminal_line(raw_line);
        let mut job = LayoutJob::default();
        if line.len() > 32 {
            job.text.reserve(line.len() / 2);
            job.sections.reserve(8);
        }
        style = append_terminal_line(&mut job, &line, style, palette);
        jobs.push(job);
    }
    (jobs, style)
}

/// One layout job per captured line. The terminal pane draws thousands of
/// lines, and egui lays out a whole job even where it is scrolled out of sight,
/// so the buffer is split at the line the viewport can skip rather than handed
/// over as one long block of text.
pub(crate) fn terminal_line_layouts(output: &str, palette: &Palette) -> Vec<LayoutJob> {
    let threads = if output.len() >= 64 * 1024 {
        std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(1)
            .min(8)
    } else {
        1
    };
    if threads <= 1 {
        return layout_terminal_chunk(output, TerminalTextStyle::default(), palette).0;
    }

    let bytes = output.as_bytes();
    let mut splits = Vec::with_capacity(threads + 1);
    splits.push(0usize);
    for t in 1..threads {
        let target = output.len() * t / threads;
        let Some(&prev) = splits.last() else { break };
        if target <= prev {
            continue;
        }
        if let Some(rel) = bytes[target..].iter().position(|&b| b == b'\n') {
            let cut = target + rel + 1;
            if cut < output.len() && cut > prev {
                splits.push(cut);
            }
        }
    }
    splits.push(output.len());
    if splits.len() <= 2 {
        return layout_terminal_chunk(output, TerminalTextStyle::default(), palette).0;
    }

    let chunk_count = splits.len() - 1;
    let mut slices = Vec::with_capacity(chunk_count);
    for idx in 0..chunk_count {
        let start = splits[idx];
        let end = splits[idx + 1];
        // Every non-final chunk ends right after `\n`; strip that single
        // delimiter so concatenating `split('\n')` across chunks matches
        // `output.split('\n')` identically.
        let slice = if idx + 1 < chunk_count {
            &output[start..end - 1]
        } else {
            &output[start..end]
        };
        slices.push(slice);
    }

    let mut results: Vec<(Vec<LayoutJob>, TerminalTextStyle)> = std::thread::scope(|scope| {
        let handles: Vec<_> = slices
            .iter()
            .copied()
            .map(|slice| {
                scope.spawn(move || {
                    layout_terminal_chunk(slice, TerminalTextStyle::default(), palette)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let mut total_lines = 0usize;
    let mut carry = TerminalTextStyle::default();
    for idx in 0..chunk_count {
        if idx > 0 && carry != TerminalTextStyle::default() {
            results[idx] = layout_terminal_chunk(slices[idx], carry, palette);
        }
        total_lines += results[idx].0.len();
        carry = results[idx].1;
    }
    let mut out = Vec::with_capacity(total_lines);
    for (jobs, _) in results {
        out.extend(jobs);
    }
    out
}

static NEXT_TERMINAL_LINE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_terminal_line_id() -> u64 {
    NEXT_TERMINAL_LINE_ID.fetch_add(1, Ordering::Relaxed)
}

fn clean_terminal_line(raw_line: &str) -> Cow<'_, str> {
    if !raw_line.contains('\r') {
        Cow::Borrowed(raw_line)
    } else if let Some(stripped) = raw_line.strip_suffix('\r') {
        if !stripped.contains('\r') {
            Cow::Borrowed(stripped)
        } else {
            Cow::Owned(stripped.replace('\r', ""))
        }
    } else {
        Cow::Owned(raw_line.replace('\r', ""))
    }
}

fn hash_clean_line(line: &str) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    let bytes = line.as_bytes();
    let mut hash: u64 = (bytes.len() as u64).wrapping_mul(K) ^ 0x9e37_79b9_7f4a_7c15;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        hash = (hash.rotate_left(5) ^ word).wrapping_mul(K);
    }
    for &byte in remainder {
        hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(K);
    }
    hash ^= hash >> 32;
    hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^= hash >> 32;
    hash
}

#[derive(Clone, Debug)]
pub(crate) struct CachedTerminalLine {
    pub(crate) line_id: u64,
    pub(crate) style_in: TerminalTextStyle,
    pub(crate) style_out: TerminalTextStyle,
    pub(crate) raw_hash: u64,
    pub(crate) raw: Box<str>,
    pub(crate) job: LayoutJob,
}

#[derive(Clone, Debug)]
pub(crate) struct IncrementalTerminalLayout {
    pub(crate) theme: AppTheme,
    pub(crate) lines: Vec<Arc<CachedTerminalLine>>,
    #[cfg(test)]
    parsed_lines: usize,
    dirty_lines: Vec<usize>,
}

pub(crate) fn app_theme_code(theme: AppTheme) -> u8 {
    match theme {
        AppTheme::Dark => 0,
        AppTheme::Light => 1,
        AppTheme::HighContrast => 2,
    }
}

pub(crate) fn app_theme_from_code(code: u8) -> AppTheme {
    match code {
        1 => AppTheme::Light,
        2 => AppTheme::HighContrast,
        _ => AppTheme::Dark,
    }
}

impl IncrementalTerminalLayout {
    #[cfg(test)]
    pub(crate) fn parsed_lines(&self) -> usize {
        self.parsed_lines
    }

    pub(crate) fn take_dirty_lines(&mut self) -> Vec<usize> {
        let mut out = std::mem::take(&mut self.dirty_lines);
        out.shrink_to_fit();
        out
    }
}

/// Incremental line-level ANSI layout (change 292).
/// Strips `\r` per line without allocating a whole-buffer copy and reuses
/// cached `LayoutJob`s and monotonic `line_id`s whenever `(theme, style_in, raw)`
/// matches across in-place TUI updates or scrollback shifts.
pub(crate) fn terminal_line_layouts_incremental(
    output: &str,
    theme: AppTheme,
    previous: Option<&IncrementalTerminalLayout>,
) -> (IncrementalTerminalLayout, Vec<LayoutJob>, Vec<u64>) {
    let palette = theme.palette();
    let prev_lines = previous
        .filter(|prev| prev.theme == theme)
        .map(|prev| prev.lines.as_slice());

    let mut shift: usize = 0;
    if let Some(prev) = prev_lines {
        let mut first_line: Option<(usize, Cow<'_, str>)> = None;
        let mut anchor: Option<(usize, Cow<'_, str>)> = None;
        for (idx, raw_line) in output.split('\n').take(32).enumerate() {
            let clean = clean_terminal_line(raw_line);
            if idx == 0 {
                first_line = Some((0, clean.clone()));
            }
            if !clean.is_empty() {
                anchor = Some((idx, clean));
                break;
            }
        }
        if let Some((anchor_idx, anchor_str)) = anchor.or(first_line) {
            if !prev
                .get(anchor_idx)
                .is_some_and(|entry| entry.raw.as_ref() == anchor_str.as_ref())
            {
                let anchor_hash = hash_clean_line(&anchor_str);
                let search_end = prev.len().min(anchor_idx.saturating_add(1024));
                for (cand, entry) in prev
                    .iter()
                    .enumerate()
                    .take(search_end)
                    .skip(anchor_idx + 1)
                {
                    if entry.raw_hash == anchor_hash && entry.raw.as_ref() == anchor_str.as_ref() {
                        shift = cand - anchor_idx;
                        break;
                    }
                }
            }
        }
    }

    let est_lines = prev_lines.map_or(64, |p| p.len());
    let mut next_lines = Vec::with_capacity(est_lines);
    let mut jobs = Vec::with_capacity(est_lines);
    let mut line_ids = Vec::with_capacity(est_lines);
    let mut dirty_lines = Vec::new();
    #[cfg(test)]
    let mut parsed_lines = 0;
    let mut style = TerminalTextStyle::default();
    let mut running_offset = shift as isize;

    for (idx, raw_line) in output.split('\n').enumerate() {
        let clean_line = clean_terminal_line(raw_line);
        let clean_ref = clean_line.as_ref();
        let mut lazy_hash: Option<u64> = None;
        let mut get_hash = || *lazy_hash.get_or_insert_with(|| hash_clean_line(clean_ref));

        let matched = prev_lines.and_then(|prev| {
            let shifted_idx = idx.checked_add_signed(running_offset);
            if let Some(cand) = shifted_idx {
                if let Some(entry) = prev
                    .get(cand)
                    .filter(|e| e.style_in == style && e.raw.as_ref() == clean_ref)
                {
                    return Some((cand, entry));
                }
            }
            if running_offset != 0 {
                if let Some(entry) = prev
                    .get(idx)
                    .filter(|e| e.style_in == style && e.raw.as_ref() == clean_ref)
                {
                    return Some((idx, entry));
                }
            }
            let h = get_hash();
            let base = shifted_idx.unwrap_or(idx);
            for delta in 1..=8_usize {
                if let Some(cand) = base.checked_add(delta) {
                    if let Some(entry) = prev.get(cand).filter(|e| {
                        e.style_in == style && e.raw_hash == h && e.raw.as_ref() == clean_ref
                    }) {
                        return Some((cand, entry));
                    }
                }
                if let Some(cand) = base.checked_sub(delta) {
                    if let Some(entry) = prev.get(cand).filter(|e| {
                        e.style_in == style && e.raw_hash == h && e.raw.as_ref() == clean_ref
                    }) {
                        return Some((cand, entry));
                    }
                }
            }
            None
        });

        if let Some((matched_idx, entry)) = matched {
            let same_shifted_slot = matched_idx == idx.saturating_add(shift)
                || prev_lines
                    .and_then(|prev| prev.get(idx.saturating_add(shift)))
                    .is_some_and(|e| e.raw.as_ref() == clean_ref);
            running_offset = matched_idx as isize - idx as isize;
            if !same_shifted_slot {
                dirty_lines.push(idx);
            }
            style = entry.style_out;
            line_ids.push(entry.line_id);
            jobs.push(entry.job.clone());
            next_lines.push(Arc::clone(entry));
        } else {
            let raw_hash = get_hash();
            let style_in = style;
            let mut job = LayoutJob::default();
            let style_out = append_terminal_line(&mut job, clean_ref, style_in, palette);
            style = style_out;
            let line_id = next_terminal_line_id();
            #[cfg(test)]
            {
                parsed_lines += 1;
            }
            dirty_lines.push(idx);
            line_ids.push(line_id);
            jobs.push(job.clone());
            next_lines.push(Arc::new(CachedTerminalLine {
                line_id,
                style_in,
                style_out,
                raw_hash,
                raw: clean_line.into_owned().into_boxed_str(),
                job,
            }));
        }
    }

    (
        IncrementalTerminalLayout {
            theme,
            lines: next_lines,
            #[cfg(test)]
            parsed_lines,
            dirty_lines,
        },
        jobs,
        line_ids,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerminalPreeditUpdate {
    Unchanged,
    Set(String),
    Clear,
}

/// What one event means to a terminal pane.
#[derive(Debug, PartialEq)]
pub(crate) enum TerminalStroke<'a> {
    /// Typed or committed text.
    Text(&'a str),
    Paste(&'a str),
    Key(egui::Key, egui::Modifiers),
    Copy,
}

/// A frame's events as a terminal reads them, in order, for both the PTY and
/// the tmux encoder.
///
/// Where Operon reads the keyboard itself (change 367) a key event is always
/// the application's: the input method kept the ones it wanted. Otherwise
/// (winit's reading, and the suite's hand-built frames) each confirmed
/// conversion owns one Enter wherever it falls (lesson 016), and editing keys
/// are the input method's while it is composing at that point of the frame.
pub(crate) fn terminal_strokes(
    events: &[egui::Event],
    is_preediting: bool,
) -> (Vec<TerminalStroke<'_>>, TerminalPreeditUpdate) {
    let mut enters_the_ime_owns = crate::text_input::enters_the_ime_owns(events);
    let filtered = !crate::text_input::owns_keyboard();
    let mut composing = is_preediting;
    let mut update = TerminalPreeditUpdate::Unchanged;
    let mut strokes = Vec::new();
    let mut events = events.iter().peekable();
    while let Some(event) = events.next() {
        match event {
            egui::Event::Copy => strokes.push(TerminalStroke::Copy),
            egui::Event::Text(text) if !text.is_empty() => strokes.push(TerminalStroke::Text(text)),
            egui::Event::Paste(text) if !text.is_empty() => {
                strokes.push(TerminalStroke::Paste(text));
            }
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                composing = !text.is_empty();
                update = if composing {
                    TerminalPreeditUpdate::Set(text.clone())
                } else {
                    TerminalPreeditUpdate::Clear
                };
            }
            egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                composing = false;
                update = TerminalPreeditUpdate::Clear;
                if !text.is_empty() {
                    strokes.push(TerminalStroke::Text(text));
                }
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if enters_the_ime_owns > 0 && *key == egui::Key::Enter {
                    enters_the_ime_owns -= 1;
                    continue;
                }
                if filtered
                    && composing
                    && matches!(
                        key,
                        egui::Key::Backspace
                            | egui::Key::ArrowDown
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowLeft
                            | egui::Key::ArrowRight
                            | egui::Key::Escape
                            | egui::Key::Enter
                    )
                {
                    continue;
                }
                // An ⌥ chord that typed something arrives as the key, then the
                // text. It sends one of the two: the text, except that a
                // letter turned into a symbol (∫ on the US layout) is Meta.
                let option = modifiers.alt && !modifiers.ctrl && !modifiers.command;
                let typed = match events.peek() {
                    Some(egui::Event::Text(text)) if option && !is_editing_key(*key) => Some(text),
                    _ => None,
                };
                if let Some(text) = typed {
                    events.next();
                    let letter = matches!(key.name().as_bytes(), [b'A'..=b'Z']);
                    if !letter || text.is_ascii() {
                        strokes.push(TerminalStroke::Text(text));
                        continue;
                    }
                }
                strokes.push(TerminalStroke::Key(*key, *modifiers));
            }
            _ => {}
        }
    }
    (strokes, update)
}

/// Keys that never type, so text after one is another press's.
fn is_editing_key(key: egui::Key) -> bool {
    use egui::Key;
    matches!(
        key,
        Key::Enter
            | Key::Tab
            | Key::Backspace
            | Key::Escape
            | Key::Insert
            | Key::Delete
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
    )
}

pub(crate) fn terminal_input_events(
    ctx: &egui::Context,
    is_preediting: bool,
) -> (Vec<TerminalInput>, TerminalPreeditUpdate) {
    ctx.input(|input| {
        let (strokes, preedit_update) = terminal_strokes(&input.events, is_preediting);
        let inputs = strokes
            .into_iter()
            .filter_map(|stroke| match stroke {
                TerminalStroke::Text(text) => Some(TerminalInput::Text(text.to_owned())),
                // Bracketed by tmux, so lines do not submit one by one.
                TerminalStroke::Paste(text) => Some(TerminalInput::Paste(strip_paste_end(text))),
                TerminalStroke::Key(key, modifiers) => {
                    terminal_key_binding(key, modifiers).map(TerminalInput::Key)
                }
                TerminalStroke::Copy => None,
            })
            .collect();
        (inputs, preedit_update)
    })
}

/// Where the clause being converted is kept, in characters of the pre-edit.
/// Only the pane with the keyboard shows one, so one slot serves.
fn preedit_clause_id() -> egui::Id {
    egui::Id::unique("terminal-preedit-clause")
}

fn preedit_clause(ctx: &egui::Context) -> std::ops::Range<usize> {
    ctx.data(|data| data.get_temp(preedit_clause_id()))
        .unwrap_or(0..0)
}

/// Brings a pane's pre-edit up to this frame before it is painted: dropped
/// unless the pane has held the keyboard since the last frame, then moved on by
/// this frame's events. Returns whether it was composing before them.
///
/// A composition belongs to no frame after its pane lets go. The input method
/// says it ended in a frame the pane no longer reads, so a kept one stayed on
/// screen and swallowed Backspace on return (change 153).
pub(crate) fn sync_terminal_preedit(
    ctx: &egui::Context,
    terminal_id: egui::Id,
    preedits: &mut HashMap<Uuid, String>,
    session_id: Uuid,
) -> bool {
    let (focused, held) = ctx.memory(|memory| {
        (
            memory.has_focus(terminal_id),
            memory.had_focus_last_frame(terminal_id),
        )
    });
    if !focused || !held {
        preedits.remove(&session_id);
    }
    let was_preediting = preedits.contains_key(&session_id);
    if !focused {
        return false;
    }
    let latest = ctx.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text,
                active_range_chars,
            }) => Some((text.clone(), active_range_chars.clone())),
            egui::Event::Ime(egui::ImeEvent::Commit(_)) => Some((String::new(), None)),
            _ => None,
        })
    });
    if let Some((text, clause)) = latest {
        ctx.data_mut(|data| data.insert_temp(preedit_clause_id(), clause.unwrap_or(0..0)));
        if text.is_empty() {
            preedits.remove(&session_id);
        } else {
            preedits.insert(session_id, text);
        }
    }
    was_preediting
}

/// Which way the find bar steps this frame — `Some(true)` for Enter,
/// `Some(false)` for Shift+Enter — and whether a conversion is still open
/// after it.
///
/// The same reading as `terminal_input_events`, for a field rather than a
/// pane: each confirmed conversion owns one Enter wherever it falls in the
/// frame (lesson 016), and an Enter while a preedit is showing is the IME's.
pub(crate) fn find_bar_step(events: &[egui::Event], composing: bool) -> (Option<bool>, bool) {
    let mut enters_the_ime_owns = crate::text_input::enters_the_ime_owns(events);
    let mut composing = composing;
    let mut step = None;
    for event in events {
        match event {
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => composing = !text.is_empty(),
            egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                composing = false;
            }
            egui::Event::Key {
                key: egui::Key::Enter,
                pressed: true,
                modifiers,
                ..
            } => {
                if enters_the_ime_owns > 0 {
                    enters_the_ime_owns -= 1;
                    continue;
                }
                if composing {
                    continue;
                }
                if modifiers.is_none() {
                    step = Some(true);
                } else if modifiers.shift_only() {
                    step = Some(false);
                }
            }
            _ => {}
        }
    }
    (step, composing)
}

pub(crate) fn terminal_key_binding(key: egui::Key, modifiers: egui::Modifiers) -> Option<String> {
    // Keep macOS application shortcuts under the app's control. Ctrl remains
    // available for terminal conventions such as Ctrl+C and Ctrl+R.
    if modifiers.command {
        return None;
    }
    // Shift+Enter is a newline in an agent's input, Enter a submit. tmux
    // writes `\r` for `S-Enter` as for `Enter`, so the Shift cannot ride on
    // the Enter; send what Ctrl+J sends instead — the LF a terminal set up for
    // Shift+Enter sends, which Claude Code, Codex, and Antigravity CLI read as
    // a newline (change 264). Exactly Shift: Ctrl or Option keep their chords.
    if key == egui::Key::Enter && modifiers.matches_exact(egui::Modifiers::SHIFT) {
        return terminal_key_binding(egui::Key::J, egui::Modifiers::CTRL);
    }
    let named = match key {
        egui::Key::ArrowDown => Some("Down"),
        egui::Key::ArrowLeft => Some("Left"),
        egui::Key::ArrowRight => Some("Right"),
        egui::Key::ArrowUp => Some("Up"),
        egui::Key::Escape => Some("Escape"),
        egui::Key::Tab if modifiers.shift => Some("BTab"),
        egui::Key::Tab => Some("Tab"),
        egui::Key::Backspace => Some("BSpace"),
        egui::Key::Enter => Some("Enter"),
        egui::Key::Insert => Some("IC"),
        egui::Key::Delete => Some("DC"),
        egui::Key::Home => Some("Home"),
        egui::Key::End => Some("End"),
        egui::Key::PageUp => Some("PPage"),
        egui::Key::PageDown => Some("NPage"),
        egui::Key::F1
        | egui::Key::F2
        | egui::Key::F3
        | egui::Key::F4
        | egui::Key::F5
        | egui::Key::F6
        | egui::Key::F7
        | egui::Key::F8
        | egui::Key::F9
        | egui::Key::F10
        | egui::Key::F11
        | egui::Key::F12 => return Some(format!("{key:?}")),
        _ => None,
    };
    if modifiers.ctrl {
        // The control codes with no letter: Esc, FS, GS and US. Only with
        // Ctrl — with Option these keys type a mark, which arrives as text.
        let mark = match key {
            egui::Key::OpenBracket => Some("["),
            egui::Key::Backslash => Some("\\"),
            egui::Key::CloseBracket => Some("]"),
            egui::Key::Slash | egui::Key::Minus => Some("/"),
            _ => None,
        };
        return terminal_control_key(key)
            .or(mark)
            .or(named)
            .map(|key| format!("C-{key}"));
    }
    if modifiers.alt {
        return named
            .map(|key| format!("M-{key}"))
            .or_else(|| terminal_control_key(key).map(|key| format!("M-{key}")));
    }
    named.map(str::to_owned)
}

pub(crate) fn terminal_control_key(key: egui::Key) -> Option<&'static str> {
    match key {
        egui::Key::A => Some("a"),
        egui::Key::B => Some("b"),
        egui::Key::C => Some("c"),
        egui::Key::D => Some("d"),
        egui::Key::E => Some("e"),
        egui::Key::F => Some("f"),
        egui::Key::G => Some("g"),
        egui::Key::H => Some("h"),
        egui::Key::I => Some("i"),
        egui::Key::J => Some("j"),
        egui::Key::K => Some("k"),
        egui::Key::L => Some("l"),
        egui::Key::M => Some("m"),
        egui::Key::N => Some("n"),
        egui::Key::O => Some("o"),
        egui::Key::P => Some("p"),
        egui::Key::Q => Some("q"),
        egui::Key::R => Some("r"),
        egui::Key::S => Some("s"),
        egui::Key::T => Some("t"),
        egui::Key::U => Some("u"),
        egui::Key::V => Some("v"),
        egui::Key::W => Some("w"),
        egui::Key::X => Some("x"),
        egui::Key::Y => Some("y"),
        egui::Key::Z => Some("z"),
        egui::Key::Num0 => Some("0"),
        egui::Key::Num1 => Some("1"),
        egui::Key::Num2 => Some("2"),
        egui::Key::Num3 => Some("3"),
        egui::Key::Num4 => Some("4"),
        egui::Key::Num5 => Some("5"),
        egui::Key::Num6 => Some("6"),
        egui::Key::Num7 => Some("7"),
        egui::Key::Num8 => Some("8"),
        egui::Key::Num9 => Some("9"),
        egui::Key::Space => Some("Space"),
        egui::Key::Backspace => Some("BSpace"),
        _ => None,
    }
}

/// One terminal cell in the monospace face the person picked in Settings.
/// Every Sarasa variant keeps an exact 1:2 advance ratio between ASCII and CJK
/// characters, so a measured ASCII advance is the cell width and a CJK
/// character occupies precisely two columns.
/// One character cell of the monospaced face: the width of a space and the
/// height of a row. The terminal sizes its grid with it and the editor and the
/// diff pane place their gutters with it.
pub(crate) fn monospace_cell_size(ui: &egui::Ui) -> egui::Vec2 {
    let font = FontId::monospace(MONOSPACE_SIZE);
    ui.fonts_mut(|fonts| egui::vec2(fonts.glyph_width(&font, ' '), fonts.row_height(&font)))
}

/// The columns and rows tmux is told a pane of `viewport` has. At least the 36
/// columns the narrowest pane shows (`DOCK_CENTER_MIN_W`): the least was 40,
/// and such a pane cut the end off every full line (change 430).
pub(crate) fn terminal_grid_size(viewport: egui::Vec2, cell: egui::Vec2) -> (u16, u16) {
    // The pane draws each captured line as one row without re-wrapping it, so
    // the columns tmux wraps at have to be columns this viewport can show.
    // A small safety margin prevents a wrapped right-most glyph from causing
    // TUI status bars to jump between two rows while the window is resized,
    // and the last column stays clear of the strip the scroll bar is on.
    let columns = ((viewport.x - 28.0) / cell.x).floor().clamp(36.0, 400.0) as u16;
    let rows = ((viewport.y - 20.0) / cell.y).floor().clamp(12.0, 160.0) as u16;
    (columns, rows)
}

/// Draw the captured buffer one row per line, laying out only the rows on
/// screen. egui lays out a whole text block even where it is scrolled out of
/// sight, and this buffer is thousands of lines long. tmux has already wrapped
/// each line to the width it was told the pane has, so a captured line is one
/// row: re-wrapping here would split a line the terminal considers finished.
#[allow(clippy::too_many_arguments)]
pub(crate) fn terminal_rows(
    ui: &mut egui::Ui,
    lines: &[LayoutJob],
    viewport: egui::Vec2,
    row_height: f32,
    search: TerminalSearchOverlay<'_>,
    links: &mut TerminalLinkOverlay<'_>,
    cursor: Option<TerminalCursor>,
    context: Option<TerminalPaneContext<'_>>,
) -> TerminalRowsResult {
    // Terminal rows sit directly on top of each other. Any spacing here would
    // also be counted twice: `show_rows` reserves height per row from it.
    ui.spacing_mut().item_spacing.y = 0.0;
    let cell = terminal_cell_size(ui);
    // The pane's caret lives in the coordinate system the rows are drawn in,
    // not in the one the viewport measures from (change 155). The capture is
    // scrollback taller than the pane's grid, so the grid row has to be
    // renumbered into a row of the buffer before a rectangle can anchor to it.
    let caret_row: Option<Option<(usize, u16)>> = cursor.map(|cursor| {
        terminal_cursor_row(lines.len(), cursor.pane_rows, cursor.y).map(|row| (row, cursor.x))
    });
    // Named and salted per session. Two sibling `allocate_ui_with_layout` children
    // of one row share a `Ui::id` in egui 0.31 — `new_child` salts every
    // anonymous child with the same constant — so two unnamed scroll areas, this
    // one and the prompt timeline's, hash to the same `Id`. Salting by session_id
    // isolates persistent scroll positions between workspace tabs.
    let session_salt = context.as_ref().map(|c| c.session_id);
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("terminal-rows", session_salt))
        .auto_shrink([false, false])
        .max_height(viewport.y)
        .stick_to_bottom(search.scroll_to.is_none());
    if let Some(line) = search.scroll_to {
        // Put the row a third of the way down rather than at the very top, so
        // what is above the match is visible too — a match with no context is
        // a match you have to scroll away from to understand.
        // No further than the end: egui clamps only after drawing, so one frame
        // would show the last rows at the top of an empty pane.
        let end = (lines.len() as f32 * row_height - viewport.y).max(0.0);
        let offset = (line as f32 * row_height - viewport.y / 3.0).clamp(0.0, end);
        area = area.vertical_scroll_offset(offset);
    }
    // The pane's content width, measured on the outer ui: once the scroll
    // area is inside its closure the clip is measured from the laid-out
    // content, so it offers no bound against a stale capture that came from a
    // wider grid.
    let pane_width = ui.available_width();
    let mut under_pointer = None;
    let mut caret = None;
    let mut caret_glyph = TerminalCaretGlyph::default();
    area.show_rows(ui, row_height, lines.len(), |ui, rows| {
        let first = rows.start;
        let top = ui.cursor().top();
        // The caret is a row of this buffer now, so it anchors exactly where a
        // highlighted match anchors — and `show_rows` only ever shows rows that
        // are visible, so a caret the person scrolled away reports none.
        let (computed_caret, computed_glyph) = if let Some(Some((row, column))) = caret_row {
            // A caret scrolled above the viewport has its row before the band's
            // start (egui's end-of-content clamp can put a full-screen TUI's
            // cursor there): offset_rows must abort rather than underflow.
            let placed = rows.contains(&row).then(|| {
                let offset_rows = row - first;
                let span = terminal_cursor_cell(&lines[row].text, column);
                let rect = egui::Rect::from_min_size(
                    egui::pos2(ui.min_rect().left() + span.column as f32 * cell.x, top),
                    egui::vec2(span.columns as f32 * cell.x, cell.y),
                )
                .translate(egui::vec2(0.0, offset_rows as f32 * row_height));
                (rect, TerminalCaretGlyph::from_str(span.text))
            });
            // The box belongs on a cell the viewer can see, all of it. egui
            // serves one spare row past the viewport's bottom (`show_rows`
            // adds +1 to the served range), and the band's y clip already
            // includes the space the scrollbar reserve animates away — so a
            // caret a half cell below the viewport still passes the clip.
            // Full containment against that clip is the bound. Horizontally
            // the clip overlays the pane's whole width (minus the bar
            // reserve), so the pane's own reserved width, measured on the
            // outer ui, is what stops a capture from before a resize from
            // painting past the frame. The tolerance is sub-pixel slack for
            // float noise between the two measurements: half a pixel, about a
            // sixteenth of a cell. egui 0.37 rounds the scroll offset to a whole
            // pixel while the clip keeps the panel's edge, so the same
            // sub-pixel slack applies vertically; it does not reach the spare
            // row, which is a whole cell past the edge (change 295).
            if let Some((rect, glyph)) = placed {
                let clip = ui.clip_rect();
                let inner_right = ui.min_rect().left() + pane_width;
                let slack = 0.5;
                if rect.min.y >= clip.min.y - slack
                    && rect.max.y <= clip.max.y + slack
                    && rect.min.x >= clip.min.x
                    && rect.max.x <= inner_right + slack
                {
                    (Some(rect), glyph)
                } else {
                    (None, TerminalCaretGlyph::default())
                }
            } else {
                (None, TerminalCaretGlyph::default())
            }
        } else {
            (None, TerminalCaretGlyph::default())
        };

        let egui_ctx = ui.ctx().clone();
        let pixels_per_point_bits = egui_ctx.pixels_per_point().to_bits();
        let cached_galleys_storage = context.map(|ctx| {
            let key = TerminalPaneKey {
                session_id: ctx.session_id,
                visible_rows: (rows.start, rows.end),
                output_generation: ctx.output_generation,
                theme: ctx.theme,
                pixels_per_point_bits,
            };
            ctx.cache
                .get_or_render_rows(&egui_ctx, ctx.session_id, &key, lines, ctx.line_ids)
        });

        // Placed for this frame's pane, never cached: the pane moves and
        // resizes without its rows changing.
        caret = computed_caret;
        caret_glyph = computed_glyph;
        let hover_pos = ui.input(|input| input.pointer.hover_pos());

        for (offset, line) in lines[rows.clone()].iter().enumerate() {
            let line_idx = first + offset;
            let y = top + offset as f32 * row_height;
            let row_pos = egui::pos2(ui.min_rect().left(), y);
            let row_rect = egui::Rect::from_min_size(
                row_pos,
                egui::vec2(ui.min_rect().width().max(pane_width), row_height),
            );

            // Only the rows the viewport asked for, so the cost of a search is
            // the size of the pane and never the size of the scrollback.
            if !search.matches.is_empty() {
                let start_match = search
                    .matches
                    .partition_point(|found| found.line < line_idx);
                for (rel_idx, found) in search.matches[start_match..].iter().enumerate() {
                    if found.line != line_idx {
                        break;
                    }
                    let index = start_match + rel_idx;
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(ui.min_rect().left() + found.column as f32 * cell.x, y),
                        egui::vec2(found.columns as f32 * cell.x, row_height),
                    );
                    ui.painter().rect_filled(
                        rect,
                        1.0,
                        if search.current == Some(index) {
                            search.palette.selection_border
                        } else {
                            search.palette.selection
                        },
                    );
                }
            }

            if let Some(galleys) = cached_galleys_storage {
                if let Some(Some(galley)) = galleys.get(offset) {
                    ui.painter()
                        .galley(row_pos, Arc::clone(galley), search.palette.terminal_fg);
                }
                ui.add_space(row_height);
            } else if line.is_empty() {
                // A blank line still owns its row, or every line below it
                // would be drawn one row too high.
                ui.add_space(row_height);
            } else {
                ui.add(egui::Label::new(line.clone()).wrap_mode(egui::TextWrapMode::Extend));
            }

            if !line.is_empty() && hover_pos.is_some_and(|position| row_rect.contains(position)) {
                // Only the hovered row on screen is read for paths and links.
                let raw_line = links
                    .raw_output
                    .and_then(|raw| raw.split('\n').nth(line_idx));
                if let Some(kind) = terminal_row_links_at_pointer(
                    ui, hover_pos, &line.text, raw_line, row_rect, cell, links,
                ) {
                    under_pointer = Some(kind);
                }
            }
        }
    });
    TerminalRowsResult {
        hovered: under_pointer,
        caret,
        caret_glyph,
    }
}

/// What `terminal_rows` saw while it drew.
pub(crate) struct TerminalRowsResult {
    pub(crate) hovered: Option<TerminalTargetKind>,
    /// The caret's cell in screen coordinates, when the cursor's row is among
    /// the rows this frame drew. Scrolled away is nothing — a box that floats
    /// past the pane's edge is worse than no box.
    pub(crate) caret: Option<egui::Rect>,
    /// The character cluster under `caret`, bounded on the stack so row drawing
    /// never allocates per frame.
    pub(crate) caret_glyph: TerminalCaretGlyph,
}

/// The display-column span and cluster slice under a terminal cursor column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TerminalCursorCell<'a> {
    pub(crate) column: usize,
    pub(crate) columns: usize,
    pub(crate) text: &'a str,
}

/// The character cluster under the terminal caret, stored inline so `terminal_rows`
/// never allocates on the per-frame draw pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TerminalCaretGlyph {
    bytes: [u8; 32],
    len: u8,
}

impl TerminalCaretGlyph {
    pub(crate) fn from_str(text: &str) -> Self {
        let mut end = text.len().min(32);
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut bytes = [0u8; 32];
        bytes[..end].copy_from_slice(&text.as_bytes()[..end]);
        Self {
            bytes,
            len: end as u8,
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

/// Resolve the display-column span and borrowed cluster slice under `cursor_x`.
///
/// Base characters absorb any trailing zero-width combining or variation-selector
/// codepoints (`terminal_character_columns(c) == 0`). When `cursor_x` falls on
/// either column of a two-column glyph, `column` snaps to its lead column and
/// `columns` reports `2`; past the end of `line` (or on an empty line), returns
/// a single empty cell at `cursor_x`.
pub(crate) fn terminal_cursor_cell(line: &str, cursor_x: u16) -> TerminalCursorCell<'_> {
    let target = usize::from(cursor_x);
    let mut col = 0usize;
    let mut iter = line.char_indices().peekable();
    while let Some((byte_start, ch)) = iter.next() {
        let width = terminal_character_columns(ch);
        if width == 0 {
            continue;
        }
        let mut byte_end = byte_start + ch.len_utf8();
        while let Some(&(next_byte, next_ch)) = iter.peek() {
            if terminal_character_columns(next_ch) == 0 {
                byte_end = next_byte + next_ch.len_utf8();
                iter.next();
            } else {
                break;
            }
        }
        if target < col + width {
            return TerminalCursorCell {
                column: col,
                columns: width,
                text: &line[byte_start..byte_end],
            };
        }
        col += width;
    }
    TerminalCursorCell {
        column: target,
        columns: 1,
        text: "",
    }
}

/// Dirty-checking key for a pane's laid-out rows: exactly the inputs of a
/// row's galley. The pane's size is not one — rows are laid out unwrapped —
/// nor are the caret and search highlights, which are painted every frame, so
/// a window resize with unchanged output reuses every row (change 255).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalPaneKey {
    /// Identifies the session.
    pub(crate) session_id: Uuid,
    /// Range of visible rows (start, end) served by `ScrollArea::show_rows`.
    pub(crate) visible_rows: (usize, usize),
    /// Monotonically increasing counter bumped only when tmux outputs new content.
    pub(crate) output_generation: u64,
    /// Active theme (Dark/Light).
    pub(crate) theme: AppTheme,
    /// DPI scale factor bits (`pixels_per_point`).
    pub(crate) pixels_per_point_bits: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TerminalRowGalleyKey {
    line_id: u64,
    font_size_bits: u32,
    theme_code: u8,
    pixels_per_point_bits: u32,
}

/// Cached rendered representation of one terminal pane.
pub(crate) struct CachedTerminalPane {
    /// The key against which this cached rendering was generated.
    pub(crate) key: TerminalPaneKey,
    /// Shaped galleys for the visible rows. `None` represents an empty row (blank line).
    pub(crate) galleys: Vec<Option<Arc<egui::Galley>>>,
}

/// Retained galley & dirty-checked rendering cache for terminal panes.
/// Eliminates per-frame LayoutJob cloning and egui::Label allocations on unchanged frames,
/// and reuses row-level galleys across scrolling and partial TUI updates (change 292).
#[derive(Default)]
pub(crate) struct TerminalPaneRenderCache {
    /// Memoized pane layouts keyed by session ID.
    entries: HashMap<Uuid, CachedTerminalPane>,
    /// Row-level shaped galleys keyed by `(line_id, theme, pixels_per_point)`.
    row_galleys: HashMap<TerminalRowGalleyKey, Arc<egui::Galley>>,
    /// Per-session count of builds (cache misses).
    session_builds: HashMap<Uuid, usize>,
    /// Total number of cache misses (pane-level rebuilds).
    builds: usize,
    /// Total number of cache hits (reused pane slices).
    hits: usize,
    /// Total number of individual row `fonts.layout_job` calls.
    row_galley_builds: usize,
    /// Total number of individual row galley hits during pane misses.
    row_galley_hits: usize,
}

impl TerminalPaneRenderCache {
    /// Query the cache. On a pane-key hit, returns cached visible galleys immediately.
    /// On a miss, reuses any matching row galleys from `row_galleys` and locks
    /// `egui_ctx.fonts` at most once to shape only dirty or newly visible non-empty rows.
    pub(crate) fn get_or_render_rows(
        &mut self,
        egui_ctx: &egui::Context,
        session_id: Uuid,
        key: &TerminalPaneKey,
        lines: &[LayoutJob],
        line_ids: Option<&[u64]>,
    ) -> &[Option<Arc<egui::Galley>>] {
        let is_hit = self
            .entries
            .get(&session_id)
            .is_some_and(|entry| entry.key == *key);
        if is_hit {
            self.hits += 1;
        } else {
            let end = key.visible_rows.1.min(lines.len());
            let start = key.visible_rows.0.min(end);
            let range = start..end;
            let mut galleys = Vec::with_capacity(range.len());
            let mut missing_indices: Vec<(usize, usize, Option<TerminalRowGalleyKey>)> = Vec::new();

            for (slot, row_idx) in range.enumerate() {
                let line = &lines[row_idx];
                if line.is_empty() {
                    galleys.push(None);
                    continue;
                }
                let font_size_bits = line
                    .sections
                    .first()
                    .map_or(0, |section| section.format.font_id.size.to_bits());
                let row_key = line_ids
                    .and_then(|ids| ids.get(row_idx).copied())
                    .filter(|&id| id != 0)
                    .map(|line_id| TerminalRowGalleyKey {
                        line_id,
                        font_size_bits,
                        theme_code: app_theme_code(key.theme),
                        pixels_per_point_bits: key.pixels_per_point_bits,
                    });
                if let Some(rk) = row_key {
                    if let Some(cached) = self.row_galleys.get(&rk) {
                        self.row_galley_hits += 1;
                        galleys.push(Some(Arc::clone(cached)));
                        continue;
                    }
                }
                galleys.push(None);
                missing_indices.push((slot, row_idx, row_key));
            }

            if !missing_indices.is_empty() {
                let shaped: Vec<Arc<egui::Galley>> = egui_ctx.fonts_mut(|fonts| {
                    missing_indices
                        .iter()
                        .map(|&(_, row_idx, _)| {
                            fonts.layout_job(drawn_terminal_job(&lines[row_idx]))
                        })
                        .collect()
                });
                self.row_galley_builds += shaped.len();
                let cacheable_new = missing_indices
                    .iter()
                    .filter(|(_, _, rk)| rk.is_some())
                    .count();
                if cacheable_new > 0
                    && self.row_galleys.len() + cacheable_new > MAX_CACHED_TERMINAL_ROW_GALLEYS
                {
                    self.row_galleys.clear();
                }
                for ((slot, _, row_key), galley) in missing_indices.into_iter().zip(shaped) {
                    if let Some(rk) = row_key {
                        if self.row_galleys.len() < MAX_CACHED_TERMINAL_ROW_GALLEYS {
                            self.row_galleys.insert(rk, Arc::clone(&galley));
                        }
                    }
                    galleys[slot] = Some(galley);
                }
            }

            self.entries.insert(
                session_id,
                CachedTerminalPane {
                    key: key.clone(),
                    galleys,
                },
            );
            self.builds += 1;
            *self.session_builds.entry(session_id).or_default() += 1;
        }
        let entry = self.entries.get(&session_id).expect("entry must exist");
        &entry.galleys
    }

    /// Number of full rebuilds (cache misses).
    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }

    /// Number of rebuilds for a specific session.
    #[cfg(test)]
    pub(crate) fn session_builds(&self, session_id: Uuid) -> usize {
        self.session_builds.get(&session_id).copied().unwrap_or(0)
    }

    /// Number of cache hits.
    #[cfg(test)]
    pub(crate) fn hits(&self) -> usize {
        self.hits
    }

    /// Number of individual row `fonts.layout_job` calls across all misses.
    #[cfg(test)]
    pub(crate) fn row_galley_builds(&self) -> usize {
        self.row_galley_builds
    }

    /// Number of individual row galley cache hits during pane misses.
    #[cfg(test)]
    pub(crate) fn row_galley_hits(&self) -> usize {
        self.row_galley_hits
    }

    /// Evict a specific session (e.g. when closed or deleted).
    pub(crate) fn remove(&mut self, session_id: &Uuid) -> Option<CachedTerminalPane> {
        self.session_builds.remove(session_id);
        self.entries.remove(session_id)
    }

    /// Clear all cached entries (e.g. on theme or font change).
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.row_galleys.clear();
        self.session_builds.clear();
    }

    /// Retain only active sessions to prevent unbounded memory growth.
    pub(crate) fn retain(&mut self, mut f: impl FnMut(&Uuid, &mut CachedTerminalPane) -> bool) {
        self.entries.retain(|id, pane| f(id, pane));
        self.session_builds
            .retain(|id, _| self.entries.contains_key(id));
    }
}

/// Context passed into `terminal_rows` containing identity, dirty generation, and cache reference.
pub(crate) struct TerminalPaneContext<'a> {
    pub(crate) session_id: Uuid,
    pub(crate) output_generation: u64,
    pub(crate) theme: AppTheme,
    pub(crate) line_ids: Option<&'a [u64]>,
    pub(crate) cache: &'a mut TerminalPaneRenderCache,
}

/// What the pane needs to know about a search in progress. Borrowed rather than
/// owned, and empty when no search is open, so a pane with no search costs
/// nothing to draw.
pub(crate) struct TerminalSearchOverlay<'a> {
    pub(crate) matches: &'a [TerminalMatch],
    pub(crate) current: Option<usize>,
    pub(crate) scroll_to: Option<usize>,
    pub(crate) palette: &'a Palette,
}

/// A row of the pane's grid, numbered as a row of the capture instead.
///
/// The capture's split always leaves one phantom entry after the final newline,
/// so the rows the buffer shows are `lines.len() - 1`, the last `pane_rows` of
/// which are the screen. tmux pads the capture to the grid's height — a fresh
/// 20-row pane captures exactly 20 lines — and a read that hits the output
/// limit errors out instead of delivering short stdout, so through
/// `tmux_capture_with_cursor` the mapping always stands: `body - pane + y`.
/// `#{pane_height}` absent or a cursor at and below the pane reports no row.
///
/// Short captures are still defended: whatever producer ever shows the pane
/// one cut from its head, the rows that survive are the buffer's tail, no row
/// of which is the cursor's row — so report none rather than a box drawn on
/// the wrong line (change 155).
pub(crate) fn terminal_cursor_row(lines_len: usize, pane_rows: u16, y: u16) -> Option<usize> {
    let pane_rows = usize::from(pane_rows);
    let body_rows = lines_len.checked_sub(1)?;
    if pane_rows == 0 || usize::from(y) >= pane_rows || body_rows < pane_rows {
        return None;
    }
    Some(body_rows - pane_rows + usize::from(y))
}

/// The buffer as the pane shows it. Colour is styling, so copying takes the
/// text the escape codes were wrapped around rather than the codes themselves.
/// One place a query occurs, in the coordinates the pane draws in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TerminalMatch {
    pub(crate) line: usize,
    /// Display cells from the left edge, not characters — see
    /// `terminal_display_columns`.
    pub(crate) column: usize,
    pub(crate) columns: usize,
}

/// How many cells a run of text occupies in this pane.
///
/// This is where the 1:2 rule the module already states stops being a comment.
/// Sarasa's CJK advance is exactly twice its ASCII advance, so a position in
/// this pane is a count of cells and never a count of characters — the same
/// assumption the cursor and the preedit are drawn on.
pub(crate) fn terminal_display_columns(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut columns = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < 0x80 {
            if !matches!(byte, 0x00..=0x1F | 0x7F) {
                columns += 1;
            }
            index += 1;
        } else if let Some(ch) = text[index..].chars().next() {
            columns += terminal_character_columns(ch);
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    columns
}

/// How many cells the grid gives `character`.
///
/// The grid is asked rather than a second table kept beside it: alacritty's
/// width data is not reachable from here, and a copy of it drifts.
pub(crate) fn terminal_character_columns(character: char) -> usize {
    if character.is_control() {
        return 0;
    }
    if character.is_ascii() {
        return 1;
    }
    thread_local! {
        static GRID: RefCell<Option<(TerminalEngine, HashMap<char, usize>)>> =
            const { RefCell::new(None) };
    }
    GRID.with_borrow_mut(|grid| {
        let (engine, widths) =
            grid.get_or_insert_with(|| (TerminalEngine::new(4, 1, 0, false), HashMap::new()));
        *widths.entry(character).or_insert_with(|| {
            let mut bytes = [0; 4];
            engine.feed(b"\x1b[H");
            engine.feed(character.encode_utf8(&mut bytes).as_bytes());
            engine.renderable_content().cursor.point.column.0
        })
    })
}

/// Every place `query` occurs in the pane's text, in the order they are read.
///
/// The text searched is what the pane draws, with the escape codes already
/// stripped by `terminal_line_layouts`: the colours are styling, and a query
/// that matched them would be washed at a column where nothing is drawn.
///
/// Hangul is composed on both sides first, so a decomposed file name matches a
/// composed query and the reverse; composing changes no column.
///
/// Folding is ASCII-only and therefore exactly one character in and one
/// character out, which is what keeps a match's column arithmetic true. A
/// Unicode fold can turn one character into several, and the highlight would
/// then be drawn a cell or two away from the thing it is highlighting.
pub(crate) fn terminal_search_matches(lines: &[LayoutJob], query: &str) -> Vec<TerminalMatch> {
    search_terminal_lines(lines.iter().map(|line| line.text.as_str()), query)
}

pub(crate) struct PreparedTerminalNeedle {
    needle: String,
    needle_columns: usize,
    needle_is_ascii: bool,
    b0: u8,
    b0_lower: u8,
    is_ascii_alpha: bool,
    last_b: u8,
    last_b_lower: u8,
    last_is_ascii_alpha: bool,
    bmh_skip: [usize; 256],
}

impl PreparedTerminalNeedle {
    pub(crate) fn new(query: &str) -> Option<Self> {
        let needle = compose_hangul(query).into_owned();
        if needle.is_empty() {
            return None;
        }
        let bytes = needle.as_bytes();
        let needle_len = bytes.len();
        let b0 = bytes[0];
        let last_b = bytes[needle_len - 1];
        let needle_columns = terminal_display_columns(&needle);
        let mut bmh_skip = [needle_len; 256];
        for (i, &b) in bytes[..needle_len - 1].iter().enumerate() {
            let shift = needle_len - 1 - i;
            if b.is_ascii_alphabetic() {
                bmh_skip[usize::from(b.to_ascii_lowercase())] = shift;
                bmh_skip[usize::from(b.to_ascii_uppercase())] = shift;
            } else {
                bmh_skip[usize::from(b)] = shift;
            }
        }
        Some(Self {
            needle_is_ascii: needle.is_ascii(),
            needle,
            needle_columns,
            b0,
            b0_lower: b0.to_ascii_lowercase(),
            is_ascii_alpha: b0.is_ascii_alphabetic(),
            last_b,
            last_b_lower: last_b.to_ascii_lowercase(),
            last_is_ascii_alpha: last_b.is_ascii_alphabetic(),
            bmh_skip,
        })
    }

    /// Appends matches on `line` (at `line_index`) into `matches`.
    /// Returns `true` if `TERMINAL_SEARCH_MAX_MATCHES` was reached.
    pub(crate) fn search_line(
        &self,
        line_index: usize,
        line: &str,
        matches: &mut Vec<TerminalMatch>,
    ) -> bool {
        let needle_bytes = self.needle.as_bytes();
        let needle_len = needle_bytes.len();
        if line.len() < needle_len {
            return false;
        }
        // `compose_hangul` only touches 3-byte UTF-8 sequences beginning with
        // `0xE1` (Hangul Jamo U+1100..=U+11C2) and never introduces, removes,
        // or splits ASCII bytes. For ASCII needles we can scan raw bytes directly
        // and only compose Hangul when an actual match is found on a line with `0xE1`.
        let composed: Cow<'_, str> = if self.needle_is_ascii {
            Cow::Borrowed(line)
        } else {
            compose_hangul(line)
        };
        let line_bytes = composed.as_bytes();
        if line_bytes.len() < needle_len {
            return false;
        }
        let max_start = line_bytes.len() - needle_len;
        let last_offset = needle_len - 1;
        let mut pos = 0usize;
        let mut col_cursor = 0usize;
        let mut col_at_cursor = 0usize;

        if needle_len >= 3 {
            while pos <= max_start {
                let lb = line_bytes[pos + last_offset];
                let last_ok = if self.last_is_ascii_alpha {
                    (lb | 0x20) == self.last_b_lower
                } else {
                    lb == self.last_b
                };
                if last_ok && line_bytes[pos..pos + needle_len].eq_ignore_ascii_case(needle_bytes) {
                    if pos > col_cursor {
                        let gap = &line_bytes[col_cursor..pos];
                        col_at_cursor += if gap.iter().all(|&b| (0x20..0x7f).contains(&b)) {
                            pos - col_cursor
                        } else {
                            terminal_display_columns(&compose_hangul(&composed[col_cursor..pos]))
                        };
                    }
                    matches.push(TerminalMatch {
                        line: line_index,
                        column: col_at_cursor,
                        columns: self.needle_columns,
                    });
                    if matches.len() >= TERMINAL_SEARCH_MAX_MATCHES {
                        return true;
                    }
                    col_at_cursor += self.needle_columns;
                    pos += needle_len;
                    col_cursor = pos;
                } else {
                    pos += self.bmh_skip[usize::from(lb)];
                }
            }
            return false;
        }

        while pos <= max_start {
            let found_rel = if self.is_ascii_alpha {
                line_bytes[pos..=max_start]
                    .iter()
                    .position(|&b| (b | 0x20) == self.b0_lower)
            } else {
                line_bytes[pos..=max_start]
                    .iter()
                    .position(|&b| b == self.b0)
            };
            let Some(rel) = found_rel else {
                break;
            };
            let cand = pos + rel;
            let last_ok = if last_offset == 0 {
                true
            } else {
                let lb = line_bytes[cand + last_offset];
                if self.last_is_ascii_alpha {
                    (lb | 0x20) == self.last_b_lower
                } else {
                    lb == self.last_b
                }
            };
            if last_ok && line_bytes[cand..cand + needle_len].eq_ignore_ascii_case(needle_bytes) {
                if cand > col_cursor {
                    let gap = &line_bytes[col_cursor..cand];
                    col_at_cursor += if gap.iter().all(|&b| (0x20..0x7f).contains(&b)) {
                        cand - col_cursor
                    } else {
                        terminal_display_columns(&compose_hangul(&composed[col_cursor..cand]))
                    };
                }
                matches.push(TerminalMatch {
                    line: line_index,
                    column: col_at_cursor,
                    columns: self.needle_columns,
                });
                if matches.len() >= TERMINAL_SEARCH_MAX_MATCHES {
                    return true;
                }
                // Occurrences do not overlap: the next one starts after this one.
                col_at_cursor += self.needle_columns;
                pos = cand + needle_len;
                col_cursor = pos;
            } else {
                pos = cand + 1;
            }
        }
        false
    }
}

pub(crate) fn search_terminal_lines<'a>(
    lines: impl Iterator<Item = &'a str>,
    query: &str,
) -> Vec<TerminalMatch> {
    let Some(needle) = PreparedTerminalNeedle::new(query) else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    for (index, line) in lines.enumerate() {
        if needle.search_line(index, line, &mut matches) {
            return matches;
        }
    }
    matches
}

pub(crate) fn terminal_plain_text(lines: &[LayoutJob]) -> String {
    lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One terminal cell in the monospace face the person picked in Settings.
/// Every Sarasa variant keeps an exact 1:2 advance ratio between ASCII and CJK
/// characters, so a measured ASCII advance is the cell width and a CJK
/// character occupies precisely two columns.
pub(crate) fn terminal_cell_size(ui: &egui::Ui) -> egui::Vec2 {
    let font = FontId::monospace(MONOSPACE_SIZE);
    ui.fonts_mut(|fonts| egui::vec2(fonts.glyph_width(&font, ' '), fonts.row_height(&font)))
}

pub(crate) fn draw_terminal_cursor(
    ui: &egui::Ui,
    caret: egui::Rect,
    glyph: &str,
    focused: bool,
    palette: &Palette,
) {
    if focused {
        ui.painter().rect_filled(caret, 0.0, palette.terminal_fg);
        if glyph.chars().any(|c| !c.is_whitespace()) {
            let mut job = LayoutJob::default();
            append_terminal_job_text(
                &mut job,
                glyph,
                TextFormat {
                    font_id: FontId::monospace(MONOSPACE_SIZE),
                    color: palette.terminal_bg,
                    ..Default::default()
                },
            );
            if !job.sections.is_empty() {
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                ui.painter_at(caret)
                    .galley(caret.min, galley, palette.terminal_bg);
            }
        }
    } else {
        ui.painter().rect_stroke(
            caret,
            0.0,
            egui::Stroke::new(1.0, palette.terminal_fg),
            egui::StrokeKind::Inside,
        );
    }
}

/// One cluster of the pre-edit, on the cells it takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreeditCell {
    pub(crate) rect: egui::Rect,
    pub(crate) text: String,
    /// Part of the clause being converted.
    pub(crate) active: bool,
}

/// Lays the pre-edit out on the grid from the caret: wide characters take two
/// cells, text past the right edge wraps to the next row, and a block that
/// would run off the bottom moves up.
pub(crate) fn terminal_preedit_layout(
    grid: egui::Rect,
    caret: egui::Rect,
    cell: egui::Vec2,
    preedit: &str,
    clause: std::ops::Range<usize>,
) -> Vec<PreeditCell> {
    // The half point keeps a grid a float short of whole from losing a cell.
    let cells = |length: f32, size: f32| (((length + 0.5) / size.max(1.0)) as usize).max(1);
    let (columns, rows) = (cells(grid.width(), cell.x), cells(grid.height(), cell.y));
    let at = |offset: f32, size: f32, count: usize| {
        ((offset / size.max(1.0)).round().max(0.0) as usize).min(count - 1)
    };
    let mut column = at(caret.left() - grid.left(), cell.x, columns);
    let start_row = at(caret.top() - grid.top(), cell.y, rows);
    let mut row = 0;
    let mut placed: Vec<(usize, usize, usize, String, bool)> = Vec::new();
    for (index, character) in preedit.chars().enumerate() {
        let width = terminal_character_columns(character);
        if width == 0 {
            if let Some(last) = placed.last_mut() {
                last.3.push(character);
                continue;
            }
        }
        if column + width > columns && column > 0 {
            column = 0;
            row += 1;
        }
        let active = clause.contains(&index);
        placed.push((column, row, width, character.to_string(), active));
        column += width;
    }
    let up = (start_row + row + 1).saturating_sub(rows).min(start_row);
    placed
        .into_iter()
        .map(|(column, row, width, text, active)| {
            let min = grid.min
                + egui::vec2(
                    column as f32 * cell.x,
                    (start_row - up + row) as f32 * cell.y,
                );
            PreeditCell {
                rect: egui::Rect::from_min_size(min, egui::vec2(width as f32 * cell.x, cell.y)),
                text,
                active,
            }
        })
        .collect()
}

/// Where the candidate window belongs: the clause being converted, or else the
/// start of the pre-edit, or else the caret.
pub(crate) fn terminal_preedit_anchor(
    ctx: &egui::Context,
    grid: egui::Rect,
    caret: egui::Rect,
    cell: egui::Vec2,
    preedit: &str,
) -> egui::Rect {
    let laid = terminal_preedit_layout(grid, caret, cell, preedit, preedit_clause(ctx));
    laid.iter()
        .find(|cluster| cluster.active)
        .or(laid.first())
        .map_or(caret, |cluster| {
            egui::Rect::from_min_size(cluster.rect.min, cell)
        })
}

pub(crate) fn draw_terminal_preedit(
    ui: &egui::Ui,
    grid: egui::Rect,
    caret: egui::Rect,
    preedit: &str,
    palette: &Palette,
) {
    let cell = terminal_cell_size(ui);
    let painter = ui.painter_at(grid);
    let clause = preedit_clause(ui.ctx());
    for cluster in terminal_preedit_layout(grid, caret, cell, preedit, clause) {
        // Under-layer highlight
        painter.rect_filled(cluster.rect, 0.0, palette.selection);
        let mut job = LayoutJob::default();
        append_terminal_job_text(
            &mut job,
            &cluster.text,
            TextFormat {
                font_id: FontId::monospace(MONOSPACE_SIZE),
                color: palette.terminal_fg,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        painter.galley(cluster.rect.min, galley, palette.terminal_fg);
        // High-visibility underline, doubled under the clause being converted.
        let thickness = if cluster.active { 4.0_f32 } else { 2.0 };
        let y = cluster.rect.bottom() - thickness / 2.0;
        painter.hline(
            cluster.rect.x_range(),
            y,
            egui::Stroke::new(thickness, palette.accent_text),
        );
    }
}

/// Something in the output that can be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerminalTargetKind {
    /// A path, and the line inside it the output named. Relative paths are
    /// resolved against the session's own folder, which is what makes
    /// a stack trace's `<file>:<line>` mean anything at all.
    Path {
        path: String,
        line: Option<usize>,
    },
    Url(String),
}

/// Where it is on the row, in the cells the pane draws in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalTarget {
    pub(crate) column: usize,
    pub(crate) columns: usize,
    pub(crate) kind: TerminalTargetKind,
}

/// Read one line of output for things worth opening.
///
/// Hand-written rather than a pattern crate: a dependency is a paused surface,
/// and the two shapes wanted here are narrow enough to say out loud. A URL is a
/// scheme followed by non-space; a path is a run of path characters containing
/// a dot and an extension, optionally followed by `:line` or `:line:column`.
///
/// Deliberately narrow. A false positive underlines a word that is not a file
/// and opens nothing when clicked, which is worse than missing one — so a token
/// with no extension is not a path here, even though plenty of real paths have
/// none.
const PATH_BYTE_TABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut b = 0usize;
    while b < 256 {
        let ch = b as u8;
        table[b] = ch.is_ascii_alphanumeric()
            || matches!(ch, b'.' | b'/' | b'_' | b'-' | b':' | b'~' | b'+');
        b += 1;
    }
    table
};

fn is_utf8_path_char(ch: char) -> bool {
    if ch.is_whitespace() || ch.is_control() {
        return false;
    }
    if ('\u{2500}'..='\u{25FF}').contains(&ch)
        || ('\u{2190}'..='\u{21FF}').contains(&ch)
        || ('\u{2700}'..='\u{27BF}').contains(&ch)
        || ('\u{E000}'..='\u{F8FF}').contains(&ch)
    {
        return false;
    }
    !matches!(
        ch,
        '「' | '」'
            | '『'
            | '』'
            | '（'
            | '）'
            | '［'
            | '］'
            | '｛'
            | '｝'
            | '〈'
            | '〉'
            | '《'
            | '》'
            | '【'
            | '】'
            | '〔'
            | '〕'
            | '、'
            | '。'
            | '，'
            | '：'
            | '；'
            | '！'
            | '？'
            | '・'
            | '…'
            | '〜'
            | '～'
            | '＂'
            | '＇'
            | '｀'
    )
}

fn is_path_continuation_start(rest: &str) -> bool {
    let Some(ch) = rest.chars().next() else {
        return false;
    };
    if ch.is_ascii() {
        PATH_BYTE_TABLE[ch as usize]
    } else {
        is_utf8_path_char(ch)
    }
}

fn hash_line_anchor_end(bytes: &[u8], pos: usize) -> Option<usize> {
    if pos + 2 >= bytes.len()
        || bytes[pos] != b'#'
        || bytes[pos + 1] != b'L'
        || !bytes[pos + 2].is_ascii_digit()
    {
        return None;
    }
    let mut p = pos + 2;
    while p < bytes.len() && bytes[p].is_ascii_digit() {
        p += 1;
    }
    if p + 2 < bytes.len()
        && bytes[p] == b'-'
        && bytes[p + 1] == b'L'
        && bytes[p + 2].is_ascii_digit()
    {
        p += 2;
        while p < bytes.len() && bytes[p].is_ascii_digit() {
            p += 1;
        }
    }
    if p + 1 < bytes.len() && bytes[p] == b'C' && bytes[p + 1].is_ascii_digit() {
        p += 1;
        while p < bytes.len() && bytes[p].is_ascii_digit() {
            p += 1;
        }
    }
    Some(p)
}

fn has_completed_ext_before_utf8(segment: &str) -> bool {
    let base = if let Some((before_hash, anchor)) = segment.rsplit_once("#L") {
        let anchor_bytes = anchor.as_bytes();
        if !anchor_bytes.is_empty()
            && anchor_bytes[0].is_ascii_digit()
            && hash_line_anchor_end(&segment.as_bytes()[before_hash.len()..], 0)
                == Some(segment.len() - before_hash.len())
        {
            before_hash
        } else {
            segment
        }
    } else if let Some((before_colon, suffix)) = segment.split_once(':') {
        if !suffix.is_empty()
            && suffix
                .split(':')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        {
            before_colon
        } else {
            segment
        }
    } else {
        segment
    };
    if let Some((stem, extension)) = base.rsplit_once('.') {
        if !stem.is_empty()
            && !extension.is_empty()
            && extension
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            && extension.bytes().any(|b| b.is_ascii_alphabetic())
        {
            return true;
        }
    }
    is_well_known_bare_extensionless_filename(base)
}

fn remaining_run_has_slash(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    let mut pos = start;
    while pos < bytes.len() {
        let b = bytes[pos];
        if b < 0x80 {
            if b == b'/' {
                return true;
            }
            if PATH_BYTE_TABLE[usize::from(b)]
                || (b == b'@' && pos > start && bytes[pos - 1] == b'/')
            {
                pos += 1;
            } else {
                break;
            }
        } else if let Some(ch) = text[pos..].chars().next() {
            if !is_utf8_path_char(ch) {
                break;
            }
            pos += ch.len_utf8();
        } else {
            break;
        }
    }
    false
}

fn non_prose_spaced_path(path: &str) -> bool {
    if !path.contains(' ') {
        return true;
    }
    if path.trim() != path {
        return false;
    }
    if path.contains("&&")
        || path.contains("||")
        || path
            .chars()
            .any(|c| matches!(c, '|' | ';' | '=' | '>' | '<' | '\t' | '\n' | '\r'))
    {
        return false;
    }
    if path.contains("/ ") || path.contains(" /") {
        return false;
    }
    // Reject internal whitespace immediately following a completed extension
    // (e.g. "Read src/app.rs and check foo.rs" or "see a.md for details").
    let bytes = path.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'.' && idx + 1 < bytes.len() {
            let mut p = idx + 1;
            let mut has_alpha = false;
            while p < bytes.len()
                && (bytes[p].is_ascii_alphanumeric() || matches!(bytes[p], b'_' | b'-'))
            {
                if bytes[p].is_ascii_alphabetic() {
                    has_alpha = true;
                }
                p += 1;
            }
            if has_alpha && p < bytes.len() && bytes[p].is_ascii_whitespace() {
                return false;
            }
        }
    }
    if path.starts_with('/')
        || path.starts_with("~/")
        || path.starts_with("./")
        || path.starts_with("../")
    {
        return true;
    }
    if path.contains('/') {
        return path
            .split('/')
            .all(|seg| seg.bytes().filter(|&b| b == b' ').count() <= 2);
    }
    let space_count = path.bytes().filter(|&b| b == b' ').count();
    if space_count > 2 {
        return false;
    }
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && !ext.is_empty()
            && ext
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            && ext.bytes().any(|b| b.is_ascii_alphabetic())
    })
}

fn decode_percent_utf8(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_owned();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

pub(crate) fn strip_file_url_prefix(path: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = path.strip_prefix("file://localhost/") {
        let decoded = decode_percent_utf8(rest);
        std::borrow::Cow::Owned(format!("/{decoded}"))
    } else if let Some(rest) = path.strip_prefix("file://") {
        std::borrow::Cow::Owned(decode_percent_utf8(rest))
    } else {
        std::borrow::Cow::Borrowed(path)
    }
}

fn quoted_spaced_path(path: &str) -> bool {
    if !non_prose_spaced_path(path) {
        return false;
    }
    if path.starts_with('/')
        || path.starts_with("~/")
        || path.starts_with("./")
        || path.starts_with("../")
    {
        return true;
    }
    path.contains('/')
        && path
            .split_whitespace()
            .next()
            .is_some_and(|first| first.contains('/'))
}

fn quoted_path_target(text: &str, open_idx: usize) -> Option<(usize, String, Option<usize>)> {
    let bytes = text.as_bytes();
    let quote = bytes[open_idx];
    let mut close_idx = open_idx + 1;
    while close_idx < bytes.len() {
        let b = bytes[close_idx];
        if b == quote {
            break;
        }
        if matches!(b, b'\n' | b'\r' | b'\t' | 0x00..=0x1f | 0x7f) {
            return None;
        }
        close_idx += 1;
    }
    if close_idx >= bytes.len() || close_idx == open_idx + 1 {
        return None;
    }
    let inner = &text[open_idx + 1..close_idx];
    if inner.trim() != inner || !inner.contains(' ') {
        return None;
    }
    let stripped = strip_file_url_prefix(inner);
    let candidate = trim_path_end_bytes(&stripped);
    let (path, line) = split_path_and_line(candidate)?;
    if !path.contains(' ') || !quoted_spaced_path(&path) {
        return None;
    }
    Some((close_idx, path, line))
}

pub(crate) fn terminal_targets(text: &str) -> Vec<TerminalTarget> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut targets = Vec::new();
    let mut byte_index = 0usize;
    let mut col_cursor = 0usize;
    let mut col_at_cursor = 0usize;
    let mut ascii_prefix = true;
    let mut force_boundary = false;

    let advance_col = |target_byte: usize,
                       col_cursor: &mut usize,
                       col_at_cursor: &mut usize,
                       ascii_prefix: &mut bool| {
        if target_byte > *col_cursor {
            if *ascii_prefix && !text[*col_cursor..target_byte].is_ascii() {
                *ascii_prefix = false;
            }
            *col_at_cursor += if *ascii_prefix {
                target_byte - *col_cursor
            } else {
                terminal_display_columns(&text[*col_cursor..target_byte])
            };
            *col_cursor = target_byte;
        }
    };

    while byte_index < len {
        let byte = bytes[byte_index];
        if byte < 0x20 || byte == 0x7f {
            ascii_prefix = false;
            force_boundary = false;
            byte_index += 1;
            continue;
        }
        if byte >= 0x80 {
            ascii_prefix = false;
            let ch = text[byte_index..].chars().next();
            if !ch.is_some_and(is_utf8_path_char) {
                force_boundary = false;
                byte_index += ch.map_or(1, char::len_utf8);
                continue;
            }
        } else {
            if matches!(byte, b'"' | b'\'' | b'`') {
                if let Some((close_idx, path, line)) = quoted_path_target(text, byte_index) {
                    advance_col(
                        byte_index + 1,
                        &mut col_cursor,
                        &mut col_at_cursor,
                        &mut ascii_prefix,
                    );
                    let inner = &text[byte_index + 1..close_idx];
                    let cols = if ascii_prefix && inner.bytes().all(|b| (0x20..0x7f).contains(&b)) {
                        inner.len()
                    } else {
                        ascii_prefix = false;
                        terminal_display_columns(inner)
                    };
                    targets.push(TerminalTarget {
                        column: col_at_cursor,
                        columns: cols,
                        kind: TerminalTargetKind::Path { path, line },
                    });
                    byte_index = close_idx + 1;
                    force_boundary = false;
                    continue;
                }
                force_boundary = false;
                byte_index += 1;
                continue;
            }
            if !PATH_BYTE_TABLE[usize::from(byte)] {
                if byte == b'@'
                    && byte_index > 0
                    && (bytes[byte_index - 1].is_ascii_alphanumeric()
                        || matches!(bytes[byte_index - 1], b'_' | b'.' | b'-' | b'+'))
                {
                    byte_index += 1;
                    while byte_index < len && PATH_BYTE_TABLE[usize::from(bytes[byte_index])] {
                        byte_index += 1;
                    }
                    force_boundary = false;
                    continue;
                }
                force_boundary = false;
                byte_index += 1;
                continue;
            }
        }
        // `byte` starts a path-byte run (or valid UTF-8 path char).
        let prev_is_path = !force_boundary
            && byte_index > 0
            && PATH_BYTE_TABLE[usize::from(bytes[byte_index - 1])];
        let allow_after_boundary = force_boundary;
        force_boundary = false;

        if !prev_is_path && matches!(byte, b'h' | b'f') {
            if let Some(end) = url_end(text, byte_index, allow_after_boundary) {
                let raw = &text[byte_index..end];
                let trimmed = trim_trailing_punctuation(raw);
                if !trimmed.is_empty() {
                    advance_col(
                        byte_index,
                        &mut col_cursor,
                        &mut col_at_cursor,
                        &mut ascii_prefix,
                    );
                    let cols = if ascii_prefix && trimmed.bytes().all(|b| (0x20..0x7f).contains(&b))
                    {
                        trimmed.len()
                    } else {
                        ascii_prefix = false;
                        terminal_display_columns(trimmed)
                    };
                    if trimmed.starts_with("file://") {
                        let decoded = strip_file_url_prefix(trimmed);
                        let token = trim_path_end_bytes(&decoded);
                        let (path, line) =
                            split_path_and_line(token).unwrap_or((token.to_owned(), None));
                        targets.push(TerminalTarget {
                            column: col_at_cursor,
                            columns: cols,
                            kind: TerminalTargetKind::Path { path, line },
                        });
                    } else {
                        targets.push(TerminalTarget {
                            column: col_at_cursor,
                            columns: cols,
                            kind: TerminalTargetKind::Url(trimmed.to_owned()),
                        });
                    }
                }
                byte_index = end;
                continue;
            }
        }

        let mut end = byte_index;
        let mut saw_dot = false;
        let mut saw_slash = false;
        let mut saw_backslash_space = false;
        let mut all_ident = byte.is_ascii_alphabetic();
        let mut stopped_at_particle = false;
        while end < len {
            let b = bytes[end];
            if b < 0x80 {
                if PATH_BYTE_TABLE[usize::from(b)] {
                    if b == b'.' {
                        saw_dot = true;
                        all_ident = false;
                    } else if b == b'/' {
                        saw_slash = true;
                        all_ident = false;
                    } else if all_ident && !(b.is_ascii_alphanumeric() || b == b'_') {
                        all_ident = false;
                    }
                    end += 1;
                } else if b == b'@' && end > byte_index && bytes[end - 1] == b'/' {
                    all_ident = false;
                    end += 1;
                } else if b == b'\\'
                    && end + 1 < len
                    && bytes[end + 1] == b' '
                    && end + 2 < len
                    && is_path_continuation_start(&text[end + 2..])
                {
                    saw_backslash_space = true;
                    all_ident = false;
                    end += 2;
                } else if b == b'#' && end > byte_index {
                    if let Some(anchor_end) = hash_line_anchor_end(bytes, end) {
                        all_ident = false;
                        end = anchor_end;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            } else if let Some(ch) = text[end..].chars().next() {
                if !is_utf8_path_char(ch) {
                    break;
                }
                all_ident = false;
                let last_seg = text[byte_index..end].rsplit('/').next().unwrap_or("");
                if has_completed_ext_before_utf8(last_seg) && !remaining_run_has_slash(text, end) {
                    stopped_at_particle = true;
                    break;
                }
                end += ch.len_utf8();
            } else {
                break;
            }
        }
        if all_ident && end < len && bytes[end] == b'(' {
            if let Some((call_end, path, line)) = tool_call_target(text, byte_index) {
                advance_col(
                    byte_index,
                    &mut col_cursor,
                    &mut col_at_cursor,
                    &mut ascii_prefix,
                );
                let slice = &text[byte_index..call_end];
                let cols = if ascii_prefix && slice.bytes().all(|b| (0x20..0x7f).contains(&b)) {
                    slice.len()
                } else {
                    ascii_prefix = false;
                    terminal_display_columns(slice)
                };
                targets.push(TerminalTarget {
                    column: col_at_cursor,
                    columns: cols,
                    kind: TerminalTargetKind::Path { path, line },
                });
                byte_index = call_end;
                continue;
            }
        }
        let mut emitted = false;
        if !prev_is_path {
            let bare_dot_call = !saw_slash && byte == b'.' && end < len && bytes[end] == b'(';
            if !bare_dot_call {
                let raw_token = trim_path_end_bytes(&text[byte_index..end]);
                let unescaped: std::borrow::Cow<'_, str> = if saw_backslash_space {
                    std::borrow::Cow::Owned(raw_token.replace("\\ ", " "))
                } else {
                    std::borrow::Cow::Borrowed(raw_token)
                };
                let maybe_path = saw_dot
                    || saw_slash
                    || is_well_known_bare_extensionless_filename(
                        unescaped.split([':', '#']).next().unwrap_or(&unescaped),
                    );
                if maybe_path {
                    if let Some((path, line)) = split_path_and_line(&unescaped) {
                        advance_col(
                            byte_index,
                            &mut col_cursor,
                            &mut col_at_cursor,
                            &mut ascii_prefix,
                        );
                        let cols = if ascii_prefix
                            && raw_token.bytes().all(|b| (0x20..0x7f).contains(&b))
                        {
                            raw_token.len()
                        } else {
                            ascii_prefix = false;
                            terminal_display_columns(raw_token)
                        };
                        targets.push(TerminalTarget {
                            column: col_at_cursor,
                            columns: cols,
                            kind: TerminalTargetKind::Path { path, line },
                        });
                        emitted = true;
                    }
                }
            }
        }
        if !emitted && !prev_is_path {
            if let Some(colon_rel) = text[byte_index..end].find(':') {
                if ascii_prefix && !text[byte_index..byte_index + colon_rel + 1].is_ascii() {
                    ascii_prefix = false;
                }
                byte_index = byte_index + colon_rel + 1;
                force_boundary = true;
                continue;
            }
        }
        if ascii_prefix && !text[byte_index..end].is_ascii() {
            ascii_prefix = false;
        }
        byte_index = end;
        if stopped_at_particle {
            while byte_index < len && bytes[byte_index] >= 0x80 {
                let Some(ch) = text[byte_index..].chars().next() else {
                    break;
                };
                if !is_utf8_path_char(ch) {
                    break;
                }
                ascii_prefix = false;
                byte_index += ch.len_utf8();
            }
        }
    }
    targets
}

/// Extract a file path (and optional 1-based line) from user-selected terminal text.
pub(crate) fn extract_selected_terminal_path(selected: &str) -> Option<(String, Option<usize>)> {
    let mut trimmed = selected.trim();
    if trimmed.is_empty() {
        return None;
    }
    loop {
        let next = if trimmed.len() >= 2
            && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
                || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
                || (trimmed.starts_with('`') && trimmed.ends_with('`'))
                || (trimmed.starts_with('(') && trimmed.ends_with(')'))
                || (trimmed.starts_with('[') && trimmed.ends_with(']'))
                || (trimmed.starts_with('<') && trimmed.ends_with('>')))
        {
            trimmed[1..trimmed.len() - 1].trim()
        } else {
            break;
        };
        if next.is_empty() {
            return None;
        }
        trimmed = next;
    }
    if !trimmed.contains('\n') && !trimmed.contains('\r') {
        let stripped = strip_file_url_prefix(trimmed);
        let candidate = trim_path_end_bytes(&stripped);
        let unescaped: std::borrow::Cow<'_, str> = if candidate.contains("\\ ") {
            std::borrow::Cow::Owned(candidate.replace("\\ ", " "))
        } else {
            std::borrow::Cow::Borrowed(candidate)
        };
        if let Some((path, line)) = split_path_and_line(&unescaped) {
            if !path.contains(' ') || non_prose_spaced_path(&path) {
                return Some((path, line));
            }
        }
    }
    let mut path_targets = terminal_targets(selected)
        .into_iter()
        .filter_map(|target| match target.kind {
            TerminalTargetKind::Path { path, line } => Some((path, line)),
            TerminalTargetKind::Url(_) => None,
        });
    let first = path_targets.next()?;
    if path_targets.next().is_some() {
        return None;
    }
    Some(first)
}

/// Extract a single `http://` / `https://` URL from user-selected terminal text.
pub(crate) fn extract_selected_terminal_url(selected: &str) -> Option<String> {
    let trimmed = selected.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut url_targets =
        terminal_targets(trimmed)
            .into_iter()
            .filter_map(|target| match target.kind {
                TerminalTargetKind::Url(url) => Some(url),
                TerminalTargetKind::Path { .. } => None,
            });
    let first = url_targets.next()?;
    if url_targets.next().is_some() {
        return None;
    }
    Some(first)
}

#[inline]
fn trim_path_end_bytes(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b':' | b'.' | b',' | b';') {
        end -= 1;
    }
    &s[..end]
}

/// Detect a tool invocation like `Read(path)` or `Edit("path:line")` common in agent CLIs.
fn tool_call_target(text: &str, index: usize) -> Option<(usize, String, Option<usize>)> {
    let bytes = text.as_bytes();
    if !bytes[index].is_ascii_alphabetic()
        || (index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_'))
    {
        return None;
    }
    let mut end = index;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let tool_len = end - index;
    if tool_len == 0 || tool_len > 32 {
        return None;
    }
    if end >= bytes.len() || bytes[end] != b'(' {
        return None;
    }
    let paren_start = end;
    let mut paren_end = paren_start + 1;
    let mut depth = 1usize;
    while paren_end < bytes.len() {
        match bytes[paren_end] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b'\n' | b'\r' => return None,
            _ => {}
        }
        paren_end += 1;
    }
    if paren_end >= bytes.len() || depth != 0 {
        return None;
    }
    let inner = &text[paren_start + 1..paren_end];
    let raw_arg = inner.split(',').next()?.trim();
    let unquoted = raw_arg
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .trim();
    let stripped = strip_file_url_prefix(unquoted);
    let token = stripped.trim_end_matches([':', '.', ',', ';']);
    let (path, line) = split_path_and_line(token)?;
    Some((paren_end + 1, path, line))
}

fn url_end(text: &str, index: usize, allow_after_boundary: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let rest = &bytes[index..];
    let is_file = rest.starts_with(b"file://");
    let scheme_len = if bytes[index] == b'h' {
        if rest.starts_with(b"https://") {
            8
        } else if rest.starts_with(b"http://") {
            7
        } else {
            return None;
        }
    } else if is_file {
        7
    } else {
        return None;
    };
    if !allow_after_boundary && index > 0 && PATH_BYTE_TABLE[usize::from(bytes[index - 1])] {
        return None;
    }
    let mut pos = index + scheme_len;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while pos < bytes.len() {
        let b = bytes[pos];
        if b < 0x80 {
            if b.is_ascii_whitespace() || b.is_ascii_control() {
                return Some(pos);
            }
            if !is_file {
                match b {
                    b'`' | b'"' | b'<' | b'>' => return Some(pos),
                    b'(' => paren_depth += 1,
                    b')' => {
                        if paren_depth == 0 {
                            return Some(pos);
                        }
                        paren_depth -= 1;
                    }
                    b'[' => bracket_depth += 1,
                    b']' => {
                        if bracket_depth == 0 {
                            return Some(pos);
                        }
                        bracket_depth -= 1;
                    }
                    _ => {}
                }
            }
            pos += 1;
        } else {
            let Some(ch) = text[pos..].chars().next() else {
                break;
            };
            if ch.is_whitespace() || !is_utf8_path_char(ch) {
                return Some(pos);
            }
            if is_file {
                let last_seg = text[index + scheme_len..pos]
                    .rsplit('/')
                    .next()
                    .unwrap_or("");
                if has_completed_ext_before_utf8(last_seg) && !remaining_run_has_slash(text, pos) {
                    return Some(pos);
                }
            }
            pos += ch.len_utf8();
        }
    }
    Some(bytes.len())
}

/// A URL at the end of a sentence carries the sentence's punctuation, and an
/// unmatched closing bracket belongs to whatever opened it outside the URL.
fn trim_trailing_punctuation(url: &str) -> &str {
    let bytes = url.as_bytes();
    let mut end = bytes.len();
    while end > 0 {
        let keep_balanced = |open: u8, close: u8, slice: &[u8]| {
            let opens = slice.iter().filter(|&&b| b == open).count();
            let closes = slice.iter().filter(|&&b| b == close).count();
            opens >= closes
        };
        match bytes[end - 1] {
            b'.' | b',' | b';' | b':' | b'>' | b'"' | b'\'' | b'`' => end -= 1,
            b')' if !keep_balanced(b'(', b')', &bytes[..end]) => end -= 1,
            b']' if !keep_balanced(b'[', b']', &bytes[..end]) => end -= 1,
            _ => break,
        }
    }
    &url[..end]
}

/// Split a `<file>:<line>:<column>` or `<file>#L<line>[C<col>|-L<end>]` token into the path and the line.
///
/// The column is read and dropped: the editor opens at a line, and a column
/// nobody can act on is a number that only makes the row longer.
fn split_path_and_line(token: &str) -> Option<(String, Option<usize>)> {
    let base_start = token.rfind('/').map_or(0, |idx| idx + 1);
    if let Some(rel_hash) = token[base_start..].rfind("#L") {
        let hash_idx = base_start + rel_hash;
        let path = &token[..hash_idx];
        let anchor = &token[hash_idx + 2..];
        let anchor_bytes = anchor.as_bytes();
        let mut digits_end = 0;
        while digits_end < anchor_bytes.len() && anchor_bytes[digits_end].is_ascii_digit() {
            digits_end += 1;
        }
        if digits_end > 0
            && hash_line_anchor_end(&token.as_bytes()[hash_idx..], 0)
                == Some(token.len() - hash_idx)
            && looks_like_a_path(path)
        {
            let line = anchor[..digits_end].parse::<usize>().ok();
            return Some((path.to_owned(), line.filter(|line| *line > 0)));
        }
    }
    let mut parts = token.split(':');
    let path = parts.next()?;
    if !looks_like_a_path(path) {
        return None;
    }
    let line = parts.next().and_then(|value| value.parse::<usize>().ok());
    Some((path.to_owned(), line.filter(|line| *line > 0)))
}

/// Well-known bare filenames without an extension, matched in their
/// conventional casing so ordinary lowercase words in prose are not underlined.
fn is_well_known_bare_extensionless_filename(name: &str) -> bool {
    matches!(
        name,
        "Makefile"
            | "makefile"
            | "GNUmakefile"
            | "Dockerfile"
            | "dockerfile"
            | "Containerfile"
            | "Justfile"
            | "justfile"
            | "Rakefile"
            | "Gemfile"
            | "Podfile"
            | "Fastfile"
            | "Brewfile"
            | "Procfile"
            | "Vagrantfile"
            | "Jenkinsfile"
            | "Caddyfile"
            | "Taskfile"
            | "Tiltfile"
            | "Earthfile"
            | "gradlew"
            | "mvnw"
            | "LICENSE"
            | "LICENCE"
            | "COPYING"
            | "NOTICE"
            | "AUTHORS"
            | "CONTRIBUTORS"
            | "README"
            | "CHANGELOG"
            | "CODEOWNERS"
            | "OWNERS"
    )
}

/// Whether `path` looks like a file path: a dotfile (`.gitignore`), a name with
/// an extension (`app.rs`, `data.custom_ext`), an extensionless path with `/`
/// (`bin/mytool`, `/tmp/output`), or a well-known bare filename (`Makefile`).
/// `.` and `..`, trailing dots/slashes, version numbers (`1.2.3`), and nested
/// call delimiters (`foo(Read(...))`) are rejected.
fn looks_like_a_path(path: &str) -> bool {
    let clean = strip_file_url_prefix(path);
    let clean = clean.as_ref();
    if clean.is_empty() || clean.contains("//") || clean.ends_with('/') {
        return false;
    }
    if clean.chars().any(|c| {
        matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`' | ',' | ';' | '\0'
        )
    }) {
        return false;
    }
    let has_slash = clean.contains('/');
    let base = clean.rsplit('/').next().unwrap_or(clean);
    if base.is_empty() || base == "." || base == ".." {
        return false;
    }
    // Dotfiles (e.g. `.gitignore`, `dir/.gitignore`, `.env`, `.mycustom`).
    if let Some(rest) = base.strip_prefix('.') {
        return !rest.is_empty()
            && !rest.starts_with('.')
            && !rest.ends_with('.')
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            && rest.bytes().any(|b| b.is_ascii_alphabetic());
    }
    // Names with an extension (e.g. `src/app.rs`, `foo.custom_ext`, `file.my-format`).
    if let Some((stem, extension)) = base.rsplit_once('.') {
        if !stem.is_empty()
            && !extension.is_empty()
            && (has_slash || extension.len() <= TERMINAL_PATH_MAX_EXTENSION)
            && extension
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            // A version number is not a file. An extension made only of digits has
            // never been one either, and output is full of `1.2.3`.
            && extension.bytes().any(|b| b.is_ascii_alphabetic())
        {
            return true;
        }
    }
    // Extensionless path with `/` (e.g. `bin/mytool`, `/tmp/output`, `bin/python3.12`).
    if has_slash {
        return base.chars().any(char::is_alphabetic);
    }
    // Bare well-known extensionless file (e.g. `Makefile`, `Dockerfile`, `LICENSE`).
    is_well_known_bare_extensionless_filename(base)
}

/// Return the home directory if available from environment or system.
pub(crate) fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))
}

/// Resolve a candidate path string (handling `file://`, `~`, `~/`, absolute, and relative paths)
/// into a canonicalized PathBuf if it exists on disk as a file.
pub(crate) fn resolve_candidate_path(base_dir: &Path, path: &str) -> Option<PathBuf> {
    resolve_candidate_path_under(base_dir, path, home_directory().as_deref())
}

/// `resolve_candidate_path` with the home folder given, so a guard can supply
/// one that is not the person's.
///
/// A path under a folder macOS guards (`PROTECTED_HOME_FOLDERS`,
/// `PROTECTED_VOLUMES_ROOT`) is refused as written, before anything touches the
/// disk, unless it is inside `base_dir`: looking it up would have macOS ask the
/// person, in Operon's name, about a file only an agent's output pointed at
/// (change 265).
pub(crate) fn resolve_candidate_path_under(
    base_dir: &Path,
    path: &str,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let clean = strip_file_url_prefix(path);
    let clean = clean.as_ref();
    let candidate = if let Some(stripped) = clean.strip_prefix("~/") {
        home?.join(stripped)
    } else if clean == "~" {
        home?.to_path_buf()
    } else if clean.starts_with('/') {
        PathBuf::from(clean)
    } else {
        base_dir.join(clean)
    };
    let candidate = lexically_normal(&candidate);
    if is_in_protected_folder(&candidate, home) && !is_inside_folder(&candidate, base_dir) {
        return None;
    }
    let resolved = candidate.canonicalize().ok()?;
    if !resolved.is_file() {
        return None;
    }
    Some(resolved)
}

/// `path` with `.` and `..` taken out by reading it rather than by asking the
/// disk. The candidates here are absolute, so a `..` at the root stays there.
fn lexically_normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// Whether macOS asks before an app looks at `path`: under the home folder's
/// Desktop, Documents or Downloads, or on a mounted volume. Compared without
/// case, because APFS finds `~/downloads` as readily as `~/Downloads`, and
/// without the data volume's prefix, which reaches the same home folder.
pub(crate) fn is_in_protected_folder(path: &Path, home: Option<&Path>) -> bool {
    let folded = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let path = folded(path);
    let data_volume = folded(Path::new(SYSTEM_DATA_VOLUME_ROOT));
    let path = match path.strip_prefix(&data_volume) {
        Ok(rest) => Path::new("/").join(rest),
        Err(_) => path,
    };
    let under = |root: &Path| path.starts_with(folded(root));
    under(Path::new(PROTECTED_VOLUMES_ROOT))
        || home.is_some_and(|home| {
            let home = lexically_normal(home);
            PROTECTED_HOME_FOLDERS
                .iter()
                .any(|folder| under(&home.join(folder)))
        })
}

/// Whether `path` is inside `folder` as given or as canonicalized. Only the
/// folder is resolved, and it is one the person registered.
fn is_inside_folder(path: &Path, folder: &Path) -> bool {
    path.starts_with(lexically_normal(folder))
        || folder
            .canonicalize()
            .is_ok_and(|canonical| path.starts_with(canonical))
}

/// Where a path found in output actually is, or nothing.
///
/// Relative paths are resolved against the session's folder and absolute ones
/// are taken as they are; either way the result has to be inside the folder,
/// so a stack trace naming somebody's home directory cannot turn a click into
/// a way of reading files this session has nothing to do with.
#[cfg(test)]
pub(crate) fn resolve_terminal_path(worktree: &Path, path: &str) -> Option<PathBuf> {
    let resolved = resolve_candidate_path(worktree, path)?;
    let root = worktree
        .canonicalize()
        .unwrap_or_else(|_| worktree.to_path_buf());
    resolved.starts_with(&root).then_some(resolved)
}

/// Where a path found in terminal output is, resolving first against the session's
/// active worktree (if any) and falling back to the project root.
/// For absolute and tilde paths, also resolves if the file exists on disk outside project root.
#[cfg(test)]
pub(crate) fn resolve_terminal_session_path(
    worktree: Option<&Path>,
    project_root: &Path,
    path: &str,
) -> Option<PathBuf> {
    if let Some(wt) = worktree.filter(|wt| *wt != project_root) {
        if let Some(resolved) = resolve_terminal_path(wt, path) {
            return Some(resolved);
        }
    }
    if let Some(resolved) = resolve_terminal_path(project_root, path) {
        return Some(resolved);
    }
    let clean = strip_file_url_prefix(path);
    let clean = clean.as_ref();
    if clean.starts_with('/') || clean.starts_with('~') {
        if let Some(resolved) = resolve_candidate_path(project_root, path) {
            return Some(resolved);
        }
    }
    None
}

/// Resolve a terminal output path using `worktree`, live `cwd`, and optional
/// `project_root` (allowing pathless / 「未分類」 sessions to resolve absolute,
/// `~/`, and `cwd`-relative paths, and allowing `..` paths that remain inside
/// `worktree`/`project_root`, or `cwd` when no project exists).
pub(crate) fn resolve_terminal_session_path_with_cwd(
    worktree: Option<&Path>,
    cwd: Option<&Path>,
    project_root: Option<&Path>,
    path: &str,
) -> Option<PathBuf> {
    let clean = strip_file_url_prefix(path);
    let clean = clean.as_ref();
    if clean.is_empty() {
        return None;
    }
    let is_abs_or_tilde = clean.starts_with('/') || clean.starts_with("~/") || clean == "~";
    if is_abs_or_tilde {
        for base in [worktree, cwd, project_root].into_iter().flatten() {
            if let Some(resolved) = resolve_candidate_path(base, clean) {
                return Some(resolved);
            }
        }
        return resolve_candidate_path(Path::new("/"), clean);
    }

    let has_project_or_worktree = project_root.is_some() || worktree.is_some();
    let boundary_roots: Vec<PathBuf> = if has_project_or_worktree {
        [worktree, project_root]
            .into_iter()
            .flatten()
            .map(|r| r.canonicalize().unwrap_or_else(|_| r.to_path_buf()))
            .collect()
    } else {
        cwd.into_iter()
            .map(|r| r.canonicalize().unwrap_or_else(|_| r.to_path_buf()))
            .collect()
    };
    if boundary_roots.is_empty() {
        return None;
    }

    let check_under = |base: &Path| -> Option<PathBuf> {
        let resolved = resolve_candidate_path(base, clean)?;
        boundary_roots
            .iter()
            .any(|root| resolved.starts_with(root))
            .then_some(resolved)
    };

    if let Some(wt) = worktree.filter(|wt| Some(*wt) != project_root) {
        if let Some(resolved) = check_under(wt) {
            return Some(resolved);
        }
    }
    if let Some(cwd_dir) = cwd.filter(|c| Some(*c) != worktree && Some(*c) != project_root) {
        if let Some(resolved) = check_under(cwd_dir) {
            return Some(resolved);
        }
    }
    if let Some(proj) = project_root {
        if let Some(resolved) = check_under(proj) {
            return Some(resolved);
        }
    }
    None
}

/// What the pane needs in order to draw the openable things in the rows it can
/// see, and to say which one was clicked.
pub(crate) struct TerminalLinkOverlay<'a> {
    /// Resolved paths, from the application's cache. A path that is not in here
    /// yet has not been probed; one that is here as `None` is not a file. Only
    /// a resolved one is drawn as openable, so the pane never underlines
    /// something a click could not open.
    pub(crate) resolved: &'a HashMap<String, Option<PathBuf>>,
    /// Candidates found in visible rows that the cache has never heard of.
    /// Filled while drawing and drained outside it — a `fs::metadata` call in a
    /// draw path is what the draw-path/Rust invariant tests in `src/tests.rs` forbids.
    pub(crate) unresolved: &'a mut Vec<String>,
    pub(crate) palette: &'a Palette,
    /// The captured text the rows were laid out from, one line per row. Read
    /// only for the hovered row, for the OSC 8 links its layout has dropped.
    pub(crate) raw_output: Option<&'a str>,
}

/// Draw the underline under everything openable on this row, and answer which
/// one the pointer is on.
///
/// Returns the target under the pointer so the caller can decide what a click
/// means: the pane owns focus and typing, and stealing every click would take
/// the keyboard away from an agent that is being talked to.
#[cfg(test)]
pub(crate) fn terminal_row_links(
    ui: &egui::Ui,
    text: &str,
    rect: egui::Rect,
    cell: egui::Vec2,
    overlay: &mut TerminalLinkOverlay<'_>,
) -> Option<TerminalTargetKind> {
    let hover_pos = ui.input(|input| input.pointer.hover_pos());
    let raw_line = overlay.raw_output.and_then(|raw| raw.split('\n').next());
    terminal_row_links_at_pointer(ui, hover_pos, text, raw_line, rect, cell, overlay)
}

pub(crate) fn terminal_row_links_at_pointer(
    ui: &egui::Ui,
    hover_pos: Option<egui::Pos2>,
    text: &str,
    raw_line: Option<&str>,
    rect: egui::Rect,
    cell: egui::Vec2,
    overlay: &mut TerminalLinkOverlay<'_>,
) -> Option<TerminalTargetKind> {
    // Only the row under the pointer is read. The underline is drawn on hover
    // and nowhere else, so reading every visible row on every frame bought
    // nothing (change 208); a path is probed the first time it is hovered.
    let pointer = hover_pos.filter(|position| rect.contains(*position))?;
    let mut under_pointer = None;
    // OSC 8 links first, so a label that is itself a URL opens the link's own
    // target. The raw line is only trusted while it still lays out to the row
    // being drawn; a capture that moved on since would place them wrongly.
    let mut targets = raw_line
        .filter(|raw| raw.contains("\u{1b}]8;"))
        .map(clean_terminal_line)
        .filter(|raw| {
            let mut job = LayoutJob::default();
            append_terminal_line(&mut job, raw, TerminalTextStyle::default(), overlay.palette);
            job.text == text
        })
        .map(|raw| terminal_hyperlinks(&raw))
        .unwrap_or_default();
    targets.extend(terminal_targets(text));
    for target in targets {
        let openable = match &target.kind {
            TerminalTargetKind::Url(_) => true,
            TerminalTargetKind::Path { path, .. } => match overlay.resolved.get(path) {
                Some(resolved) => resolved.is_some(),
                None => {
                    if overlay.unresolved.len() < TERMINAL_PATH_PROBE_LIMIT
                        && !overlay.unresolved.iter().any(|seen| seen == path)
                    {
                        overlay.unresolved.push(path.clone());
                        // Probed at the start of the next frame; ask for it
                        // rather than wait for the pointer to move.
                        ui.ctx().request_repaint();
                    }
                    false
                }
            },
        };
        if !openable {
            continue;
        }
        let span = egui::Rect::from_min_size(
            egui::pos2(rect.left() + target.column as f32 * cell.x, rect.top()),
            egui::vec2(target.columns as f32 * cell.x, cell.y),
        );
        if span.contains(pointer) && under_pointer.is_none() {
            // Only on hover. A pane of permanently underlined words is a pane
            // that is harder to read than the plain text it replaced.
            ui.painter().hline(
                span.x_range(),
                span.bottom() - 1.0,
                egui::Stroke::new(1.0_f32, overlay.palette.accent_text),
            );
            under_pointer = Some(target.kind.clone());
        }
    }
    under_pointer
}

/// What a terminal types for files dropped on it: each path with the shell's
/// special characters escaped by `\`, as Terminal.app does, separated and
/// followed by a space. Claude Code, Codex and Gemini read a pasted image
/// path in this form as an attachment. `None` when nothing has a path.
pub(crate) fn terminal_drop_text<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Option<String> {
    let mut text = String::new();
    for path in paths {
        let path = path.to_string_lossy();
        if path.is_empty() {
            continue;
        }
        for character in path.chars() {
            if character.is_ascii()
                && !character.is_ascii_alphanumeric()
                && !"-_./,:@+%=".contains(character)
            {
                text.push('\\');
            }
            text.push(character);
        }
        text.push(' ');
    }
    (!text.is_empty()).then_some(text)
}

/// Most wheel notches forwarded in one frame: a flung trackpad must not queue
/// pages of reports behind the next keystroke.
pub(crate) const TERMINAL_WHEEL_MAX_NOTCHES: u32 = 10;

/// The input a native terminal would send for `notches` wheel notches at the
/// grid cell `(column, row)` (zero-based); positive is up, toward older output.
///
/// Empty on the normal screen: there the history is tmux's, and the pane's
/// own scroll area shows it. On the alternate screen the CLI keeps its
/// history itself, so the wheel goes to it — as a mouse report in the
/// encoding it asked for, or, when it asked for no mouse, as arrow keys, the
/// way xterm's alternate-scroll mode does (change 355).
pub(crate) fn terminal_wheel_input(
    mouse: TerminalMouse,
    notches: i32,
    column: u16,
    row: u16,
) -> Vec<TerminalInput> {
    if !mouse.alternate || notches == 0 {
        return Vec::new();
    }
    let count = notches.unsigned_abs().min(TERMINAL_WHEEL_MAX_NOTCHES) as usize;
    let up = notches > 0;
    if !mouse.tracking {
        let key = if up { "Up" } else { "Down" };
        return vec![TerminalInput::Key(key.to_owned()); count];
    }
    // Button 64 is wheel up and 65 wheel down; reports are one-based.
    let button: u16 = if up { 64 } else { 65 };
    let (x, y) = (column.saturating_add(1), row.saturating_add(1));
    let report = if mouse.sgr {
        format!("\x1b[<{button};{x};{y}M").into_bytes()
    } else {
        // The legacy encoding is one byte per value offset by 32 and cannot
        // name a cell past 223.
        let byte = |value: u16| (value.min(223) + 32) as u8;
        vec![0x1b, b'[', b'M', byte(button), byte(x), byte(y)]
    };
    vec![TerminalInput::Bytes(report.repeat(count))]
}
