import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirnameSafe(fileURLToPath(import.meta.url));
const defaultRelayRoot = path.resolve(__dirname, "..");
const REMEDIATION = "Run: npm ci --ignore-scripts (or npm run deps:sync)";
const MAX_REPORTED_ISSUES = 10;

function dirnameSafe(filePath) {
  return path.dirname(filePath);
}

function readJson(filePath, label, issues) {
  if (!fs.existsSync(filePath)) {
    issues.push(`${label}: missing`);
    return { ok: false, value: null };
  }
  try {
    return { ok: true, value: JSON.parse(fs.readFileSync(filePath, "utf8")) };
  } catch (err) {
    issues.push(`${label}: invalid JSON (${err.message})`);
    return { ok: false, value: null };
  }
}

function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function comparePackageEntry(pkgPath, lockEntry, instEntry, issues) {
  if (lockEntry.version && instEntry.version !== lockEntry.version) {
    issues.push(
      `${pkgPath}: installed ${instEntry.version ?? "unknown"}, locked ${lockEntry.version}`,
    );
  }
  if (lockEntry.integrity && instEntry.integrity !== lockEntry.integrity) {
    issues.push(
      `${pkgPath}: integrity mismatch between node_modules and package-lock.json`,
    );
  }
}

export function checkRelayDeps(relayRoot = defaultRelayRoot) {
  const issues = [];

  const manifestRes = readJson(
    path.join(relayRoot, "package.json"),
    "package.json",
    issues,
  );
  const lockRes = readJson(
    path.join(relayRoot, "package-lock.json"),
    "package-lock.json",
    issues,
  );
  if (!manifestRes.ok || !lockRes.ok) {
    return { ok: false, issues };
  }

  const manifest = manifestRes.value;
  const lock = lockRes.value;

  if (!isPlainObject(manifest)) {
    issues.push("package.json: expected JSON object");
    return { ok: false, issues };
  }
  if (
    !isPlainObject(lock) ||
    Number(lock.lockfileVersion) < 2 ||
    !isPlainObject(lock.packages)
  ) {
    issues.push(
      "package-lock.json: expected lockfileVersion >= 2 with packages object",
    );
    return { ok: false, issues };
  }

  const rootEntry = lock.packages[""];
  if (!isPlainObject(rootEntry)) {
    issues.push('package-lock.json: missing root entry packages[""]');
    return { ok: false, issues };
  }

  for (const section of ["dependencies", "devDependencies"]) {
    const manifestDeps = isPlainObject(manifest[section]) ? manifest[section] : {};
    const lockDeps = isPlainObject(rootEntry[section]) ? rootEntry[section] : {};
    for (const [name, spec] of Object.entries(manifestDeps)) {
      if (lockDeps[name] !== spec) {
        issues.push(
          `${section}.${name}: package.json has ${JSON.stringify(spec)}, package-lock.json has ${JSON.stringify(lockDeps[name] ?? null)}`,
        );
      }
    }
    for (const name of Object.keys(lockDeps)) {
      if (!(name in manifestDeps)) {
        issues.push(
          `${section}.${name}: present in package-lock.json but missing from package.json`,
        );
      }
    }
  }

  const nodeModulesDir = path.join(relayRoot, "node_modules");
  if (!fs.existsSync(nodeModulesDir)) {
    issues.push("node_modules: missing");
    return { ok: false, issues };
  }

  const installedLockRes = readJson(
    path.join(nodeModulesDir, ".package-lock.json"),
    "node_modules/.package-lock.json",
    issues,
  );
  if (!installedLockRes.ok) {
    return { ok: false, issues };
  }
  const installedLock = installedLockRes.value;
  if (!isPlainObject(installedLock) || !isPlainObject(installedLock.packages)) {
    issues.push("node_modules/.package-lock.json: expected packages object");
    return { ok: false, issues };
  }

  for (const [pkgPath, lockEntry] of Object.entries(lock.packages)) {
    if (pkgPath === "" || !isPlainObject(lockEntry)) continue;
    if (lockEntry.inBundle || lockEntry.link) continue;

    const instEntry = installedLock.packages[pkgPath];
    if (!lockEntry.optional) {
      if (!isPlainObject(instEntry)) {
        issues.push(
          `${pkgPath}: missing from node_modules (locked ${lockEntry.version ?? "unknown"})`,
        );
      } else {
        comparePackageEntry(pkgPath, lockEntry, instEntry, issues);
      }
    } else if (isPlainObject(instEntry)) {
      comparePackageEntry(pkgPath, lockEntry, instEntry, issues);
    }
  }

  for (const pkgPath of Object.keys(installedLock.packages)) {
    if (pkgPath === "") continue;
    if (!(pkgPath in lock.packages)) {
      issues.push(
        `${pkgPath}: unexpected package in node_modules (not in package-lock.json)`,
      );
    }
  }

  const directDeps = [
    ...Object.keys(isPlainObject(manifest.dependencies) ? manifest.dependencies : {}),
    ...Object.keys(isPlainObject(manifest.devDependencies) ? manifest.devDependencies : {}),
  ];
  for (const name of directDeps) {
    const lockKey = `node_modules/${name}`;
    const expectedVersion = isPlainObject(lock.packages[lockKey])
      ? lock.packages[lockKey].version
      : undefined;
    const pkgJsonPath = path.join(nodeModulesDir, ...name.split("/"), "package.json");
    if (!fs.existsSync(pkgJsonPath)) {
      issues.push(
        `${lockKey}/package.json: missing (locked ${expectedVersion ?? "unknown"})`,
      );
      continue;
    }
    let pkgJson;
    try {
      pkgJson = JSON.parse(fs.readFileSync(pkgJsonPath, "utf8"));
    } catch (err) {
      issues.push(`${lockKey}/package.json: invalid JSON (${err.message})`);
      continue;
    }
    if (expectedVersion && pkgJson?.version !== expectedVersion) {
      issues.push(
        `${lockKey}: installed ${pkgJson?.version ?? "unknown"}, locked ${expectedVersion}`,
      );
    }
    let binNames = [];
    if (typeof pkgJson?.bin === "string") {
      binNames = [name.includes("/") ? name.split("/")[1] : name];
    } else if (isPlainObject(pkgJson?.bin)) {
      binNames = Object.keys(pkgJson.bin);
    }
    for (const binName of binNames) {
      const binPath = path.join(nodeModulesDir, ".bin", binName);
      if (!fs.existsSync(binPath)) {
        issues.push(`node_modules/.bin/${binName}: missing for ${name}`);
      }
    }
  }

  return { ok: issues.length === 0, issues };
}

export function assertRelayDepsInSync(relayRoot = defaultRelayRoot) {
  const { ok, issues } = checkRelayDeps(relayRoot);
  if (ok) return;

  const shown = issues.slice(0, MAX_REPORTED_ISSUES).map((line) => `  - ${line}`);
  const extra = issues.length - shown.length;
  if (extra > 0) {
    shown.push(`  - ... and ${extra} more`);
  }
  throw new Error(
    `relay/node_modules is out of sync with package-lock.json:\n${shown.join("\n")}\n${REMEDIATION}`,
  );
}

export function syncRelayDeps(relayRoot = defaultRelayRoot) {
  const initial = checkRelayDeps(relayRoot);
  if (initial.ok) {
    return { synced: false, alreadyInSync: true };
  }
  execFileSync("npm", ["ci", "--ignore-scripts", "--no-audit", "--no-fund"], {
    cwd: relayRoot,
    stdio: "inherit",
  });
  assertRelayDepsInSync(relayRoot);
  return { synced: true, alreadyInSync: false };
}

function isMain() {
  if (!process.argv[1]) return false;
  try {
    return (
      fs.realpathSync(process.argv[1]) ===
      fs.realpathSync(fileURLToPath(import.meta.url))
    );
  } catch {
    return false;
  }
}

function parseCliArgs(argv) {
  let sync = false;
  let dir = defaultRelayRoot;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--sync") {
      sync = true;
    } else if (arg === "--dir") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--dir requires a path");
      }
      dir = path.resolve(value);
      i += 1;
    } else {
      throw new Error(`Unknown option: ${arg}`);
    }
  }
  return { sync, dir };
}

if (isMain()) {
  let opts;
  try {
    opts = parseCliArgs(process.argv.slice(2));
  } catch (err) {
    console.error(`check-deps: ${err.message}`);
    console.error("Usage: node scripts/check-deps.mjs [--sync] [--dir <path>]");
    process.exit(2);
  }
  try {
    if (opts.sync) {
      syncRelayDeps(opts.dir);
    } else {
      assertRelayDepsInSync(opts.dir);
    }
  } catch (err) {
    console.error(err.message);
    process.exit(1);
  }
}
