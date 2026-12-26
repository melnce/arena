// Rotation-legal deck menu: order, labels, and the legality rule.
// Next rotation needs no code change — only the committed catalogue's `rotation` flags.
import fs from "node:fs";
import path from "node:path";

const GENERIC_ARCHETYPES = new Set(["combo", "tempo", "ramp", "midrange", "aggro"]);

export function titleCase(s) {
  return s
    .split("-")
    .filter(Boolean)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(" ");
}

const S11_LABELS = {
  "s11-sword-enhance": "Enhance Sword",
  "s11-rune-spell": "Spell Rune",
  "s11-haven-elana": "Elana Haven",
  "s11-abyss-vania": "Vania Abyss",
  "s11-dragon-fennie": "Fennie Dragon",
  "s11-portal-puppet-artifact": "Puppet Artifact Portal",
  "s11-forest-tempo": "Tempo Forest",
  "s11-portal-puppet": "Puppet Portal",
  "s11-portal-fusion": "Fusion Portal",
  "s11-portal-cutthroat": "Cutthroat Portal",
  "s11-haven-bunny": "Bunny Haven",
  "s11-forest-alice": "Alice Forest",
  "s11-abyss-midrange": "Midrange Abyss",
  "s11-haven-amulet": "Amulet Haven",
  "s11-forest-combo": "Combo Forest",
  "s11-abyss-snow": "Snow Abyss",
  "s11-dragon-aggro": "Aggro Dragon",
  "s11-forest-evolve": "Evolve Forest",
  "s11-sword-clue": "Clue Sword",
  "s11-sword-pirate": "Pirate Sword",
  "s11-rune-test-subject": "Test Subject Rune",
  "s11-sword-rally": "Rally Sword",
  "s11-rune-earth": "Earth Rune",
  "s11-dragon-discard": "Discard Dragon",
};

/** Visible menu name. S11 lists have no suffix; WGP lists keep " (WGP)". */
export function menuLabel(id) {
  if (S11_LABELS[id]) return S11_LABELS[id];
  const m = /^wgp-([a-z]+)-(.+)$/.exec(id);
  if (!m) return id;
  const classLabel = titleCase(m[1]);
  const arch = m[2];
  const archLabel = titleCase(arch);
  const name = GENERIC_ARCHETYPES.has(arch)
    ? `${classLabel} ${archLabel}`
    : `${archLabel} ${classLabel}`;
  return `${name} (WGP)`;
}

export function loadCatalogCards(catalogPath) {
  const raw = JSON.parse(fs.readFileSync(catalogPath, "utf8"));
  const out = {};
  for (const [id, rec] of Object.entries(raw)) {
    if (!rec || typeof rec !== "object" || id.startsWith("_")) continue;
    if (!rec.id && !rec.card_image_hash && !rec.name) continue;
    out[id] = rec;
  }
  return out;
}

export function loadDeckCounts(filePath) {
  const raw = JSON.parse(fs.readFileSync(filePath, "utf8"));
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const out = {};
  for (const [k, n] of Object.entries(raw)) {
    const count = Number(n);
    if (!Number.isFinite(count) || count <= 0) continue;
    out[k] = count;
  }
  return out;
}

/** True iff every card in the list is Rotation-legal in the committed catalogue. */
export function deckIsRotationLegal(cards, catalog) {
  const ids = Object.keys(cards);
  if (ids.length === 0) return false;
  for (const cid of ids) {
    const rec = catalog[cid];
    if (!rec || typeof rec !== "object") return false;
    if (!rec.rotation) return false;
  }
  return true;
}

export function s11Order(pools) {
  const list = pools && Array.isArray(pools.s11) ? pools.s11 : [];
  return list.map(String);
}

export function wgpOrder(pools) {
  const list = pools && Array.isArray(pools.wgp) ? pools.wgp : [];
  return list.map(String);
}

export function compareMenuOrder(a, b, s11, wgp) {
  const ia = s11.indexOf(a);
  const ib = s11.indexOf(b);
  const aS = ia >= 0;
  const bS = ib >= 0;
  if (aS && bS) return ia - ib;
  if (aS) return -1;
  if (bS) return 1;
  const ja = wgp.indexOf(a);
  const jb = wgp.indexOf(b);
  const aW = ja >= 0;
  const bW = jb >= 0;
  if (aW && bW) return ja - jb;
  if (aW) return -1;
  if (bW) return 1;
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function buildMenuEntries({ decksDir, catalog, pools, sidecarStems }) {
  const skip = sidecarStems ?? new Set();
  const s11 = s11Order(pools);
  const wgp = wgpOrder(pools);
  const files = fs
    .readdirSync(decksDir)
    .filter((f) => f.endsWith(".json"))
    .filter((f) => !skip.has(f.replace(/\.json$/i, "")))
    .sort();
  const legal = [];
  for (const file of files) {
    const id = file.replace(/\.json$/i, "");
    const cards = loadDeckCounts(path.join(decksDir, file));
    if (!cards || !deckIsRotationLegal(cards, catalog)) continue;
    legal.push({
      file,
      id,
      label: menuLabel(id),
      category: "deck",
    });
  }
  legal.sort((a, b) => compareMenuOrder(a.id, b.id, s11, wgp));
  return legal;
}
