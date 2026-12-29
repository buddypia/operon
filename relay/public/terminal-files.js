// Pure helpers for terminal linkification, file-type action menus, and
// chunked remote file assembly in the Operon Remote PWA.

const VALID_FILE_KINDS = new Set([
  "html",
  "video",
  "audio",
  "image",
  "pdf",
  "markdown",
  "code",
  "other",
]);

const HTML_EXTS = new Set(["html", "htm", "xhtml", "mhtml"]);
const VIDEO_EXTS = new Set(["mp4", "mov", "m4v", "webm", "mkv", "avi", "flv", "wmv"]);
const AUDIO_EXTS = new Set(["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "aiff"]);
const IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff", "tif", "heic", "svg"]);
const MARKDOWN_EXTS = new Set(["md", "markdown", "mdx"]);
const CODE_EXTS = new Set([
  "rs", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "py", "rb", "go", "swift", "kt", "kts",
  "java", "c", "cpp", "cc", "cxx", "h", "hpp", "cs", "php", "sh", "bash", "zsh", "fish",
  "sql", "json", "jsonc", "yaml", "yml", "toml", "xml", "xsd", "xsl", "xslt", "css",
  "scss", "less", "txt", "log", "env", "gitignore", "lock", "diff", "patch", "graphql",
  "gql", "proto", "prisma", "rtf", "csv", "tsv", "ini", "cfg", "conf", "vue", "svelte",
  "astro", "lua", "r", "m", "mm", "pl", "pm", "ex", "exs", "erl", "hs", "ml", "mli",
  "zig", "nim", "dart", "scala", "clj", "cljs", "tf", "tfvars", "nix", "cmake",
]);

const FILE_KIND_LABELS = {
  html: "HTML",
  video: "Video",
  audio: "Audio",
  image: "Image",
  pdf: "PDF",
  markdown: "Markdown",
  code: "Code",
  other: "File",
};

export function classifyFileKind(pathOrName, serverKind = null) {
  if (typeof serverKind === "string" && VALID_FILE_KINDS.has(serverKind)) {
    return serverKind;
  }
  const clean = String(pathOrName || "").replace(/^file:\/\//, "");
  const base = clean.split("/").pop() || "";
  const dot = base.lastIndexOf(".");
  if (dot < 0 || dot === base.length - 1) {
    return "other";
  }
  const ext = base.slice(dot + 1).toLowerCase();
  if (HTML_EXTS.has(ext)) return "html";
  if (VIDEO_EXTS.has(ext)) return "video";
  if (AUDIO_EXTS.has(ext)) return "audio";
  if (IMAGE_EXTS.has(ext)) return "image";
  if (ext === "pdf") return "pdf";
  if (MARKDOWN_EXTS.has(ext)) return "markdown";
  if (CODE_EXTS.has(ext)) return "code";
  return "other";
}

export function fileKindLabel(kind) {
  return FILE_KIND_LABELS[kind] || "File";
}

export function actionsForFileKind(kind) {
  switch (kind) {
    case "html":
      return [
        { id: "preview_render", label: "Preview Page", primary: true },
        { id: "preview_source", label: "View Source", primary: false },
        { id: "download", label: "Download", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    case "video":
      return [
        { id: "preview_render", label: "Play Video", primary: true },
        { id: "download", label: "Download", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    case "audio":
      return [
        { id: "preview_render", label: "Play Audio", primary: true },
        { id: "download", label: "Download", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    case "image":
      return [
        { id: "preview_render", label: "View Image", primary: true },
        { id: "download", label: "Download", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    case "pdf":
      return [
        { id: "preview_render", label: "View PDF", primary: true },
        { id: "download", label: "Download PDF", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    case "markdown":
    case "code":
      return [
        { id: "preview_render", label: "View File", primary: true },
        { id: "copy_text", label: "Copy Contents", primary: false },
        { id: "download", label: "Download", primary: false },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
    default:
      return [
        { id: "download", label: "Download", primary: true },
        { id: "copy_path", label: "Copy Path", primary: false },
      ];
  }
}

function isPathChar(ch) {
  const code = ch.charCodeAt(0);
  return (
    (code >= 48 && code <= 57) || // 0-9
    (code >= 65 && code <= 90) || // A-Z
    (code >= 97 && code <= 122) || // a-z
    ch === "_" ||
    ch === "." ||
    ch === "/" ||
    ch === "~" ||
    ch === ":" ||
    ch === "@" ||
    ch === "-"
  );
}

export function looksLikeFilePath(rawPath) {
  const clean = String(rawPath || "").replace(/^file:\/\//, "");
  if (!clean || /[\s\0]/.test(clean)) return false;
  if (clean.includes("@") && !clean.includes("/")) return false;
  const dot = clean.lastIndexOf(".");
  if (dot <= 0 || dot === clean.length - 1) return false;
  const stem = clean.slice(0, dot);
  const ext = clean.slice(dot + 1);
  const name = stem.slice(stem.lastIndexOf("/") + 1);
  if (!name || name === "." || name === "..") return false;
  if (ext.length === 0 || ext.length > 12) return false;
  return /^[A-Za-z0-9]+$/.test(ext) && /[A-Za-z]/.test(ext);
}

export function splitPathAndLine(token) {
  const parts = String(token || "").split(":");
  const path = parts[0];
  if (!looksLikeFilePath(path)) return null;
  let line = null;
  if (parts.length > 1 && /^\d+$/.test(parts[1])) {
    const parsed = Number.parseInt(parts[1], 10);
    if (parsed > 0) line = parsed;
  }
  return { path, line };
}

function trimUrlTrailingPunctuation(raw) {
  let end = raw.length;
  while (end > 0 && ".,;:)]>'\"".includes(raw[end - 1])) {
    end -= 1;
  }
  return raw.slice(0, end);
}

function trimPathTrailingPunctuation(raw) {
  let end = raw.length;
  while (end > 0 && ":.,;".includes(raw[end - 1])) {
    end -= 1;
  }
  return raw.slice(0, end);
}

export function tokenizeTerminalText(text) {
  const input = String(text || "");
  if (!input) return [];

  const tokens = [];
  let textStart = 0;
  let i = 0;
  const len = input.length;
  let prevWasBoundary = true;

  const pushPlainUpTo = (end) => {
    if (end > textStart) {
      tokens.push({ type: "text", raw: input.slice(textStart, end) });
    }
  };

  while (i < len) {
    const ch = input[i];

    // Skip ANSI CSI escape sequences so parameters are never misparsed as paths.
    if (ch === "\u001b" && input[i + 1] === "[") {
      i += 2;
      while (i < len) {
        const code = input.charCodeAt(i);
        i += 1;
        if (code >= 0x40 && code <= 0x7e) break;
      }
      prevWasBoundary = true;
      continue;
    }

    if (!isPathChar(ch)) {
      i += 1;
      prevWasBoundary = true;
      continue;
    }

    const atBoundary = prevWasBoundary;
    if (atBoundary && (ch === "h" || ch === "f")) {
      const rest = input.slice(i);
      const scheme = rest.startsWith("https://")
        ? "https://"
        : rest.startsWith("http://")
          ? "http://"
          : rest.startsWith("file://")
            ? "file://"
            : null;
      if (scheme) {
        let end = i + scheme.length;
        while (end < len && !/\s/.test(input[end]) && input[end] !== "\u001b") {
          end += 1;
        }
        const trimmed = trimUrlTrailingPunctuation(input.slice(i, end));
        if (trimmed.length > scheme.length) {
          if (scheme === "file://") {
            const pathTrimmed = trimPathTrailingPunctuation(trimmed);
            const parsed = splitPathAndLine(pathTrimmed.slice("file://".length));
            if (parsed) {
              pushPlainUpTo(i);
              tokens.push({
                type: "file",
                raw: pathTrimmed,
                path: parsed.path,
                line: parsed.line,
                fileKind: classifyFileKind(parsed.path),
              });
              textStart = i + pathTrimmed.length;
            }
          } else {
            pushPlainUpTo(i);
            tokens.push({
              type: "url",
              raw: trimmed,
              href: trimmed,
            });
            textStart = i + trimmed.length;
          }
        }
        i = end;
        prevWasBoundary = false;
        continue;
      }
    }

    let end = i;
    let sawDot = false;
    while (end < len && isPathChar(input[end])) {
      if (input[end] === ".") sawDot = true;
      end += 1;
    }

    if (sawDot && atBoundary) {
      const trimmed = trimPathTrailingPunctuation(input.slice(i, end));
      const parsed = splitPathAndLine(trimmed);
      if (parsed) {
        pushPlainUpTo(i);
        tokens.push({
          type: "file",
          raw: trimmed,
          path: parsed.path,
          line: parsed.line,
          fileKind: classifyFileKind(parsed.path),
        });
        textStart = i + trimmed.length;
      }
    }

    i = end;
    prevWasBoundary = false;
  }

  pushPlainUpTo(len);
  return tokens;
}

export function decodeBase64(b64) {
  if (!b64) return new Uint8Array(0);
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export class FileChunkAssembler {
  constructor(meta = {}) {
    this.path = meta.path || "";
    this.name = meta.name || meta.path || "";
    this.fileKind = classifyFileKind(this.path, meta.fileKind || null);
    this.mimeType = meta.mimeType || "application/octet-stream";
    this.totalBytes = 0;
    this.receivedBytes = 0;
    this.isText = null;
    this.truncated = false;
    this.done = false;
    this.textChunks = [];
    this.binaryChunks = [];
  }

  pushChunk(chunk) {
    if (typeof chunk.path === "string" && chunk.path) this.path = chunk.path;
    if (typeof chunk.name === "string" && chunk.name) this.name = chunk.name;
    this.fileKind = classifyFileKind(this.path, chunk.file_kind || this.fileKind);
    if (typeof chunk.mime_type === "string" && chunk.mime_type) {
      this.mimeType = chunk.mime_type;
    }
    if (typeof chunk.total_bytes === "number" && Number.isFinite(chunk.total_bytes)) {
      this.totalBytes = chunk.total_bytes;
    }
    this.isText = Boolean(chunk.is_text);
    if (chunk.truncated) this.truncated = true;

    let chunkByteLen = 0;
    if (this.isText) {
      const piece = typeof chunk.text === "string" ? chunk.text : "";
      this.textChunks.push(piece);
      chunkByteLen = new TextEncoder().encode(piece).byteLength;
    } else {
      const bytes = decodeBase64(typeof chunk.data_b64 === "string" ? chunk.data_b64 : "");
      this.binaryChunks.push(bytes);
      chunkByteLen = bytes.byteLength;
    }

    if (typeof chunk.next_offset === "number" && Number.isFinite(chunk.next_offset)) {
      this.receivedBytes = chunk.next_offset;
      this.done = false;
    } else {
      const fallbackEnd = (typeof chunk.offset === "number" ? chunk.offset : 0) + chunkByteLen;
      this.receivedBytes = Math.max(this.totalBytes, fallbackEnd);
      this.done = true;
    }

    const progressRatio =
      this.totalBytes > 0 ? Math.min(1, this.receivedBytes / this.totalBytes) : this.done ? 1 : 0;

    return {
      progressRatio,
      receivedBytes: this.receivedBytes,
      totalBytes: this.totalBytes,
      done: this.done,
    };
  }

  finalize() {
    if (this.isText) {
      const text = this.textChunks.join("");
      const bytes = new TextEncoder().encode(text);
      return {
        path: this.path,
        name: this.name || this.path,
        fileKind: this.fileKind,
        mimeType: this.mimeType,
        isText: true,
        text,
        bytes,
        totalBytes: this.totalBytes,
        truncated: this.truncated,
      };
    }

    let total = 0;
    for (const part of this.binaryChunks) total += part.byteLength;
    const bytes = new Uint8Array(total);
    let offset = 0;
    for (const part of this.binaryChunks) {
      bytes.set(part, offset);
      offset += part.byteLength;
    }
    return {
      path: this.path,
      name: this.name || this.path,
      fileKind: this.fileKind,
      mimeType: this.mimeType,
      isText: false,
      text: null,
      bytes,
      totalBytes: this.totalBytes || total,
      truncated: this.truncated,
    };
  }
}

export function formatBytes(bytes) {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatRemoteFileError(code, message) {
  if (code === "FORBIDDEN_PATH") {
    return message || "Access denied: file is outside the session workspace or is sensitive.";
  }
  if (code === "FILE_TOO_LARGE") {
    return message || "File exceeds the remote preview size limit.";
  }
  if (code === "NOT_FOUND") {
    return message || "File not found in this session's workspace.";
  }
  if (code === "PERMISSION_DENIED") {
    return message || "Permission denied by Mac host.";
  }
  return message || code || "Failed to load remote file.";
}
