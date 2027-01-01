import test from "node:test";
import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { getWorkerConfigPath } from "@cloudflare/build-output-utils";

const relay = path.resolve(import.meta.dirname, "..");

function loadWorkerConfigWithEnv(extraEnv = {}) {
  const script = `
    import { loadAndParseConfig } from "@cloudflare/config";
    const loaded = await loadAndParseConfig(${JSON.stringify(path.join(relay, "cloudflare.config.ts"))}, {
      isPreview: false,
    });
    console.log(JSON.stringify(loaded.config.worker));
  `;
  const stdout = execFileSync(process.execPath, ["--input-type=module", "-e", script], {
    cwd: relay,
    env: {
      PATH: process.env.PATH,
      ...extraEnv,
    },
    encoding: "utf8",
  });
  return JSON.parse(stdout);
}

function relayCopy(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "operon-relay-config-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const copy = path.join(root, "relay");
  fs.cpSync(relay, copy, {
    recursive: true,
    filter: (from) => !["node_modules", ".cloudflare"].includes(path.basename(from)),
  });
  fs.symlinkSync(path.join(relay, "node_modules"), path.join(copy, "node_modules"));
  return copy;
}

function runDryRunDeploy(copy, extraEnv = {}) {
  const env = {
    PATH: process.env.PATH,
    HOME: path.dirname(copy),
    DO_NOT_TRACK: "1",
    CI: "1",
    ...extraEnv,
  };
  return new Promise((resolve, reject) => {
    execFile(
      process.execPath,
      [path.join(copy, "node_modules/cf", "bin/cf"), "deploy", "--dry-run", "--prebuilt"],
      { cwd: copy, env, timeout: 60_000 },
      (error, stdout, stderr) => {
        if (error) {
          reject(new Error(`${stdout}${stderr}`.trim() || error.message));
        } else {
          resolve({ stdout, stderr });
        }
      },
    );
  });
}

test("default config disables previewUrls and keeps workersDev enabled", () => {
  const worker = loadWorkerConfigWithEnv();
  assert.equal(worker.previewUrls, false);
  assert.equal(worker.workersDev, true);
  assert.equal(worker.domains, undefined);
});

test("custom domain config binds domain and explicitly disables workersDev and previewUrls", () => {
  const worker = loadWorkerConfigWithEnv({
    OPERON_RELAY_CUSTOM_DOMAIN: "  relay.example.com  ",
  });
  assert.equal(worker.previewUrls, false);
  assert.equal(worker.workersDev, false);
  assert.deepEqual(worker.domains, ["relay.example.com"]);
});

test("invalid OPERON_RELAY_CUSTOM_DOMAIN values fail closed", () => {
  for (const invalid of [
    "https://relay.example.com",
    "relay.example.com/ws",
    "relay.example.com:443",
    "invalid host",
    "localhost",
    "-bad.example.com",
    `${"a".repeat(250)}.example.com`,
  ]) {
    assert.throws(
      () => loadWorkerConfigWithEnv({ OPERON_RELAY_CUSTOM_DOMAIN: invalid }),
      /OPERON_RELAY_CUSTOM_DOMAIN/,
      `expected rejection for ${invalid}`,
    );
  }
});

test("build output and cf deploy --dry-run preserve previewUrls and workersDev settings", async (t) => {
  for (const scenario of [
    {
      name: "default workers.dev",
      env: {},
      expectedPreviewUrls: false,
      expectedWorkersDev: true,
      expectedDomains: undefined,
    },
    {
      name: "custom domain",
      env: { OPERON_RELAY_CUSTOM_DOMAIN: "relay.example.com" },
      expectedPreviewUrls: false,
      expectedWorkersDev: false,
      expectedDomains: ["relay.example.com"],
    },
  ]) {
    await t.test(scenario.name, async (st) => {
      const copy = relayCopy(st);
      execFileSync(process.execPath, [path.join(copy, "scripts/build.mjs")], {
        cwd: copy,
        env: { PATH: process.env.PATH, ...scenario.env },
      });
      const built = JSON.parse(fs.readFileSync(getWorkerConfigPath(copy), "utf8"));
      assert.equal(built.previewUrls, scenario.expectedPreviewUrls);
      assert.equal(built.workersDev, scenario.expectedWorkersDev);
      assert.deepEqual(built.domains, scenario.expectedDomains);
      await runDryRunDeploy(copy, scenario.env);
    });
  }
});
