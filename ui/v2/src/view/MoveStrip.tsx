/** A move in the log and in the review: the card that makes it, and below it what it does. */
import { moveWords, type MoveLine, type Name } from "../model/log.ts";
import { LineArt } from "./art.tsx";

type Props = {
  line: MoveLine;
  /** It has not been made, the bot would make it. */
  planned?: boolean;
  marked?: boolean;
};

export function MoveStrip({ line, planned, marked }: Props) {
  const { who, at } = line;
  const words = moveWords(line, planned);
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
