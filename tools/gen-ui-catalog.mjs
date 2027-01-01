#!/usr/bin/env node
// Emit ui/public/catalog-images.json + copy oracle decks into ui/public/decks/.
// Image hashes stay in JSON (not WASM) so a catalog refresh does not rebuild wasm.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildMenuEntries, listName, loadCatalogCards, loadDeckCounts } from "./deck-menu.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "..");
const catalogPath = path.join(repo, "cards/official/catalog.json");
const decksSrc = path.join(repo, "oracle/decks");
const outPublic = path.join(repo, "ui/public");
const outCatalog = path.join(outPublic, "catalog-images.json");
const outDecks = path.join(outPublic, "decks");

const catalog = loadCatalogCards(catalogPath);
const images = {};
for (const [id, rec] of Object.entries(catalog)) {
  images[id] = {
    name: rec.name ?? id,
    cost: rec.cost ?? null,
    class: rec.class ?? null,
    kind: rec.kind ?? null,
    attack: rec.attack ?? null,
    defense: rec.defense ?? null,
    card: rec.card_image_hash ?? "",
    banner: rec.card_banner_image_hash ?? "",
    evoCard: rec.evo_card_image_hash ?? "",
    evoBanner: rec.evo_card_banner_image_hash ?? "",
    related: (rec.related_card_ids ?? []).map(String).filter((other) => other !== id && catalog[other]),
  };
}

fs.mkdirSync(outPublic, { recursive: true });
fs.writeFileSync(outCatalog, JSON.stringify(images));

fs.mkdirSync(outDecks, { recursive: true });
// Sidecars next to decks (`py/meta_decks.py` SIDECAR_STEMS): not playable lists.
const SIDECAR_STEMS = new Set(["POOLS", "meta-pool"]);
const files = fs
  .readdirSync(decksSrc)
  .filter((f) => f.endsWith(".json"))
  .filter((f) => !SIDECAR_STEMS.has(f.replace(/\.json$/i, "")))
  .sort();
for (const file of files) {
  fs.copyFileSync(path.join(decksSrc, file), path.join(outDecks, file));
}

// Past matches were played with lists that have left the menu. Their cards tell what they were called.
const lists = files.map((file) => ({
  name: listName(file.replace(/\.json$/i, "")),
  cards: loadDeckCounts(path.join(decksSrc, file)),
}));
fs.writeFileSync(path.join(outDecks, "lists.json"), JSON.stringify(lists));

const pools = JSON.parse(fs.readFileSync(path.join(decksSrc, "POOLS.json"), "utf8"));
const entries = buildMenuEntries({
  decksDir: decksSrc,
  catalog,
  pools,
  sidecarStems: SIDECAR_STEMS,
});
// docs/guides.md: a file for each archetype that has a guide.
const guides = fs
  .readdirSync(path.join(outPublic, "guides"))
  .filter((f) => f.endsWith(".md"))
  .map((f) => f.replace(/\.md$/, ""));
fs.writeFileSync(
  path.join(outDecks, "manifest.json"),
  JSON.stringify({ entries, guides }, null, 2) + "\n",
);

console.log(
  `catalog-images ${Object.keys(images).length} cards; decks ${files.length}; menu ${entries.length}; guides ${guides.length}`,
);
