import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import worker from "../src/index.ts";
import {
  FileChunkAssembler,
  actionsForFileKind,
  classifyFileKind,
  decodeBase64,
  fileKindLabel,
  formatBytes,
  looksLikeFilePath,
  splitPathAndLine,
  tokenizeTerminalText,
} from "../public/terminal-files.js";
import { errorText, setLanguage } from "../public/i18n.js";

setLanguage("en");

function createMinimalEnv() {
  return {
    SITE_AUTH_ALLOW_OPEN: "true",
    CHANNELS: {
      idFromName(name) {
        return String(name);
      },
      get() {
        return {
          async fetch() {
            return new Response(JSON.stringify({ ok: true }), {
              status: 200,
              headers: { "Content-Type": "application/json" },
            });
          },
        };
      },
    },
    ASSETS: {
      async fetch(req) {
        const pathname = new URL(req.url).pathname;
        if (pathname === "/" || pathname === "/index.html") {
          return new Response("<html></html>", {
            status: 200,
            headers: { "Content-Type": "text/html; charset=utf-8" },
          });
        }
        return new Response("// ok", {
          status: 200,
          headers: { "Content-Type": "application/javascript; charset=utf-8" },
        });
      },
    },
  };
}

test("Relay CSP permits blob: media/image/frame previews while preserving strict script/object/framing protections", async () => {
  const env = createMinimalEnv();
  for (const urlPath of ["/", "/app.js", "/api/health"]) {
    const res = await worker.fetch(new Request(`https://relay.test${urlPath}`), env);
    assert.equal(res.status, 200);
    const csp = res.headers.get("Content-Security-Policy") ?? "";
    const directives = Object.fromEntries(
      csp
        .split(";")
        .map((part) => part.trim())
        .filter(Boolean)
        .map((part) => {
          const idx = part.indexOf(" ");
          return idx === -1 ? [part, ""] : [part.slice(0, idx), part.slice(idx + 1).trim()];
        }),
    );

    assert.equal(directives["default-src"], "'self'");
    assert.equal(directives["connect-src"], "'self' wss://relay.test");
    assert.equal(directives["img-src"], "'self' data: blob:");
    assert.equal(directives["media-src"], "'self' blob:");
    assert.equal(directives["child-src"], "'self' blob:");
    assert.equal(directives["frame-src"], "'self' blob:");
    assert.equal(directives["style-src"], "'self'");
    assert.equal(directives["script-src"], "'self'");
    assert.equal(directives["object-src"], "'none'");
    assert.equal(directives["base-uri"], "'none'");
    assert.equal(directives["frame-ancestors"], "'none'");
    assert.equal(directives["form-action"], "'none'");
    assert.equal(csp.includes("unsafe-inline"), false);
    assert.equal(csp.includes("unsafe-eval"), false);
    assert.equal(csp.includes("*"), false);
  }
});

test("classifyFileKind, fileKindLabel, and actionsForFileKind cover all supported file types", () => {
  assert.equal(classifyFileKind("index.html"), "html");
  assert.equal(classifyFileKind("clip.mp4"), "video");
  assert.equal(classifyFileKind("voice.m4a"), "audio");
  assert.equal(classifyFileKind("shot.webp"), "image");
  assert.equal(classifyFileKind("spec.pdf"), "pdf");
  assert.equal(classifyFileKind("README.md"), "markdown");
  assert.equal(classifyFileKind("src/main.rs"), "code");
  assert.equal(classifyFileKind("src/index.ts"), "code");
  assert.equal(classifyFileKind("src/app.mts"), "code");
  assert.equal(classifyFileKind("archive.zip"), "other");
  assert.equal(classifyFileKind("Makefile", "code"), "code");

  assert.equal(fileKindLabel("html"), "HTML");
  assert.equal(fileKindLabel("video"), "Video");
  assert.equal(fileKindLabel("pdf"), "PDF");

  const htmlActions = actionsForFileKind("html").map((a) => a.id);
  assert.deepEqual(htmlActions, ["preview_render", "preview_source", "download", "copy_path"]);

  const videoActions = actionsForFileKind("video").map((a) => a.id);
  assert.deepEqual(videoActions, ["preview_render", "download", "copy_path"]);

  const codeActions = actionsForFileKind("code").map((a) => a.id);
  assert.deepEqual(codeActions, ["preview_render", "copy_text", "download", "copy_path"]);
});

test("tokenizeTerminalText linkifies paths and URLs accurately without breaking text", () => {
  const sample = [
    'Read("src/remote/bridge.rs:42") and check output.html.',
    "Video: file:///Users/alice/demo.mp4:12",
    "ANSI: \u001b[36mdocs/README.md\u001b[0m:",
    "Link: https://example.com/report.html?x=1.",
    "Skip v1.2.3, 127.0.0.1, alice@example.com, ., ..",
  ].join("\n");

  const tokens = tokenizeTerminalText(sample);
  assert.equal(tokens.map((t) => t.raw).join(""), sample);

  const files = tokens.filter((t) => t.type === "file");
  assert.deepEqual(
    files.map((f) => ({ path: f.path, line: f.line, fileKind: f.fileKind })),
    [
      { path: "src/remote/bridge.rs", line: 42, fileKind: "code" },
      { path: "output.html", line: null, fileKind: "html" },
      { path: "/Users/alice/demo.mp4", line: 12, fileKind: "video" },
      { path: "docs/README.md", line: null, fileKind: "markdown" },
    ],
  );

  const urls = tokens.filter((t) => t.type === "url");
  assert.deepEqual(
    urls.map((u) => u.href),
    ["https://example.com/report.html?x=1"],
  );

  assert.equal(looksLikeFilePath("v1.2.3"), false);
  assert.equal(looksLikeFilePath("alice@example.com"), false);
  assert.equal(looksLikeFilePath("src/app.js"), true);
  assert.deepEqual(splitPathAndLine("src/app.js:99:12"), { path: "src/app.js", line: 99 });
});

test("FileChunkAssembler stitches multi-chunk text and binary payloads", () => {
  const textAsm = new FileChunkAssembler({ path: "notes.md", fileKind: "markdown" });
  const p1 = textAsm.pushChunk({
    path: "notes.md",
    name: "notes.md",
    file_kind: "markdown",
    mime_type: "text/markdown; charset=utf-8",
    total_bytes: 12,
    offset: 0,
    next_offset: 6,
    is_text: true,
    text: "Hello ",
  });
  assert.equal(p1.done, false);
  assert.equal(p1.progressRatio, 0.5);

  const p2 = textAsm.pushChunk({
    path: "notes.md",
    name: "notes.md",
    file_kind: "markdown",
    mime_type: "text/markdown; charset=utf-8",
    total_bytes: 12,
    offset: 6,
    next_offset: null,
    is_text: true,
    text: "World!",
    truncated: true,
  });
  assert.equal(p2.done, true);
  assert.equal(p2.progressRatio, 1);

  const textRes = textAsm.finalize();
  assert.equal(textRes.text, "Hello World!");
  assert.equal(textRes.truncated, true);
  assert.equal(textRes.bytes.byteLength, 12);

  // Multi-chunk binary payload
  const rawBytes = new Uint8Array([0, 1, 2, 3, 250, 251, 252, 255]);
  const b64Part1 = Buffer.from(rawBytes.slice(0, 4)).toString("base64");
  const b64Part2 = Buffer.from(rawBytes.slice(4)).toString("base64");
  assert.deepEqual([...decodeBase64(b64Part1)], [0, 1, 2, 3]);

  const binAsm = new FileChunkAssembler({ path: "clip.mp4" });
  binAsm.pushChunk({
    path: "clip.mp4",
    name: "clip.mp4",
    file_kind: "video",
    mime_type: "video/mp4",
    total_bytes: 8,
    offset: 0,
    next_offset: 4,
    is_text: false,
    data_b64: b64Part1,
  });
  binAsm.pushChunk({
    path: "clip.mp4",
    name: "clip.mp4",
    file_kind: "video",
    mime_type: "video/mp4",
    total_bytes: 8,
    offset: 4,
    next_offset: null,
    is_text: false,
    data_b64: b64Part2,
  });
  const binRes = binAsm.finalize();
  assert.equal(binRes.isText, false);
  assert.equal(binRes.fileKind, "video");
  assert.deepEqual([...binRes.bytes], [...rawBytes]);

  // Empty 0-byte file
  const emptyAsm = new FileChunkAssembler({ path: "empty.txt" });
  const emptyProg = emptyAsm.pushChunk({
    path: "empty.txt",
    name: "empty.txt",
    file_kind: "code",
    mime_type: "text/plain; charset=utf-8",
    total_bytes: 0,
    offset: 0,
    next_offset: null,
    is_text: true,
    text: "",
  });
  assert.equal(emptyProg.done, true);
  assert.equal(emptyProg.progressRatio, 1);
  assert.equal(emptyAsm.finalize().text, "");
});

test("formatBytes and errorText return readable feedback", () => {
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(2048), "2.0 KB");
  assert.equal(formatBytes(3 * 1024 * 1024), "3.0 MB");
  // A known code is said in the page's language; another keeps the host's words.
  assert.match(errorText("FORBIDDEN_PATH", "アクセスできません", "fileFailed"), /outside the session folder/);
  assert.equal(errorText("EXECUTION_FAILED", "Custom failure", "commandRejected"), "Custom failure");
  assert.equal(errorText("EXECUTION_FAILED", "No such file (os error 2)", "fileFailed"), "Could not load the file.");
  assert.equal(errorText(undefined, undefined, "fileFailed"), "Could not load the file.");
  assert.equal(errorText("INVALID_INPUT", "Target is not a regular file", "fileFailed"), "Could not load the file.");
  assert.equal(errorText("INVALID_INPUT", "empty", "commandRejected"), "The input is empty or too long.");
});

test("PWA app.js and index.html uphold safe DOM rendering, iframe sandboxing, and Blob URL cleanup", () => {
  const relayPublicDir = path.resolve(import.meta.dirname, "../public");
  const appJs = fs.readFileSync(path.join(relayPublicDir, "app.js"), "utf8");
  const indexHtml = fs.readFileSync(path.join(relayPublicDir, "index.html"), "utf8");

  assert.equal(appJs.includes("innerHTML"), false, "app.js must never use innerHTML");
  assert.equal(appJs.includes("outerHTML"), false, "app.js must never use outerHTML");
  assert.equal(appJs.includes("insertAdjacentHTML"), false, "app.js must never use insertAdjacentHTML");

  assert.match(appJs, /iframe\.setAttribute\("sandbox",\s*""\)/);
  assert.match(appJs, /iframe\.setAttribute\("sandbox",\s*"allow-same-origin"\)/);
  assert.match(appJs, /iframe\.setAttribute\("referrerpolicy",\s*"no-referrer"\)/);
  assert.match(appJs, /URL\.revokeObjectURL/);
  assert.match(appJs, /list_session_files/);
  assert.match(appJs, /read_remote_file/);

  assert.match(indexHtml, /id="btn-open-files"/);
  assert.match(indexHtml, /id="modal-files"/);
  assert.match(indexHtml, /id="modal-file-preview"/);
});
