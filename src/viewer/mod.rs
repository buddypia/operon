//! Rich file viewer engines, streaming paged text/hex readers, diagram/math
//! renderers, and built-in browser state.

pub(crate) mod archive;
pub(crate) mod browser;
pub(crate) mod latex;
pub(crate) mod media_pdf;
pub(crate) mod mermaid;
pub(crate) mod streaming;
pub(crate) mod structured;
pub(crate) mod svg;

#[allow(unused_imports)]
pub(crate) use archive::{
    inspect_archive, preview_archive_entry, ArchiveDocumentState, ArchiveEntry,
    ArchiveEntryPreview, ArchiveKind,
};
#[allow(unused_imports)]
pub(crate) use browser::{normalize_browser_url, BrowserState, BrowserTab, BrowserTabId};
#[allow(unused_imports)]
pub(crate) use latex::{paint_latex, parse_latex, LatexDocument, LatexNode};
#[allow(unused_imports)]
pub(crate) use media_pdf::{
    open_media_document, open_pdf_document, MediaDocumentState, MediaKind, PdfDocumentState,
    PdfSearchHit,
};
#[allow(unused_imports)]
pub(crate) use mermaid::{
    paint_mermaid, parse_mermaid, MermaidDiagramKind, MermaidDirection, MermaidDocument,
    MermaidEdgeStyle, MermaidNodeShape,
};
#[allow(unused_imports)]
pub(crate) use streaming::{PagedHexSource, PagedLineIndex, PagedRowLine, PagedTextSource};
#[allow(unused_imports)]
pub(crate) use structured::{
    parse_standalone_diff, parse_structured, parse_tabular, StructuredDocument, StructuredError,
    StructuredFormat, StructuredNode, StructuredNodeKind, TabularDocument,
};
#[allow(unused_imports)]
pub(crate) use svg::{
    parse_svg, SvgDocument, SvgDrawItem, SvgPaint, SvgShape, SvgSubpath, SvgTransform,
};

use crate::*;

/// Per-document rich viewer payload attached alongside `OpenDocument`.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) enum RichDocumentState {
    PagedText(Arc<PagedTextSource>),
    BinaryHex(Arc<PagedHexSource>),
    Svg { parsed: Arc<SvgDocument> },
    Html { path: PathBuf, tab_id: Uuid },
    Structured(Arc<StructuredDocument>),
    Tabular(Arc<TabularDocument>),
    DiffDoc(Arc<Vec<DiffFile>>),
    Pdf(Arc<PdfDocumentState>),
    Media(Arc<MediaDocumentState>),
    Archive(Arc<ArchiveDocumentState>),
}
