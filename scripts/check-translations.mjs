#!/usr/bin/env node
// Every namespace file has the same keys in French and English, and holds
// valid JSON. Node only, no dependency. Exit code 1 on the first mismatch set.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const LOCALES = join(import.meta.dirname, "..", "src", "i18n", "locales");
const LANGUAGES = ["fr", "en"];

/** "a.b.c" for every leaf of a nested object. */
const keys = (value, prefix = "") =>
  Object.entries(value).flatMap(([key, child]) => {
    const path = prefix ? `${prefix}.${key}` : key;
    return child !== null && typeof child === "object"
      ? keys(child, path)
      : [path];
  });

const errors = [];

const found = readdirSync(LOCALES).filter((name) => !name.startsWith("."));
const extra = found.filter((name) => !LANGUAGES.includes(name));
if (extra.length)
  errors.push(
    `unexpected locale folders: ${extra.join(", ")} (only ${LANGUAGES.join(", ")})`,
  );

const namespaces = new Set(
  LANGUAGES.flatMap((lang) =>
    readdirSync(join(LOCALES, lang))
      .filter((f) => f.endsWith(".json"))
      .map((f) => f.slice(0, -5)),
  ),
);

for (const namespace of [...namespaces].sort()) {
  const byLanguage = {};
  for (const lang of LANGUAGES) {
    const file = join(LOCALES, lang, `${namespace}.json`);
    try {
      byLanguage[lang] = new Set(keys(JSON.parse(readFileSync(file, "utf8"))));
    } catch (error) {
      errors.push(
        `${lang}/${namespace}.json: ${error.code === "ENOENT" ? "missing" : error.message}`,
      );
    }
  }
  if (Object.keys(byLanguage).length !== LANGUAGES.length) continue;
  const [first, second] = LANGUAGES;
  for (const [from, to] of [
    [first, second],
    [second, first],
  ]) {
    const absent = [...byLanguage[from]].filter(
      (key) => !byLanguage[to].has(key),
    );
    if (absent.length) {
      errors.push(
        `${to}/${namespace}.json lacks ${absent.length} key(s) present in ${from}:\n  ${absent.join("\n  ")}`,
      );
    }
  }
}

if (errors.length) {
  console.error(`check:translations failed\n${errors.join("\n")}`);
  process.exit(1);
}
console.log(
  `check:translations ok: ${namespaces.size} namespaces, same keys in ${LANGUAGES.join(" and ")}`,
);
