/** The rules that keep the client easy to redesign. See docs/ui-v2.md. */
import { expect, test } from "@playwright/test";
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SRC = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../v2/src");
const files = (readdirSync(SRC, { recursive: true }) as string[])
  .map((f) => f.replaceAll("\\", "/"))
  .filter((f) => /\.(ts|tsx|css)$/.test(f))
  .map((name) => ({ name, text: readFileSync(path.join(SRC, name), "utf8") }));
const code = files.filter((f) => !f.name.endsWith(".css"));
const css = files.filter((f) => f.name.endsWith(".css"));
const withoutComments = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|\s)\/\/.*$/gm, "$1");

/** What it shares with the old client: engine session, rules texts, bots, records. None of it draws the old one. */
const SHARED = [
  "base", "bench", "bot-client", "captures", "catalog", "crest-icon", "engine", "images", "info", "legal",
  "max-turn-guard", "patches", "policy-labels", "review-driver", "review-session", "review-spec", "review-values", "session",
  "share", "sound", "tooltip", "types",
];

test("the client takes nothing from the old one's view", () => {
  const foreign = code.flatMap(({ name, text }) =>
    [...text.matchAll(/from "(?:\.\.\/)+src\/([^"]+)\.ts"/g)].map((m) => m[1]!).filter((m) => !SHARED.includes(m)).map((m) => `${name}: ${m}`),
  );
  expect(foreign).toEqual([]);
});

test("the model knows nothing about the page", () => {
  const touching = code
    .filter((f) => f.name.startsWith("model/"))
    .filter((f) => /\b(document|window|localStorage)\b|from "preact|from "\.\.\/(view|input|app\/match)/.test(withoutComments(f.text)))
    .map((f) => f.name);
  expect(touching).toEqual([]);
});

test("components are found by data-ref and class, never by id", () => {
  const byId = code
    .filter((f) => f.name !== "main.tsx")
    .filter((f) => /getElementById|querySelector(All)?\(\s*["'`]#/.test(f.text))
    .map((f) => f.name);
  expect(byId).toEqual([]);
});

test("styles: no !important, no ids, and every class is defined in one file", () => {
  const homes = new Map<string, Set<string>>();
  for (const { name, text } of css) {
    const rules = withoutComments(text);
    expect(rules.includes("!important"), `${name}: !important`).toBe(false);
    const selectors = [...rules.matchAll(/([^{};]+)\{/g)].map((m) => m[1]!.trim()).filter((s) => !s.startsWith("@"));
    expect(selectors.filter((s) => /#[a-z]/i.test(s)), `${name}: id selector`).toEqual([]);
    // Small screens may adjust anything, and any file may adjust a class inside its own component.
    if (name === "styles/responsive.css") continue;
    for (const selector of selectors.flatMap((s) => s.split(","))) {
      const alone = selector.trim().match(/^\.([\w-]+)$/)?.[1];
      if (alone) homes.set(alone, (homes.get(alone) ?? new Set()).add(name));
    }
  }
  expect([...homes].filter(([, at]) => at.size > 1).map(([cls, at]) => `${cls}: ${[...at].join(", ")}`)).toEqual([]);
});
