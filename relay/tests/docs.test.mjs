// A command in a document is one a person pastes. The relay's README told them
// to run `cf workers secrets update <worker> --secret NAME`, which cf refuses,
// and nothing here ever ran it. So the locked cf judges each command itself, as
// a dry run with no account to reach.
import test from "node:test";
import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const relay = path.resolve(import.meta.dirname, "..");
const repo = path.resolve(relay, "..");
const manifest = JSON.parse(fs.readFileSync(path.join(relay, "package.json"), "utf8"));

const documents = [
  ...["", "docs"].flatMap((dir) =>
    fs
      .readdirSync(path.join(repo, dir))
      .filter((name) => name.endsWith(".md") && name !== "CHANGELOG.md")
      .map((name) => path.join(dir, name)),
  ),
  "ios/README.md",
  "relay/README.md",
];

/** The shell lines of a document: fenced ones without comments, and code spans. */
function shellLines(markdown) {
  const lines = [];
  let fenced = false;
  for (const line of markdown.split("\n")) {
    if (/^\s*```/.test(line)) {
      fenced = !fenced;
    } else if (fenced) {
      lines.push(line.replace(/(^|\s)#.*$/, ""));
    } else {
      lines.push(...[...line.matchAll(/`([^`]+)`/g)].map((span) => span[1]));
    }
  }
  return lines;
}

const steps = (line) => line.split("&&").map((step) => step.trim());

/** The arguments after `cf`, or null when the step runs something else. */
function cfArguments(step) {
  const match = /^(?:\w+=\S+\s+)*(?:npx\s+)?cf\s+(.+)$/.exec(step);
  return match && match[1].trim().split(/\s+/);
}

/** A copy of the relay, so that its build never replaces one being deployed. */
function relayCopy(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "operon-relay-docs-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const copy = path.join(root, "relay");
  fs.cpSync(relay, copy, {
    recursive: true,
    filter: (from) => !["node_modules", ".cloudflare"].includes(path.basename(from)),
  });
  fs.symlinkSync(path.join(relay, "node_modules"), path.join(copy, "node_modules"));
  fs.writeFileSync(
    path.join(copy, "placeholder-secrets.json"),
    JSON.stringify({ secrets: { PLACEHOLDER: { type: "secret_text", text: "placeholder" } } }),
  );
  return copy;
}

/** What cf says against a command, or null when it takes it. */
function refusal(copy, args) {
  const normalized =
    args.at(-1) === "--file"
      ? [...args, path.join(copy, "placeholder-secrets.json")]
      : args;
  const dry = normalized.includes("--dry-run") ? normalized : [...normalized, "--dry-run"];
  // No token and an empty home: nothing here can reach an account.
  const env = { PATH: process.env.PATH, HOME: path.dirname(copy), DO_NOT_TRACK: "1", CI: "1" };
  return new Promise((resolve) => {
    const child = execFile(
      process.execPath,
      [path.join(copy, "node_modules/cf", "bin/cf"), ...dry],
      { cwd: copy, env, timeout: 60_000 },
      (error, stdout, stderr) => resolve(error ? `${stdout}${stderr}`.trim() || error.message : null),
    );
    // cf asks a person for a secret it was not given, and reads a pipe otherwise.
    child.stdin.on("error", () => {});
    child.stdin.end("placeholder");
  });
}

test("cf accepts every cf command the documents and scripts give", async (t) => {
  const commands = new Map();
  const collect = (where, line) => {
    for (const args of steps(line).map(cfArguments).filter(Boolean)) {
      const command = args.join(" ");
      commands.set(command, { args, where: [...(commands.get(command)?.where ?? []), where] });
    }
  };
  for (const file of documents) {
    for (const line of shellLines(fs.readFileSync(path.join(repo, file), "utf8"))) {
      collect(file, line);
    }
  }
  for (const [name, script] of Object.entries(manifest.scripts)) {
    collect(`relay/package.json ${name}`, script);
  }
  for (const known of ["login", "dev", "deploy --prebuilt", "workers secrets update"]) {
    assert.ok(
      [...commands.keys()].some((command) => command.startsWith(known)),
      `no document gives \`cf ${known}\`: are the commands still being found?`,
    );
  }

  const copy = relayCopy(t);
  execFileSync(process.execPath, [path.join(copy, "scripts/build.mjs")], { cwd: copy });
  const refused = await Promise.all(
    [...commands].map(async ([command, { args, where }]) => {
      const why = await refusal(copy, args);
      return why && `cf ${command}\n  in ${where.join(", ")}\n${why}`;
    }),
  );
  assert.deepEqual(refused.filter(Boolean), []);

  assert.match(
    (await refusal(copy, ["workers", "secrets", "update", "operon-remote-relay", "--secret", "X"])) ?? "",
    /Unknown argument: secret/,
    "a dry run no longer refuses an argument cf does not have",
  );
});

test("every npm script the documents name for the relay exists", () => {
  const missing = [];
  let named = 0;
  for (const file of documents) {
    for (const line of shellLines(fs.readFileSync(path.join(repo, file), "utf8"))) {
      if (file !== "relay/README.md" && !line.includes("cd relay")) continue;
      for (const step of steps(line)) {
        const script = /^npm run (\S+)/.exec(step)?.[1];
        if (!script) continue;
        named += 1;
        if (!(script in manifest.scripts)) missing.push(`${file}: npm run ${script}`);
      }
    }
  }
  assert.ok(named > 0);
  assert.deepEqual(missing, []);
});
