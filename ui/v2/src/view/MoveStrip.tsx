/** A move in the log and in the review: the card that makes it, and below it what it does. */
import { moveWords, type BurnLine, type MoveLine, type Name } from "../model/log.ts";
import { LineArt } from "./art.tsx";
import { Icon } from "./glyphs.tsx";

type Props = {
  line: MoveLine;
  /** It has not been made, the bot would make it. */
  planned?: boolean;
  marked?: boolean;
  /** Luck decided what it did. */
  luck?: boolean;
  /** It came after that, and is not what this is about. */
  later?: boolean;
  /** It is being shown on the table. */
  now?: boolean;
};

export function MoveStrip({ line, planned, marked, luck, later, now }: Props) {
  const { who, at } = line;
  const words = moveWords(line, planned);
  return (
    <li
      class="strip move"
      data-read={who.card}
      data-marked={marked || undefined}
      data-later={later || undefined}
      aria-current={now ? "step" : undefined}
    >
      {who.card && <LineArt card={who.card} />}
      {luck && (
        <span class="move-luck" role="img" aria-label="Luck">
          <Icon name="dice" />
        </span>
      )}
      <b>{who.name || words}</b>
      <span class="move-what">
        {who.name && words}
        {at.length > 0 && " → "}
        <Names names={at} />
      </span>
    </li>
  );
}

/** Not a move, but what one did: the hand of `owner` was full. */
export function BurnStrip({ line: { who }, owner }: { line: BurnLine; owner: string }) {
  return (
    <li class="strip burned" data-read={who.card}>
      {who.card && <LineArt card={who.card} />}
      <b>{who.name}</b>
      <span class="move-what">Burned, {owner === "You" ? "your" : `${owner}’s`} hand was full</span>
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
