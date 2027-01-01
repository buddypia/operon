import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { checkRelayDeps } from "../scripts/check-deps.mjs";

const relay = path.resolve(import.meta.dirname, "..");

function makeTempRelay(t, { manifest, lock, installedLock, packages = {}, bins = [] }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "operon-relay-deps-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));

  fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify(manifest, null, 2));
  fs.writeFileSync(path.join(dir, "package-lock.json"), JSON.stringify(lock, null, 2));

  if (installedLock !== undefined) {
    const nm = path.join(dir, "node_modules");
    fs.mkdirSync(nm, { recursive: true });
    if (installedLock !== null) {
      fs.writeFileSync(
        path.join(nm, ".package-lock.json"),
        JSON.stringify(installedLock, null, 2),
      );
    }
    for (const [name, pkgJson] of Object.entries(packages)) {
      const pkgDir = path.join(nm, ...name.split("/"));
      fs.mkdirSync(pkgDir, { recursive: true });
      fs.writeFileSync(path.join(pkgDir, "package.json"), JSON.stringify(pkgJson, null, 2));
    }
    if (bins.length > 0) {
      const binDir = path.join(nm, ".bin");
      fs.mkdirSync(binDir, { recursive: true });
      for (const binName of bins) {
        fs.writeFileSync(path.join(binDir, binName), "#!/usr/bin/env node\n", { mode: 0o755 });
      }
    }
  }

  return dir;
}

function baseFixture() {
  return {
    manifest: {
      name: "fixture-relay",
      version: "1.0.0",
      devDependencies: {
        cf: "1.4.0",
      },
    },
    lock: {
      name: "fixture-relay",
      version: "1.0.0",
      lockfileVersion: 3,
      packages: {
        "": {
          name: "fixture-relay",
          version: "1.0.0",
          devDependencies: {
            cf: "1.4.0",
          },
        },
        "node_modules/cf": {
          version: "1.4.0",
          integrity: "sha512-locked-cf-140",
        },
      },
    },
    installedLock: {
      name: "fixture-relay",
      version: "1.0.0",
      lockfileVersion: 3,
      packages: {
        "node_modules/cf": {
          version: "1.4.0",
          integrity: "sha512-locked-cf-140",
        },
      },
    },
    packages: {
      cf: {
        name: "cf",
        version: "1.4.0",
        bin: { cf: "./bin/cf" },
      },
    },
    bins: ["cf"],
  };
}

test("real relay directory passes checkRelayDeps", () => {
  const result = checkRelayDeps(relay);
  assert.equal(result.ok, true, result.issues.join("\n"));
  assert.deepEqual(result.issues, []);
});

test("missing node_modules fails closed", (t) => {
  const fixture = baseFixture();
  fixture.installedLock = undefined;
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /node_modules: missing/);
});

test("missing node_modules/.package-lock.json fails closed", (t) => {
  const fixture = baseFixture();
  fixture.installedLock = null;
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /node_modules\/\.package-lock\.json: missing/);
});

test("stale cf version fails closed and reports installed and locked versions", (t) => {
  const fixture = baseFixture();
  fixture.installedLock.packages["node_modules/cf"].version = "1.1.0";
  fixture.packages.cf.version = "1.1.0";
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  const text = result.issues.join("\n");
  assert.match(text, /cf/);
  assert.match(text, /1\.1\.0/);
  assert.match(text, /1\.4\.0/);
});

test("integrity mismatch fails closed", (t) => {
  const fixture = baseFixture();
  fixture.installedLock.packages["node_modules/cf"].integrity = "sha512-stale-hash";
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /integrity mismatch/);
});

test("unexpected package in node_modules/.package-lock.json fails closed", (t) => {
  const fixture = baseFixture();
  fixture.installedLock.packages["node_modules/stray-pkg"] = {
    version: "0.1.0",
    integrity: "sha512-stray",
  };
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /node_modules\/stray-pkg.*unexpected/);
});

test("missing node_modules/.bin entry fails closed", (t) => {
  const fixture = baseFixture();
  fixture.bins = [];
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /node_modules\/\.bin\/cf: missing/);
});

test("package.json ahead of package-lock.json fails closed", (t) => {
  const fixture = baseFixture();
  fixture.manifest.devDependencies.cf = "1.5.0";
  const dir = makeTempRelay(t, fixture);
  const result = checkRelayDeps(dir);
  assert.equal(result.ok, false);
  assert.match(result.issues.join("\n"), /devDependencies\.cf.*1\.5\.0.*1\.4\.0/);
});

test("optional packages may be omitted, but fail closed if installed at wrong version", (t) => {
  const omitted = baseFixture();
  omitted.lock.packages["node_modules/fsevents"] = {
    version: "2.3.3",
    integrity: "sha512-fsevents",
    optional: true,
  };
  const omittedDir = makeTempRelay(t, omitted);
  const omittedRes = checkRelayDeps(omittedDir);
  assert.equal(omittedRes.ok, true, omittedRes.issues.join("\n"));

  const wrongOptional = baseFixture();
  wrongOptional.lock.packages["node_modules/fsevents"] = {
    version: "2.3.3",
    integrity: "sha512-fsevents",
    optional: true,
  };
  wrongOptional.installedLock.packages["node_modules/fsevents"] = {
    version: "2.3.2",
    integrity: "sha512-fsevents",
  };
  const wrongDir = makeTempRelay(t, wrongOptional);
  const wrongRes = checkRelayDeps(wrongDir);
  assert.equal(wrongRes.ok, false);
  assert.match(wrongRes.issues.join("\n"), /fsevents.*2\.3\.2.*2\.3\.3/);
});

test("build.mjs fails closed on stale cf before creating .cloudflare/output/v1", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "operon-relay-stale-build-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const copy = path.join(root, "relay");
  fs.cpSync(relay, copy, {
    recursive: true,
    filter: (from) => !["node_modules", ".cloudflare"].includes(path.basename(from)),
  });

  const realNm = path.join(relay, "node_modules");
  const copyNm = path.join(copy, "node_modules");
  fs.mkdirSync(copyNm, { recursive: true });
  for (const entry of fs.readdirSync(realNm)) {
    if (entry === "cf" || entry === ".package-lock.json") continue;
    fs.symlinkSync(path.join(realNm, entry), path.join(copyNm, entry));
  }

  const installedLock = JSON.parse(fs.readFileSync(path.join(realNm, ".package-lock.json"), "utf8"));
  installedLock.packages["node_modules/cf"].version = "1.1.0";
  fs.writeFileSync(path.join(copyNm, ".package-lock.json"), JSON.stringify(installedLock, null, 2));

  const staleCfDir = path.join(copyNm, "cf");
  fs.mkdirSync(staleCfDir, { recursive: true });
  fs.writeFileSync(
    path.join(staleCfDir, "package.json"),
    JSON.stringify({ name: "cf", version: "1.1.0", bin: { cf: "./bin/cf" } }, null, 2),
  );

  const proc = spawnSync(process.execPath, [path.join(copy, "scripts/build.mjs")], {
    cwd: copy,
    encoding: "utf8",
  });
  assert.notEqual(proc.status, 0, "build.mjs must fail on stale cf@1.1.0");
  assert.match(`${proc.stdout}${proc.stderr}`, /1\.1\.0/);
  assert.match(`${proc.stdout}${proc.stderr}`, /1\.4\.0/);
  assert.equal(fs.existsSync(path.join(copy, ".cloudflare/output/v1")), false);
});
