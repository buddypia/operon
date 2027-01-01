import { bindings, defineConfig, exports } from "cf/config";

const CUSTOM_DOMAIN_RE =
  /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/i;

const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env;
const customDomain = env?.OPERON_RELAY_CUSTOM_DOMAIN?.trim() ?? "";
if (customDomain && (customDomain.length > 253 || !CUSTOM_DOMAIN_RE.test(customDomain))) {
  throw new Error(
    `Invalid OPERON_RELAY_CUSTOM_DOMAIN "${customDomain}": expected a bare hostname such as relay.example.com`,
  );
}

export default defineConfig({
  worker: {
    name: "operon-remote-relay",
    compatibilityDate: "2026-12-01",
    entrypoint: "./src/index.ts",
    // Keep Preview / Version URLs permanently closed across redeploys.
    previewUrls: false,
    // Keep workers.dev only when no custom domain is configured; when a custom
    // domain is set, explicitly close workers.dev so it cannot re-open on deploy
    // and bypass zone WAF or Access policies.
    ...(customDomain ? { domains: [customDomain], workersDev: false } : { workersDev: true }),
    assets: {
      htmlHandling: "auto-trailing-slash",
      notFoundHandling: "single-page-application",
      runWorkerFirst: true,
    },
    env: {
      ASSETS: bindings.assets(),
      CHANNELS: bindings.durableObject({
        worker: "operon-remote-relay",
        exportName: "ChannelRelay",
      }),
    },
    exports: {
      ChannelRelay: exports.durableObject({
        storage: "sqlite",
      }),
    },
  },
});
