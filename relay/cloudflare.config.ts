import { bindings, defineConfig, exports } from "cf/config";

export default defineConfig({
  worker: {
    name: "operon-remote-relay",
    compatibilityDate: "2026-12-01",
    entrypoint: "./src/index.ts",
    assets: {
      htmlHandling: "auto-trailing-slash",
      notFoundHandling: "single-page-application",
      runWorkerFirst: ["/api/*", "/ws/*"],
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
