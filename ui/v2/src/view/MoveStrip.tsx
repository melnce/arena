/** A move in the log and in the review: the card that makes it, and below it what it does. */
import type { MoveLine, Name } from "../model/log.ts";
import { LineArt } from "./art.tsx";

type Words = [done: string, planned: string];

const WORDS: Partial<Record<MoveLine["act"], Words>> = {
  play: ["Played", "Play"],
  attack: ["Attacked", "Attack"],
  evolve: ["Evolved", "Evolve"],
  super: ["Super-evolved", "Super-evolve"],
  engage: ["Engaged", "Engage"],
  fuse: ["Fused", "Fuse"],
  bonus: ["Extra play point", "Extra play point"],
};
const FORMS: Record<string, Words> = {
  enhance: ["Enhanced", "Enhance"],
  accelerate: ["Accelerated", "Accelerate"],
  crystallize: ["Crystallized", "Crystallize"],
};

type Props = {
  line: MoveLine;
  /** It has not been made, the bot would make it. */
  planned?: boolean;
  marked?: boolean;
};

export function MoveStrip({ line: { act, form, who, at }, planned, marked }: Props) {
  const words = ((form && FORMS[form]) || WORDS[act])?.[planned ? 1 : 0];
  return (
    <li class="strip move" data-read={who.card} data-marked={marked || undefined}>
      {who.card && <LineArt card={who.card} />}
      <b>{who.name || words}</b>
      <span class="move-what">
        {who.name && words}
        {at.length > 0 && " → "}
        <Names names={at} />
      </span>
    </li>
  );
}

/** Each of them can be read up. Cards have commas in their names, so there is none between them. */
function Names({ names }: { names: Name[] }) {
  return (
    <>
      {names.map(({ name, card }, i) => (
        <>
          {i > 0 && " and "}
          {card ? (
            <span class="card-name" data-read={card}>
              {name}
            </span>
          ) : (
            name
          )}
        </>
      ))}
    </>
  );
}
