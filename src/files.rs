use crate::*;

pub(crate) fn list_files(root: &Path, limit: usize) -> FileScanSnapshot {
    visit_with_limits_typed(
        root,
        limit,
        FILE_SCAN_VISIT_LIMIT,
        DIRECTORY_ENTRY_BUFFER_LIMIT,
        |_, file_type| file_type.is_file(),
    )
}

/// Fold the flat list of paths a scan returns back into the tree they came
/// from. Directories are the ones the paths imply, so an empty one — or one
/// holding nothing the scan accepted — simply is not here.
///
/// At each level directories come first and then files, both by name, which is
/// the order every file tree a person has used puts them in.
pub(crate) fn build_file_tree(paths: &[PathBuf]) -> Vec<FileTreeNode> {
    fn insert(level: &mut Vec<FileTreeNode>, prefix: &Path, mut components: std::path::Components) {
        let Some(component) = components.next() else {
            return;
        };
        let name = component.as_os_str().to_string_lossy().into_owned();
        let path = prefix.join(component);
        // The scan hands paths over sorted, so the node this path needs is
        // almost always the one just added. Checking it first is what keeps a
        // directory of ten thousand files from costing ten thousand scans of
        // its own siblings.
        let index = if level.last().is_some_and(|node| node.name == name) {
            level.len() - 1
        } else if let Some(index) = level.iter().position(|node| node.name == name) {
            index
        } else {
            level.push(FileTreeNode {
                name,
                path: path.clone(),
                children: Vec::new(),
                subtree_hash: 0,
            });
            level.len() - 1
        };
        insert(&mut level[index].children, &path, components);
    }

    fn sort_and_hash(level: &mut Vec<FileTreeNode>) {
        use std::hash::{Hash, Hasher};
        level.sort_by(|left, right| {
            right
                .is_directory()
                .cmp(&left.is_directory())
                .then_with(|| left.name.cmp(&right.name))
        });
        for node in level {
            sort_and_hash(&mut node.children);
            let mut h = FastHasher::new();
            node.name.hash(&mut h);
            h.write(node.path.as_os_str().as_encoded_bytes());
            node.children.len().hash(&mut h);
            for child in &node.children {
                child.subtree_hash.hash(&mut h);
            }
            node.subtree_hash = h.finish();
        }
    }

    let mut roots = Vec::new();
    for path in paths {
        insert(&mut roots, Path::new(""), path.components());
    }
    sort_and_hash(&mut roots);
    roots
}

/// A common project-text format the editor can colour without needing to read
/// the whole tree. The extension is only a display hint: all files still open
/// as text when they pass the editor's safety checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EditorLanguage {
    Plain,
    Markdown,
    Rust,
    JavaScript,
    TypeScript,
    Python,
    Go,
    Ruby,
    Shell,
    C,
    Cpp,
    Swift,
    Kotlin,
    Java,
    CSharp,
    ObjectiveC,
    Php,
    Vue,
    Sql,
    Html,
    Xml,
    Css,
    Json,
    Toml,
    Yaml,
    Ini,
    Dockerfile,
    Makefile,
    Lua,
    Diff,
    Extension(&'static str),
}

/// The one extension classification shared by the project-tree icon and the
/// editor. Keeping them together stops a format that looks like code in the
/// tree from unexpectedly opening as uncoloured prose.
pub(crate) fn editor_language(path: &Path) -> EditorLanguage {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if matches!(name.as_str(), "dockerfile" | "containerfile")
        || name.starts_with("dockerfile.")
        || name.starts_with("containerfile.")
    {
        return EditorLanguage::Dockerfile;
    }
    if matches!(name.as_str(), "makefile" | "gnumakefile" | "justfile") {
        return EditorLanguage::Makefile;
    }
    if name == ".env"
        || name.starts_with(".env.")
        || matches!(
            name.as_str(),
            ".envrc"
                | ".bashrc"
                | ".bash_profile"
                | ".bash_logout"
                | ".zshrc"
                | ".zshenv"
                | ".zprofile"
                | ".profile"
        )
    {
        return EditorLanguage::Shell;
    }
    if matches!(
        name.as_str(),
        "gemfile" | "rakefile" | "podfile" | "fastfile" | "brewfile" | "vagrantfile"
    ) {
        return EditorLanguage::Ruby;
    }
    if matches!(
        name.as_str(),
        ".editorconfig" | ".gitconfig" | ".npmrc" | ".yarnrc"
    ) {
        return EditorLanguage::Ini;
    }
    match extension.as_str() {
        "md" | "markdown" | "mdx" => EditorLanguage::Markdown,
        "rs" => EditorLanguage::Rust,
        "js" | "jsx" | "mjs" | "cjs" => EditorLanguage::JavaScript,
        "ts" | "tsx" | "mts" | "cts" => EditorLanguage::TypeScript,
        "py" => EditorLanguage::Python,
        "go" => EditorLanguage::Go,
        "rb" => EditorLanguage::Ruby,
        "sh" | "bash" | "zsh" | "fish" => EditorLanguage::Shell,
        "c" => EditorLanguage::C,
        "h" | "cc" | "cp" | "cpp" | "cxx" | "hpp" | "hxx" => EditorLanguage::Cpp,
        "swift" => EditorLanguage::Swift,
        "kt" | "kts" => EditorLanguage::Kotlin,
        "java" => EditorLanguage::Java,
        "cs" => EditorLanguage::CSharp,
        "m" | "mm" => EditorLanguage::ObjectiveC,
        "php" => EditorLanguage::Php,
        "vue" => EditorLanguage::Vue,
        "sql" => EditorLanguage::Sql,
        "html" | "htm" | "xhtml" => EditorLanguage::Html,
        "xml" | "xsd" | "xsl" | "xslt" | "svg" | "plist" | "entitlements" => EditorLanguage::Xml,
        "css" => EditorLanguage::Css,
        "scss" => EditorLanguage::Extension("scss"),
        "sass" => EditorLanguage::Extension("sass"),
        "less" => EditorLanguage::Extension("less"),
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" => EditorLanguage::Json,
        "toml" => EditorLanguage::Toml,
        "yaml" | "yml" => EditorLanguage::Yaml,
        "ini" | "cfg" | "conf" | "properties" | "xcconfig" => EditorLanguage::Ini,
        "lua" => EditorLanguage::Lua,
        "diff" | "patch" => EditorLanguage::Diff,
        "proto" => EditorLanguage::Extension("proto"),
        "graphql" | "gql" => EditorLanguage::Extension("graphql"),
        "tf" | "tfvars" | "hcl" => EditorLanguage::Extension("hcl"),
        "nix" => EditorLanguage::Extension("nix"),
        "zig" => EditorLanguage::Extension("zig"),
        "svelte" => EditorLanguage::Extension("svelte"),
        "astro" => EditorLanguage::Extension("astro"),
        "tex" | "sty" | "cls" => EditorLanguage::Extension("tex"),
        "csv" => EditorLanguage::Extension("csv"),
        "tsv" => EditorLanguage::Extension("tsv"),
        "ex" | "exs" => EditorLanguage::Extension("ex"),
        "erl" | "hrl" => EditorLanguage::Extension("erl"),
        "hs" => EditorLanguage::Extension("hs"),
        "ml" | "mli" => EditorLanguage::Extension("ml"),
        "clj" | "cljs" | "edn" => EditorLanguage::Extension("clj"),
        "scala" => EditorLanguage::Extension("scala"),
        "dart" => EditorLanguage::Extension("dart"),
        "r" => EditorLanguage::Extension("r"),
        "jl" => EditorLanguage::Extension("jl"),
        "pl" | "pm" => EditorLanguage::Extension("pl"),
        "ps1" => EditorLanguage::Extension("ps1"),
        "cmake" => EditorLanguage::Extension("cmake"),
        "rst" => EditorLanguage::Extension("rst"),
        "sol" => EditorLanguage::Extension("sol"),
        "wgsl" => EditorLanguage::Extension("wgsl"),
        _ => EditorLanguage::Plain,
    }
}

/// The language a fenced code block's info string names.
///
/// The project tree classifies by extension and a fence is labelled with a
/// word, so the words agents write that are not also extensions are listed
/// here, and everything else is tried as an extension through
/// `editor_language`. That is what makes a fence marked `rs`, `py`, `yml`, or
/// `json` work without a second table to keep in step with the first, and what
/// makes `text` and `output` land on `Plain` — which is the value
/// `syntax_layout` reads as "leave this alone".
///
/// Only the first word counts. A fence may carry attributes after its language
/// (`rust,ignore`, `python title="x"`), and the language is the part before
/// them.
pub(crate) fn fence_language(tag: &str) -> EditorLanguage {
    let word = tag
        .split([' ', '\t', ',', ';', '{'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match word.as_str() {
        "" => EditorLanguage::Plain,
        "rust" => EditorLanguage::Rust,
        "javascript" | "node" => EditorLanguage::JavaScript,
        "typescript" => EditorLanguage::TypeScript,
        "python" => EditorLanguage::Python,
        "golang" => EditorLanguage::Go,
        "ruby" => EditorLanguage::Ruby,
        "shell" | "console" | "terminal" | "shell-session" => EditorLanguage::Shell,
        "objective-c" | "objc" => EditorLanguage::ObjectiveC,
        "c++" => EditorLanguage::Cpp,
        "c#" | "csharp" => EditorLanguage::CSharp,
        "kotlin" => EditorLanguage::Kotlin,
        "dockerfile" => EditorLanguage::Dockerfile,
        "makefile" | "make" => EditorLanguage::Makefile,
        other => editor_language(Path::new(&format!("fence.{other}"))),
    }
}

/// Which of the three file faces a name gets. Extension only: reading the file
/// to find out would mean reading every file in the tree.
pub(crate) fn file_tree_icon(name: &str) -> &'static str {
    match editor_language(Path::new(name)) {
        EditorLanguage::Markdown => ICON_FILE_MARKDOWN,
        EditorLanguage::Plain => ICON_FILE,
        _ => ICON_FILE_CODE,
    }
}

/// Whether this file is Markdown, which is the one format the editor can show
/// two ways.
pub(crate) fn is_markdown(path: &Path) -> bool {
    editor_language(path) == EditorLanguage::Markdown
}

/// Whether this file is a supported image format (PNG, JPEG, GIF, WebP, BMP, ICO)
/// that can be visually previewed in the editor.
pub(crate) fn is_image(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"
    )
}

#[allow(dead_code)]
fn lower_extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

#[allow(dead_code)]
pub(crate) fn is_svg(path: &Path) -> bool {
    lower_extension(path) == "svg"
}

#[allow(dead_code)]
pub(crate) fn is_html(path: &Path) -> bool {
    matches!(lower_extension(path).as_str(), "html" | "htm" | "xhtml")
}

#[allow(dead_code)]
pub(crate) fn is_pdf(path: &Path) -> bool {
    lower_extension(path) == "pdf"
}

#[allow(dead_code)]
pub(crate) fn is_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if name.ends_with(".tar.gz") {
        return true;
    }
    matches!(lower_extension(path).as_str(), "zip" | "tar" | "gz" | "tgz")
}

#[allow(dead_code)]
pub(crate) fn is_tabular(path: &Path) -> bool {
    matches!(lower_extension(path).as_str(), "csv" | "tsv")
}

#[allow(dead_code)]
pub(crate) fn is_diff_file(path: &Path) -> bool {
    matches!(lower_extension(path).as_str(), "diff" | "patch")
}

#[allow(dead_code)]
pub(crate) fn is_structured_text(path: &Path) -> bool {
    matches!(
        lower_extension(path).as_str(),
        "json"
            | "jsonl"
            | "ndjson"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "xsd"
            | "xsl"
            | "xslt"
            | "plist"
    )
}

#[allow(dead_code)]
pub(crate) fn is_video(path: &Path) -> bool {
    matches!(
        lower_extension(path).as_str(),
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" | "flv" | "wmv"
    )
}

#[allow(dead_code)]
pub(crate) fn is_audio(path: &Path) -> bool {
    matches!(
        lower_extension(path).as_str(),
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "aiff"
    )
}

/// Magic-byte format detected from the leading bytes of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum FileMagicKind {
    Unknown,
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Ico,
    Pdf,
    Zip,
    Gzip,
    Tar,
    MachO,
    Elf,
    Wasm,
    Sqlite,
    Mp4,
    M4a,
    Webm,
    Mp3,
    Wav,
    Flac,
    Ogg,
    BinaryNul,
}

#[allow(dead_code)]
impl FileMagicKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
            Self::Bmp => "BMP",
            Self::Ico => "ICO",
            Self::Pdf => "PDF",
            Self::Zip => "ZIP",
            Self::Gzip => "GZIP",
            Self::Tar => "TAR",
            Self::MachO => "Mach-O",
            Self::Elf => "ELF",
            Self::Wasm => "WASM",
            Self::Sqlite => "SQLite",
            Self::Mp4 => "MP4/MOV",
            Self::M4a => "M4A/Audio",
            Self::Webm => "WebM/Matroska",
            Self::Mp3 => "MP3",
            Self::Wav => "WAV",
            Self::Flac => "FLAC",
            Self::Ogg => "OGG",
            Self::BinaryNul => "Binary",
        }
    }
}

/// Sniff binary or container signatures from a file header slice (typically up
/// to the first 512 bytes). Never panics on short or empty slices.
#[allow(dead_code)]
pub(crate) fn detect_magic_kind(header: &[u8]) -> FileMagicKind {
    if header.starts_with(b"\x89PNG\r\n\x1a\n") {
        return FileMagicKind::Png;
    }
    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return FileMagicKind::Jpeg;
    }
    if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        return FileMagicKind::Gif;
    }
    if header.len() >= 12 && header.starts_with(b"RIFF") && &header[8..12] == b"WEBP" {
        return FileMagicKind::Webp;
    }
    if header.len() >= 12 && header.starts_with(b"RIFF") && &header[8..12] == b"WAVE" {
        return FileMagicKind::Wav;
    }
    if header.starts_with(b"BM") && header.len() >= 6 {
        return FileMagicKind::Bmp;
    }
    if header.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return FileMagicKind::Ico;
    }
    if header.starts_with(b"%PDF-") {
        return FileMagicKind::Pdf;
    }
    if header.starts_with(b"PK\x03\x04")
        || header.starts_with(b"PK\x05\x06")
        || header.starts_with(b"PK\x07\x08")
    {
        return FileMagicKind::Zip;
    }
    if header.starts_with(&[0x1F, 0x8B]) {
        return FileMagicKind::Gzip;
    }
    if header.len() >= 263 && &header[257..262] == b"ustar" {
        return FileMagicKind::Tar;
    }
    if header.len() >= 4 {
        let m = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        if matches!(
            m,
            0xFEED_FACE | 0xFEED_FACF | 0xCEFA_EDFE | 0xCFFA_EDFE | 0xCAFE_BABE | 0xBEBA_FECA
        ) {
            return FileMagicKind::MachO;
        }
    }
    if header.starts_with(b"\x7FELF") {
        return FileMagicKind::Elf;
    }
    if header.starts_with(b"\x00asm") {
        return FileMagicKind::Wasm;
    }
    if header.starts_with(b"SQLite format 3\0") {
        return FileMagicKind::Sqlite;
    }
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if matches!(brand, b"M4A " | b"M4B " | b"F4A ") {
            return FileMagicKind::M4a;
        }
        return FileMagicKind::Mp4;
    }
    if header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return FileMagicKind::Webm;
    }
    if header.starts_with(b"ID3")
        || (header.len() >= 2 && header[0] == 0xFF && matches!(header[1], 0xFB | 0xF3 | 0xF2))
    {
        return FileMagicKind::Mp3;
    }
    if header.starts_with(b"fLaC") {
        return FileMagicKind::Flac;
    }
    if header.starts_with(b"OggS") {
        return FileMagicKind::Ogg;
    }
    if header.contains(&0) {
        return FileMagicKind::BinaryNul;
    }
    FileMagicKind::Unknown
}

/// Unified viewer classification combining extension and magic-byte sniffing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum RichFileKind {
    Markdown,
    Html,
    Svg,
    Image,
    Json,
    Yaml,
    Toml,
    Xml,
    Csv,
    Tsv,
    Diff,
    Pdf,
    Video,
    Audio,
    Archive,
    CodeOrText,
    Binary,
}

/// Classify a file by combining extension hints and header magic bytes.
/// A text-extension file containing NUL bytes safely classifies as `Binary`
/// instead of failing to open.
#[allow(dead_code)]
pub(crate) fn classify_rich_file(path: &Path, header: &[u8]) -> RichFileKind {
    let magic = detect_magic_kind(header);
    match magic {
        FileMagicKind::Pdf => return RichFileKind::Pdf,
        FileMagicKind::Zip | FileMagicKind::Gzip | FileMagicKind::Tar => {
            return RichFileKind::Archive;
        }
        FileMagicKind::Png
        | FileMagicKind::Jpeg
        | FileMagicKind::Gif
        | FileMagicKind::Webp
        | FileMagicKind::Bmp
        | FileMagicKind::Ico => return RichFileKind::Image,
        FileMagicKind::MachO | FileMagicKind::Elf | FileMagicKind::Wasm | FileMagicKind::Sqlite => {
            return RichFileKind::Binary
        }
        FileMagicKind::Mp4 | FileMagicKind::Webm => return RichFileKind::Video,
        FileMagicKind::M4a
        | FileMagicKind::Mp3
        | FileMagicKind::Wav
        | FileMagicKind::Flac
        | FileMagicKind::Ogg => {
            return RichFileKind::Audio;
        }
        FileMagicKind::BinaryNul => return RichFileKind::Binary,
        FileMagicKind::Unknown => {}
    }

    if is_markdown(path) {
        return RichFileKind::Markdown;
    }
    if is_html(path) {
        return RichFileKind::Html;
    }
    if is_svg(path) {
        return RichFileKind::Svg;
    }
    if is_image(path) {
        return RichFileKind::Image;
    }
    if is_pdf(path) {
        return RichFileKind::Pdf;
    }
    if is_archive(path) {
        return RichFileKind::Archive;
    }
    if is_video(path) {
        return RichFileKind::Video;
    }
    if is_audio(path) {
        return RichFileKind::Audio;
    }
    if is_diff_file(path) {
        return RichFileKind::Diff;
    }
    match lower_extension(path).as_str() {
        "csv" => RichFileKind::Csv,
        "tsv" => RichFileKind::Tsv,
        "json" | "jsonl" | "ndjson" => RichFileKind::Json,
        "yaml" | "yml" => RichFileKind::Yaml,
        "toml" => RichFileKind::Toml,
        "xml" | "xsd" | "xsl" | "xslt" | "plist" => RichFileKind::Xml,
        _ => RichFileKind::CodeOrText,
    }
}

/// High-level file category for terminal link action menus and viewers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TerminalFileKind {
    Html,
    Video,
    Image,
    Audio,
    PdfOrDocument,
    Markdown,
    CodeOrText,
    Other,
}

/// Whether a lowercase file basename is a well-known dotfile or extensionless
/// text/config file that can be opened as code or plain text in Operon.
pub(crate) fn is_well_known_text_filename(name_lower: &str) -> bool {
    if name_lower.starts_with('.') && name_lower.ends_with("ignore") {
        return true;
    }
    if name_lower.starts_with(".env.")
        || name_lower.starts_with(".eslintrc.")
        || name_lower.starts_with(".prettierrc.")
        || name_lower.starts_with(".babelrc.")
        || name_lower.starts_with("dockerfile.")
        || name_lower.starts_with("containerfile.")
    {
        return true;
    }
    matches!(
        name_lower,
        ".env"
            | ".envrc"
            | ".editorconfig"
            | ".gitattributes"
            | ".gitmodules"
            | ".gitconfig"
            | ".gitkeep"
            | ".keep"
            | ".mailmap"
            | ".npmrc"
            | ".yarnrc"
            | ".nvmrc"
            | ".eslintrc"
            | ".prettierrc"
            | ".babelrc"
            | ".stylelintrc"
            | ".commitlintrc"
            | ".lintstagedrc"
            | ".browserslistrc"
            | ".htaccess"
            | ".htpasswd"
            | ".bashrc"
            | ".bash_profile"
            | ".bash_logout"
            | ".zshrc"
            | ".zshenv"
            | ".zprofile"
            | ".profile"
            | ".vimrc"
            | ".gvimrc"
            | ".inputrc"
            | ".screenrc"
            | ".wgetrc"
            | ".curlrc"
            | ".netrc"
            | ".pypirc"
            | ".gemrc"
            | ".irbrc"
            | ".pryrc"
            | ".clang-format"
            | ".clang-tidy"
            | ".flake8"
            | ".pylintrc"
            | ".tool-versions"
            | ".node-version"
            | ".python-version"
            | ".ruby-version"
            | ".rust-version"
            | ".java-version"
            | ".swift-version"
            | ".go-version"
            | ".terraform-version"
            | ".direnvrc"
            | ".watchmanconfig"
            | ".flowconfig"
            | ".luacheckrc"
            | ".markdownlintrc"
            | "makefile"
            | "gnumakefile"
            | "dockerfile"
            | "containerfile"
            | "justfile"
            | "rakefile"
            | "gemfile"
            | "podfile"
            | "fastfile"
            | "brewfile"
            | "procfile"
            | "vagrantfile"
            | "jenkinsfile"
            | "caddyfile"
            | "taskfile"
            | "tiltfile"
            | "earthfile"
            | "license"
            | "licence"
            | "copying"
            | "notice"
            | "authors"
            | "contributors"
            | "readme"
            | "changelog"
            | "changes"
            | "history"
            | "news"
            | "install"
            | "todo"
            | "codeowners"
            | "owners"
            | "security"
            | "version"
            | "gradlew"
            | "mvnw"
            | "configure"
    )
}

/// Classify a terminal file path by its extension (or filename) for action menus.
pub(crate) fn terminal_file_kind(path: &Path) -> TerminalFileKind {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if is_well_known_text_filename(&name) {
        return TerminalFileKind::CodeOrText;
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" | "xhtml" | "mhtml" => TerminalFileKind::Html,
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" | "flv" | "wmv" => TerminalFileKind::Video,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tiff" | "tif" | "heic"
        | "svg" => TerminalFileKind::Image,
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "aiff" => TerminalFileKind::Audio,
        "pdf" | "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" | "pages" | "numbers" | "key"
        | "rtf" => TerminalFileKind::PdfOrDocument,
        "md" | "markdown" | "mdx" => TerminalFileKind::Markdown,
        "txt" | "log" | "csv" | "tsv" | "env" | "gitignore" | "lock" | "diff" | "patch"
        | "graphql" | "proto" | "prisma" | "ignore" | "gql" | "scss" | "sass" | "less"
        | "svelte" | "astro" | "tf" | "tfvars" | "hcl" | "nix" | "zig" | "ex" | "exs" | "erl"
        | "hrl" | "hs" | "ml" | "mli" | "clj" | "cljs" | "edn" | "scala" | "groovy" | "gradle"
        | "dart" | "r" | "jl" | "pl" | "pm" | "fish" | "ps1" | "bat" | "cmd" | "cmake" | "mk"
        | "tex" | "rst" | "adoc" | "org" | "jsonc" | "json5" | "jsonl" | "ndjson" | "plist"
        | "entitlements" | "xcconfig" | "podspec" | "mod" | "sum" | "work" | "csproj" | "sln"
        | "fs" | "vb" | "wgsl" | "glsl" | "hlsl" | "metal" | "sol" | "editorconfig"
        | "gitattributes" | "dockerignore" | "npmrc" => TerminalFileKind::CodeOrText,
        _ if editor_language(path) != EditorLanguage::Plain => TerminalFileKind::CodeOrText,
        _ => TerminalFileKind::Other,
    }
}
pub(crate) fn file_scan_warning(scan: &FileScanSnapshot) -> Option<String> {
    (scan.truncated || scan.unreadable_directories > 0).then(|| {
        tf!(
            "スキャンの上限内で見つかったファイルを表示しています。{truncated}{unreadable}",
            truncated = if scan.truncated {
                tr(" 一部のファイルは省略されています。フォルダで絞り込むか、外部エディタを使ってください。")
            } else {
                ""
            },
            unreadable = if scan.unreadable_directories > 0 {
                tf!(" {unreadable_directories} 件のフォルダを読み取れませんでした。", unreadable_directories = scan.unreadable_directories)
            } else {
                String::new()
            }
        )
    })
}
pub(crate) fn find_named_files(root: &Path, name: &str, limit: usize) -> FileScanSnapshot {
    visit(root, limit, |path| {
        path.file_name().is_some_and(|file| file == name)
    })
}
pub(crate) fn find_named_files_any(root: &Path, names: &[&str], limit: usize) -> FileScanSnapshot {
    visit(root, limit, |path| {
        path.file_name()
            .and_then(|file| file.to_str())
            .is_some_and(|file| names.contains(&file))
    })
}
pub(crate) fn visit(
    root: &Path,
    limit: usize,
    accept: impl Fn(&Path) -> bool + Copy,
) -> FileScanSnapshot {
    visit_with_limits(
        root,
        limit,
        FILE_SCAN_VISIT_LIMIT,
        DIRECTORY_ENTRY_BUFFER_LIMIT,
        accept,
    )
}
pub(crate) fn visit_with_limits(
    root: &Path,
    limit: usize,
    visit_limit: usize,
    directory_entry_limit: usize,
    accept: impl Fn(&Path) -> bool + Copy,
) -> FileScanSnapshot {
    visit_with_limits_typed(
        root,
        limit,
        visit_limit,
        directory_entry_limit,
        |path, _| accept(path),
    )
}
fn is_excluded_scan_dir(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(".git" | "node_modules" | "target" | ".next")
    )
}
pub(crate) fn visit_with_limits_typed(
    root: &Path,
    limit: usize,
    visit_limit: usize,
    directory_entry_limit: usize,
    accept: impl Fn(&Path, &fs::FileType) -> bool + Copy,
) -> FileScanSnapshot {
    let mut scan = FileScanSnapshot::default();
    let mut directories = VecDeque::from([root.to_path_buf()]);
    let mut visited = 0;
    while let Some(current) = directories.pop_front() {
        if scan.paths.len() >= limit || visited >= visit_limit {
            scan.truncated = true;
            break;
        }
        let entries = match fs::read_dir(&current) {
            Ok(entries) => entries,
            Err(_) => {
                scan.unreadable_directories += 1;
                continue;
            }
        };
        let entry_budget = directory_entry_limit.min(visit_limit.saturating_sub(visited));
        let mut entries = entries.take(entry_budget).collect::<Vec<_>>();
        // Conservatively disclose truncation when the per-directory buffer is
        // full. This keeps both allocation and sorting bounded even for a
        // directory with millions of entries.
        if entries.len() == entry_budget {
            scan.truncated = true;
        }
        entries.sort_by_key(|entry| {
            entry
                .as_ref()
                .map(|entry| entry.file_name())
                .unwrap_or_default()
        });
        for entry in entries {
            if scan.paths.len() >= limit || visited >= visit_limit {
                scan.truncated = true;
                break;
            }
            visited += 1;
            let Ok(entry) = entry else {
                scan.unreadable_directories += 1;
                continue;
            };
            let Ok(file_type) = entry.file_type() else {
                scan.unreadable_directories += 1;
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if is_excluded_scan_dir(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap_or(&path);
            if accept(&path, &file_type) {
                scan.paths.push(relative.to_path_buf());
            }
            if file_type.is_dir() {
                directories.push_back(path);
            }
        }
    }
    scan.paths.sort();
    scan
}

pub(crate) const MAX_AT_MENTION_SUGGESTIONS: usize = 8;
pub(crate) const MAX_SYMBOLS_PER_FILE: usize = 64;
pub(crate) const MAX_PALETTE_FILE_CANDIDATES: usize = 16;
pub(crate) const MAX_PALETTE_SYMBOL_CANDIDATES: usize = 8;

/// One `@` context completion suggestion in the session launch request field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContextMentionCandidate {
    pub(crate) token: String,
    pub(crate) label: String,
    pub(crate) detail: String,
}

/// Detect an active `@<query>` token at the end of `input` (or before trailing cursor).
/// Returns `(byte_offset_of_at, query_slice)` when `@` is at start of input or preceded by whitespace.
pub(crate) fn active_at_mention_query(input: &str) -> Option<(usize, &str)> {
    let at_idx = input.rfind('@')?;
    if at_idx > 0 {
        let prev = input[..at_idx].chars().next_back()?;
        if !prev.is_whitespace() {
            return None;
        }
    }
    let query = &input[at_idx + 1..];
    if query.chars().any(char::is_whitespace) {
        return None;
    }
    Some((at_idx, query))
}

/// Rank `@diff`, `@knowledge:<title>`, and `@<relative-path>` candidates for `query`.
pub(crate) fn rank_context_mentions(
    query: &str,
    has_git_diff: bool,
    files: &[PathBuf],
    knowledge_titles: &[String],
) -> Vec<ContextMentionCandidate> {
    let q = query.trim().to_lowercase();
    let mut scored: Vec<(u8, ContextMentionCandidate)> = Vec::new();

    if has_git_diff && (q.is_empty() || "diff".contains(&q)) {
        let rank = if "diff".starts_with(&q) { 0 } else { 1 };
        scored.push((
            rank,
            ContextMentionCandidate {
                token: "@diff".to_string(),
                label: "@diff".to_string(),
                detail: tr("現在の Git 差分").to_string(),
            },
        ));
    }

    for title in knowledge_titles {
        let lower = title.to_lowercase();
        if q.is_empty() || lower.contains(&q) || "knowledge".starts_with(&q) {
            let rank = if lower.starts_with(&q) { 1 } else { 2 };
            let token = format!("@knowledge:{title}");
            scored.push((
                rank,
                ContextMentionCandidate {
                    label: token.clone(),
                    token,
                    detail: tr("ナレッジ").to_string(),
                },
            ));
        }
    }

    for path in files {
        let rel = path.display().to_string();
        let lower = rel.to_lowercase();
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if q.is_empty() || lower.contains(&q) {
            let rank = if file_name.starts_with(&q) || lower.starts_with(&q) {
                1
            } else {
                2
            };
            let token = format!("@{rel}");
            scored.push((
                rank,
                ContextMentionCandidate {
                    label: token.clone(),
                    token,
                    detail: tr("プロジェクトファイル").to_string(),
                },
            ));
        }
    }

    scored.sort_by(|(la, a), (lb, b)| la.cmp(lb).then_with(|| a.token.cmp(&b.token)));
    scored
        .into_iter()
        .take(MAX_AT_MENTION_SUGGESTIONS)
        .map(|(_, c)| c)
        .collect()
}

/// Replace the active `@...` token starting at `at_byte_index` with `replacement`.
pub(crate) fn apply_context_mention(
    input: &str,
    at_byte_index: usize,
    replacement: &str,
) -> String {
    if at_byte_index >= input.len() || !input.is_char_boundary(at_byte_index) {
        if input.is_empty() || input.ends_with(char::is_whitespace) {
            return format!("{input}{replacement} ");
        }
        return format!("{input} {replacement} ");
    }
    let prefix = &input[..at_byte_index];
    let rest = &input[at_byte_index..];
    let token_end = rest
        .find(char::is_whitespace)
        .map(|idx| at_byte_index + idx)
        .unwrap_or(input.len());
    let suffix = &input[token_end..];
    if suffix.starts_with(char::is_whitespace) || replacement.ends_with('\n') {
        format!("{prefix}{replacement}{suffix}")
    } else {
        format!("{prefix}{replacement} {suffix}")
    }
}

/// A top-level symbol extracted from an open source file for palette navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeSymbol {
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) line: usize,
}

fn parse_identifier_prefix(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let end = trimmed
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(trimmed.len());
    (end > 0).then_some(&trimmed[..end])
}

/// Extract up to `MAX_SYMBOLS_PER_FILE` function and type definitions from `text`.
pub(crate) fn extract_file_symbols(path: &Path, text: &str) -> Vec<CodeSymbol> {
    let lang = editor_language(path);
    if matches!(
        lang,
        EditorLanguage::Plain
            | EditorLanguage::Markdown
            | EditorLanguage::Json
            | EditorLanguage::Toml
            | EditorLanguage::Yaml
            | EditorLanguage::Ini
            | EditorLanguage::Html
            | EditorLanguage::Xml
            | EditorLanguage::Css
            | EditorLanguage::Diff
    ) {
        return Vec::new();
    }
    let mut symbols = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        if symbols.len() >= MAX_SYMBOLS_PER_FILE {
            break;
        }
        let line = raw_line.trim_start();
        if line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        let stripped = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub(super) "))
            .or_else(|| line.strip_prefix("pub "))
            .or_else(|| line.strip_prefix("export default "))
            .or_else(|| line.strip_prefix("export "))
            .unwrap_or(line);
        let stripped = stripped.strip_prefix("async ").unwrap_or(stripped);
        let stripped = stripped.strip_prefix("unsafe ").unwrap_or(stripped);
        let stripped = stripped.strip_prefix("const ").unwrap_or(stripped);

        let candidate = if let Some(rest) = stripped
            .strip_prefix("fn ")
            .or_else(|| stripped.strip_prefix("function "))
            .or_else(|| stripped.strip_prefix("def "))
            .or_else(|| stripped.strip_prefix("func "))
        {
            parse_identifier_prefix(rest).map(|name| (name, "fn"))
        } else if let Some(rest) = stripped.strip_prefix("struct ") {
            parse_identifier_prefix(rest).map(|name| (name, "struct"))
        } else if let Some(rest) = stripped.strip_prefix("enum ") {
            parse_identifier_prefix(rest).map(|name| (name, "enum"))
        } else if let Some(rest) = stripped.strip_prefix("trait ") {
            parse_identifier_prefix(rest).map(|name| (name, "trait"))
        } else if let Some(rest) = stripped.strip_prefix("interface ") {
            parse_identifier_prefix(rest).map(|name| (name, "interface"))
        } else if let Some(rest) = stripped.strip_prefix("class ") {
            parse_identifier_prefix(rest).map(|name| (name, "class"))
        } else if let Some(rest) = stripped.strip_prefix("type ") {
            parse_identifier_prefix(rest).map(|name| (name, "type"))
        } else {
            None
        };

        if let Some((name, kind)) = candidate {
            symbols.push(CodeSymbol {
                name: name.to_string(),
                kind,
                line: idx + 1,
            });
        }
    }
    symbols
}

/// The one scanned file whose name is `name`, as the scan spells it (relative
/// to the scanned root). None when no file or more than one has that name: a
/// guess between two is how the wrong file gets opened. A truncated scan
/// proves nothing about uniqueness — the second file may be past the cut.
pub(crate) fn unique_scanned_file<'a>(scan: &'a FileScanSnapshot, name: &str) -> Option<&'a Path> {
    if scan.truncated {
        return None;
    }
    let mut matches = scan
        .paths
        .iter()
        .filter(|path| path.file_name().is_some_and(|file| file == name));
    let first = matches.next()?;
    matches.next().is_none().then_some(first.as_path())
}
