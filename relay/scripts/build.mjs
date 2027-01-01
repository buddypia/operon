import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  cleanBuildOutputDir,
  getWorkerBundleDir,
  writeAssets,
  writeRootConfig,
  writeWorkerConfig,
} from "@cloudflare/build-output-utils";
import { SettingsSchema, loadAndParseConfig } from "@cloudflare/config";
import { assertRelayDepsInSync } from "./check-deps.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, "..");

assertRelayDepsInSync(root);

const loaded = await loadAndParseConfig(path.join(root, "cloudflare.config.ts"), {
  isPreview: false,
});

if (!loaded?.config?.worker) {
  throw new Error("cloudflare.config.ts did not define a worker");
}

await cleanBuildOutputDir(root);
await writeRootConfig({
  root,
  settings: SettingsSchema.parse(loaded.config),
  buildContext: { isPreview: false },
  producer: { name: "operon-relay-build", version: "1.0.0" },
});

const bundleDir = getWorkerBundleDir(root);
fs.mkdirSync(bundleDir, { recursive: true });

execFileSync(
  path.join(root, "node_modules/.bin/tsc"),
  [
    "--noEmit",
    "false",
    "--outDir",
    bundleDir,
    "--rootDir",
    path.join(root, "src"),
    "--module",
    "ESNext",
    "--moduleResolution",
    "Bundler",
    "--target",
    "ES2023",
    "--types",
    "@cloudflare/workers-types",
    "--strict",
    "--allowImportingTsExtensions",
    "--rewriteRelativeImportExtensions",
    "--skipLibCheck",
    "--sourceMap",
    "false",
    path.join(root, "src/index.ts"),
    path.join(root, "src/auth.ts"),
    path.join(root, "src/channel_do.ts"),
    path.join(root, "src/webpush.ts"),
  ],
  { stdio: "inherit", cwd: root },
);

const modules = {};
for (const name of fs.readdirSync(bundleDir)) {
  if (name.endsWith(".js")) {
    modules[name] = { type: "esm" };
  }
}

await writeWorkerConfig({
  root,
  config: loaded.config.worker,
  manifest: {
    type: "complete",
    mainModule: "index.js",
    modules,
  },
});

await writeAssets({
  root,
  sourceDirectory: path.join(root, "public"),
});

console.log(`Built Cloudflare Worker + Durable Object + static assets into ${path.join(root, ".cloudflare/output/v1")}`);
