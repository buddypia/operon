import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { assertRelayDepsInSync } from "./check-deps.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const relayRoot = path.resolve(__dirname, "..");
const WORKER_NAME = "operon-remote-relay";
const PBKDF2_ITERATIONS = 100_000;
const MIN_PASSWORD_LENGTH = 12;

function toBase64Url(buf) {
  return buf.toString("base64").replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function hashPasswordPbkdf2(password) {
  const salt = crypto.randomBytes(16);
  const derived = crypto.pbkdf2Sync(password, salt, PBKDF2_ITERATIONS, 32, "sha256");
  return `pbkdf2_sha256$${PBKDF2_ITERATIONS}$${toBase64Url(salt)}$${toBase64Url(derived)}`;
}

async function readHiddenLine(prompt) {
  if (!process.stdin.isTTY || typeof process.stdin.setRawMode !== "function") {
    const chunks = [];
    for await (const chunk of process.stdin) {
      chunks.push(chunk);
    }
    return Buffer.concat(chunks).toString("utf8").replace(/\r?\n$/, "");
  }

  return new Promise((resolve, reject) => {
    process.stdout.write(prompt);
    const stdin = process.stdin;
    const wasRaw = Boolean(stdin.isRaw);
    stdin.setRawMode(true);
    stdin.resume();

    let value = "";
    const onData = (buf) => {
      const text = buf.toString("utf8");
      for (const ch of text) {
        if (ch === "\u0003") {
          cleanup();
          reject(new Error("Cancelled"));
          return;
        }
        if (ch === "\r" || ch === "\n") {
          cleanup();
          process.stdout.write("\n");
          resolve(value);
          return;
        }
        if (ch === "\u007f" || ch === "\b") {
          value = value.slice(0, -1);
          continue;
        }
        value += ch;
      }
    };
    const cleanup = () => {
      stdin.off("data", onData);
      stdin.setRawMode(wasRaw);
      stdin.pause();
    };
    stdin.on("data", onData);
  });
}

function uploadSecretsBulk(secretsMap) {
  assertRelayDepsInSync(relayRoot);
  const baseTmp = process.env.TMPDIR || os.tmpdir();
  const tempDir = fs.mkdtempSync(path.join(baseTmp, "operon-cf-secrets-"));
  const payloadFile = path.join(tempDir, "secrets.json");
  try {
    fs.writeFileSync(payloadFile, JSON.stringify({ secrets: secretsMap }), { mode: 0o600 });
    const cfBin = path.join(relayRoot, "node_modules/.bin/cf");
    execFileSync(
      cfBin,
      ["workers", "secrets", "bulk-edit", "--worker", WORKER_NAME, "--file", payloadFile],
      {
        cwd: relayRoot,
        stdio: "inherit",
        env: { ...process.env, DO_NOT_TRACK: "1" },
      },
    );
  } finally {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
}

async function cmdHashPassword() {
  const pw = await readHiddenLine(
    process.stdin.isTTY ? "Owner password (min 12 chars): " : "",
  );
  if (pw.length < MIN_PASSWORD_LENGTH) {
    console.error(`Error: Password must be at least ${MIN_PASSWORD_LENGTH} characters.`);
    process.exit(1);
  }
  process.stdout.write(`${hashPasswordPbkdf2(pw)}\n`);
}

async function cmdSetPassword() {
  const pw1 = await readHiddenLine("New owner password (min 12 chars, hidden): ");
  if (pw1.length < MIN_PASSWORD_LENGTH) {
    console.error(`Error: Password must be at least ${MIN_PASSWORD_LENGTH} characters.`);
    process.exit(1);
  }
  if (process.stdin.isTTY) {
    const pw2 = await readHiddenLine("Confirm owner password (hidden): ");
    if (pw1 !== pw2) {
      console.error("Error: Passwords do not match.");
      process.exit(1);
    }
  }

  const passwordHash = hashPasswordPbkdf2(pw1);
  const sessionSecret = toBase64Url(crypto.randomBytes(32));

  uploadSecretsBulk({
    SITE_AUTH_PASSWORD_HASH: { type: "secret_text", text: passwordHash },
    SITE_AUTH_SESSION_SECRET: { type: "secret_text", text: sessionSecret },
    SITE_AUTH_LOCKED: null,
  });

  console.log(`Updated owner authentication secrets for ${WORKER_NAME} and unlocked access.`);
}

const subcommand = process.argv[2];
if (subcommand === "hash-password") {
  await cmdHashPassword();
} else if (subcommand === "set-password") {
  await cmdSetPassword();
} else {
  console.error("Usage: node scripts/auth-setup.mjs <hash-password|set-password>");
  process.exit(1);
}
