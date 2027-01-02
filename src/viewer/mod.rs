//! Rich file viewer engines, streaming paged text/hex readers, diagram/math
//! renderers, and built-in browser state.

pub(crate) mod archive;
pub(crate) mod browser;
pub(crate) mod browser_inspector;
pub(crate) mod latex;
pub(crate) mod media_pdf;
pub(crate) mod mermaid;
pub(crate) mod streaming;
pub(crate) mod structured;
pub(crate) mod svg;
pub(crate) mod visual_inspector;

#[allow(unused_imports)]
pub(crate) use archive::{
    inspect_archive, preview_archive_entry, ArchiveDocumentState, ArchiveEntry,
    ArchiveEntryPreview, ArchiveKind,
};
#[allow(unused_imports)]
pub(crate) use browser::{
    browser_state_path, classify_previewable_output_path, extract_urls_from_terminal_output,
    file_url_from_path, is_markdown_output_path, load_browser_state, normalize_browser_url,
    read_markdown_for_browser_hub, resolve_browser_address_input, save_browser_state,
    scan_previewable_output_files, BrowserBookmark, BrowserHubState, BrowserState, BrowserTab,
    BrowserTabId, BrowserVisualState, SavedBrowserState, SavedBrowserTab, ScannedOutputFile,
    SessionOutputItem, SessionOutputKind, SessionOutputKindFilter, VISUAL_SNAPSHOT_TIMEOUT,
};
#[allow(unused_imports)]
pub(crate) use browser_inspector::{
    clear_snapshot_writes, concise_visual_item_label, format_visual_context_for_agent,
    parse_browser_inspector_event, poll_snapshot_writes, queue_snapshot_write,
    BrowserInspectorEvent, VisualAnnotationItem, VisualBoundingBox, VisualComputedStyles,
    VisualFrameworkSource, VisualSelectionMode, VisualTargetPayload, BROWSER_INSPECTOR_JS,
    MAX_VISUAL_CONTEXT_BYTES, MAX_VISUAL_QUEUE_ITEMS,
};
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
#[allow(unused_imports)]
pub(crate) use visual_inspector::{
    android_capture_frame, capture_visual_target_frame, discover_visual_targets,
    extract_flutter_vm_uris_from_text, extract_uiautomator_xml, flutter_capture_frame,
    flutter_select_widget, hit_test_visual_node, ios_simulator_capture_frame, nodes_in_region,
    normalize_ax_nodes_to_frame, normalize_dart_vm_ws_uri, parse_adb_devices,
    parse_android_uiautomator_xml, parse_flutter_screenshot_png, parse_flutter_vm_main_isolate,
    parse_flutter_widget_tree, parse_idb_ui_tree, parse_simctl_booted_devices, resolve_adb_binary,
    save_cropped_rgba_png, visual_node_to_payload, VisualFrameCapture, VisualInspectorState,
    VisualInspectorTab, VisualNode, VisualTargetKind,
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
