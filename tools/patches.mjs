/** The patches of the game (cards/official/patches.json), and whether the newest is the one the card list is from. */
import { createHash } from "node:crypto";

/** What the cards cost and do and where they may be played, as one word. Every patch changes it, a new picture does not. */
export function printOf(catalog) {
  const facts = Object.values(catalog)
    .filter(({ id }) => id)
    .map(({ id, cost, attack, defense, text, rotation }) => [id, cost, attack, defense, text, rotation])
    .sort(([a], [b]) => (a < b ? -1 : 1));
  return createHash("sha1").update(JSON.stringify(facts)).digest("hex").slice(0, 12);
}

/** `log`: docs/patches.md, or null where it is not at hand. */
export function patchErrors(patches, catalog, log) {
  const errors = [];
  const days = patches.map(({ day }) => day);
  const wrong = days.filter((day, i) => !/^\d{4}-\d\d-\d\d$/.test(day) || (i > 0 && day >= days[i - 1]));
  if (days.length === 0 || wrong.length > 0) errors.push(`the days must be YYYY-MM-DD, the latest first (${wrong})`);
  for (const { day, set, name } of patches) if (!set !== !name) errors.push(`${day}: a card set has a number and a name`);
  const print = printOf(catalog);
  if (patches[0]?.catalog !== print) {
    errors.push(
      `catalog.json is not from the newest patch in here. A new patch: add it on top, with "catalog": "${print}" ` +
        `(docs/patches.md, "Procedure for the next patch"). Only a repair of the list: put "${print}" into the newest one`,
    );
  }
  const told = log?.match(/^## \d{4}-\d\d-\d\d/gm)?.map((line) => line.slice(3));
  if (told && String(told) !== String(days)) errors.push(`docs/patches.md tells of ${told.join(", ")}, this file of ${days.join(", ")}`);
  return errors;
}
