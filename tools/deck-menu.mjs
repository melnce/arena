// Rotation-legal deck menu: order, labels, and the legality rule.
// Next rotation needs no code change — only the committed catalogue's `rotation` flags.
import fs from "node:fs";
import path from "node:path";

const GENERIC_ARCHETYPES = new Set(["combo", "tempo", "ramp", "midrange", "aggro"]);

/** Pool `s11` / `s11bot` list id → newer menu list (pool `s11new`). Old files stay for tests and history. */
export const S11_NEWER = {
  "s11-dragon-fennie": "s11-dragon-fennie-1229",
  "s11bot-haven-verdilia": "s11bot-haven-verdilia-0102",
  "s11bot-haven-verdilia-1230": "s11bot-haven-verdilia-0102",
  "s11bot-sword-midrange": "s11bot-sword-midrange-1230",
  "s11bot-portal-puppet-artifact": "s11bot-portal-puppet-artifact-0102",
  "s11bot-forest-tempo": "s11bot-forest-tempo-0102",
  "s11bot-haven-bunny": "s11bot-haven-bunny-0102",
};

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
  "s11-abyss-vania": "Aggro Vania Abyss",
  "s11-dragon-fennie": "Fennie Dragon",
  "s11-dragon-fennie-1229": "Fennie Dragon",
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

const S11BOT_LABELS = {
  "s11bot-portal-puppet-artifact": "Puppet Artifact Portal (bot)",
  "s11bot-portal-puppet-artifact-0102": "Puppet Artifact Portal (bot)",
  "s11bot-abyss-midrange": "Midrange Abyss (bot)",
  "s11bot-portal-extinction": "Extinction Puppet Portal (bot)",
  "s11bot-abyss-vania": "Vania Abyss (bot)",
  "s11bot-abyss-vania-0102": "Vania Abyss (bot, new)",
  "s11bot-abyss-vania-aggro": "Aggro Vania Abyss (bot)",
  "s11bot-forest-tempo": "Tempo Forest (bot)",
  "s11bot-forest-tempo-0102": "Tempo Forest (bot)",
  "s11bot-haven-bunny": "Bunny Haven (bot)",
  "s11bot-haven-bunny-0102": "Bunny Haven (bot)",
  "s11bot-sword-midrange": "Midrange Sword (bot)",
  "s11bot-sword-midrange-1230": "Midrange Sword (bot)",
  "s11bot-haven-verdilia": "Verdilia Haven (bot)",
  "s11bot-haven-verdilia-1230": "Verdilia Haven (bot)",
  "s11bot-haven-verdilia-0102": "Verdilia Haven (bot)",
  "s11bot-sword-clue": "Clue Sword (bot)",
  "s11bot-rune-test-subject": "Test Subject Rune (bot)",
  "s11bot-dragon-aggro": "Aggro Dragon (bot)",
  "s11bot-rune-spell": "Spell Rune (bot)",
};

/** Visible menu name. S11 lists have no suffix; bot and WGP lists keep their suffix. */
export function menuLabel(id) {
  if (S11_LABELS[id]) return S11_LABELS[id];
  if (S11BOT_LABELS[id]) return S11BOT_LABELS[id];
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

/** What the match history calls a list, for every list there is: the class last, as in the menu. */
export function listName(id) {
  const label = menuLabel(id);
  if (label !== id && !id.startsWith("wgp-")) return label;
  const m = /^[a-z0-9]+-(forest|sword|rune|dragon|abyss|haven|portal)-(.+)$/.exec(id);
  if (!m) return titleCase(id);
  return `${m[2] === "af" ? "Artifact" : titleCase(m[2])} ${titleCase(m[1])}`;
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
  return list.map((id) => S11_NEWER[id] ?? String(id));
}

export function s11botOrder(pools) {
  const list = pools && Array.isArray(pools.s11bot) ? pools.s11bot : [];
  return list.map((id) => S11_NEWER[id] ?? String(id));
}

export function wgpOrder(pools) {
  const list = pools && Array.isArray(pools.wgp) ? pools.wgp : [];
  return list.map(String);
}

export function compareMenuOrder(a, b, s11, s11bot, wgp) {
  for (const tier of [s11, s11bot, wgp]) {
    const ia = tier.indexOf(a);
    const ib = tier.indexOf(b);
    const aIn = ia >= 0;
    const bIn = ib >= 0;
    if (aIn && bIn) return ia - ib;
    if (aIn) return -1;
    if (bIn) return 1;
  }
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function buildMenuEntries({ decksDir, catalog, pools, sidecarStems }) {
  const skip = sidecarStems ?? new Set();
  const s11 = s11Order(pools);
  const s11bot = s11botOrder(pools);
  const wgp = wgpOrder(pools);
  const files = fs
    .readdirSync(decksDir)
    .filter((f) => f.endsWith(".json"))
    .filter((f) => !skip.has(f.replace(/\.json$/i, "")))
    .sort();
  const legal = [];
  const menuIds = new Set();
  for (const file of files) {
    const id = file.replace(/\.json$/i, "");
    const cards = loadDeckCounts(path.join(decksDir, file));
    if (!cards || !deckIsRotationLegal(cards, catalog)) continue;
    menuIds.add(id);
    legal.push({
      file,
      id,
      label: menuLabel(id),
      category: "deck",
    });
  }
  const superseded = new Set(
    Object.entries(S11_NEWER)
      .filter(([oldId, newId]) => menuIds.has(newId))
      .map(([oldId]) => oldId),
  );
  const menu = legal.filter((e) => !superseded.has(e.id));
  menu.sort((a, b) => compareMenuOrder(a.id, b.id, s11, s11bot, wgp));
  return menu;
}
