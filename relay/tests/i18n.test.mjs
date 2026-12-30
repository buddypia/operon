import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { LANGUAGES, STRINGS, pickLanguage } from "../public/i18n.js";

const publicDir = path.resolve(import.meta.dirname, "../public");
const read = (name) => fs.readFileSync(path.join(publicDir, name), "utf8");
const placeholders = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join();

test("every message has all three languages with the same placeholders", () => {
  for (const [id, words] of Object.entries(STRINGS)) {
    assert.equal(words.length, LANGUAGES.length, id);
    for (const text of words) {
      assert.ok(text, id);
      assert.equal(placeholders(text), placeholders(words[0]), id);
    }
  }
});

test("the first language the page speaks wins, else Japanese", () => {
  assert.equal(pickLanguage(["fr-FR", "ko-KR", "en"]), "ko");
  assert.equal(pickLanguage(["en-US"]), "en");
  assert.equal(pickLanguage(["de"]), "ja");
  assert.equal(pickLanguage(undefined), "ja");
});

test("every message the page's markup and scripts name exists", () => {
  const named = [
    ...read("index.html").matchAll(/data-i18n(?:-placeholder|-label)?="(\w+)"/g),
    ...["app.js", "login.js", "terminal-files.js"].flatMap((file) => [...read(file).matchAll(/\bt\("(\w+)"/g)]),
  ].map((match) => match[1]);
  assert.ok(named.length > 50);
  assert.deepEqual(
    named.filter((id) => !(id in STRINGS)),
    [],
  );
});

test("the service worker caches every file the page imports or shows", () => {
  const worker = read("sw.js");
  for (const file of fs.readdirSync(publicDir)) {
    if (["index.html", "sw.js", "login.js"].includes(file)) continue;
    assert.ok(worker.includes(`"/${file}"`), file);
  }
});
