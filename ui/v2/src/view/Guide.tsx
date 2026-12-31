/** The guide to a deck: what to keep, how it wins, and what is different against one other deck. */
import { useEffect } from "preact/hooks";
import { lookupText } from "../../../src/catalog.ts";
import type { Deck } from "../app/decks.ts";
import { guided } from "../app/guides.ts";
import { useStore } from "../lib/store.ts";
import {
  atLeader,
  clockOf,
  END_TURNS,
  evolvedMost,
  hurtsMost,
  movedTo,
  openingHand,
  pace,
  type Numbers,
  type Pair,
  type Passage,
  type Rated,
} from "../model/guide.ts";
import { archetypeOf, winRate } from "../model/matchups.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import { WinRate } from "./Matchups.tsx";

/** The match it is read for. `foe`: the archetype on the other side, if it is about one. */
export type Versus = { foe: string | null; first: boolean };

/** "Going first against Tempo Forest" */
export function VersusChoice({ foe, first, onChange }: Versus & { onChange(versus: Versus): void }) {
  const all = guided();
  const crafts = [...new Set(all.map(({ craft }) => craft))].sort();
  return (
    <div class="versus">
      <span>Going</span>
      <div class="segmented segmented--small" role="radiogroup" aria-label="Turn order">
        {[true, false].map((seat) => (
          <button key={`${seat}`} type="button" role="radio" aria-checked={first === seat} onClick={() => onChange({ foe, first: seat })}>
            {seat ? "first" : "second"}
          </button>
        ))}
      </div>
      <label>
        <span>against</span>
        <select value={foe ?? ""} onChange={(e) => onChange({ foe: e.currentTarget.value || null, first })}>
          <option value="">any deck</option>
          {crafts.map((craft) => (
            <optgroup key={craft} label={craft.charAt(0).toUpperCase() + craft.slice(1)}>
              {all
                .filter((one) => one.craft === craft)
                .map(({ name }) => (
                  <option key={name}>{name}</option>
                ))}
            </optgroup>
          ))}
        </select>
      </label>
    </div>
  );
}

export function GuideView({ deck, foe, first, onPractise }: Versus & { deck: Deck; onPractise(): void }) {
  const { guides, matchups } = useApp();
  const name = archetypeOf(deck.name);
  const { pages, numbers } = useStore(guides.state, (s) => s);
  const table = useStore(matchups.state, (s) => s.table);
  useEffect(() => void guides.load(name), [name]);
  useEffect(() => {
    if (!foe) return;
    void guides.load(foe);
    void matchups.refresh();
  }, [foe]);
  const page = pages[name];
  if (!page) {
    return (
      <div class="guide guide--none">
        <p>{page === null ? "The guide could not be loaded." : "Loading the guide…"}</p>
        {page === null && (
          <button type="button" class="button" onClick={() => void guides.load(name)}>
            Try again
          </button>
        )}
      </div>
    );
  }
  const { about, parts } = page;
  const hand = numbers && openingHand(numbers, deck, first, foe);
  const win = foe && table ? winRate(table, name, foe) : null;
  const beatIt = foe !== name && (
    <section class="guide-against">
      <h3>Playing against it</h3>
      <HowToBeat name={name} by={null} />
    </section>
  );
  return (
    <div class="guide" data-reads-aside>
      <div class="guide-column">
        <section>
          <h3>
            Opening hand
            {hand && <small>In how many of 100 hands the bot keeps a card</small>}
          </h3>
          {hand && (
            <div class="guide-hand">
              {GROUPS.map(([group, title]) => (
                <Cards key={group} title={title} cards={hand[group]} show={String} />
              ))}
              <Pairs title="Better together" pairs={hand.together} between="+" />
              <Pairs title="One of the two is enough" pairs={hand.apart} between="or" />
            </div>
          )}
          <p class="guide-practice">
            What counts is how the four go together.
            <button type="button" class="button" onClick={onPractise}>
              Practise with the bot
            </button>
          </p>
          {foe && <h4 class="guide-usual">Against most decks</h4>}
          <Words of={parts["Opening hand"]} />
        </section>
        {!foe && beatIt}
        {foe && (
          <section>
            <h3>
              {foe === name ? "Against the same deck" : `Against ${foe}`}
              {win != null && <WinRate win={win} unit=" %" />}
            </h3>
            {numbers && foe !== name && <Pace numbers={numbers} name={name} foe={foe} win={win} />}
            <Words of={parts[`Against ${foe}`]} />
            <HowToBeat name={foe} by={name} />
          </section>
        )}
      </div>
      <div class="guide-column">
        <section>
          <h3>Plan</h3>
          <Words of={about} />
          {numbers && !foe && <Pace numbers={numbers} name={name} foe={null} win={null} />}
          <Words of={parts["Plan"]} />
          {numbers && <Cards title="Evolved, in % of the games" cards={evolvedMost(numbers, { name, foe }, deck.cards, MOST)} show={String} />}
        </section>
        <section>
          <h3>Watch out</h3>
          <Words of={parts["Watch out"]} />
        </section>
        {foe && beatIt}
      </div>
    </div>
  );
}

/** So many cards fit beside each other. */
const MOST = 6;

const GROUPS: Array<["keep" | "depends" | "back", string]> = [
  ["keep", "Keep"],
  ["depends", "Depends on the other three"],
  ["back", "Send back"],
];

/** `by`: the deck that wants to know, if it is about one. */
function HowToBeat({ name, by }: { name: string; by: string | null }) {
  const { pages, numbers } = useStore(useApp().guides.state, (s) => s);
  const hurts = numbers ? hurtsMost(numbers, { name, foe: by }, MOST).map(({ card, value }) => ({ card, value })) : [];
  return (
    <>
      <Cards title="What hurts you, damage a game" cards={hurts} show={(n) => n.toFixed(1)} />
      <Words of={pages[name]?.parts["Against it"]} />
    </>
  );
}

/** Small cards, and below each its number. */
function Cards({ title, cards, show }: { title: string; cards: Rated[]; show(value: number): string }) {
  if (cards.length === 0) return null;
  return (
    <div class="guide-cards" role="group" aria-label={title}>
      <h4>{title}</h4>
      <ul>
        {cards.map(({ card, value, usual }) => {
          const before = usual == null ? "" : `usually ${show(usual)}`;
          return (
            <li key={card} data-read={card} aria-label={`${lookupText(card).name}: ${show(value)}${before && `, ${before}`}`}>
              <span class="guide-card">
                <CardImage card={card} />
              </span>
              <b data-change={usual == null ? undefined : value > usual ? "up" : "down"}>{show(value)}</b>
              {before && <small>{before}</small>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** Two small cards side by side. */
function Pairs({ title, pairs, between }: { title: string; pairs: Pair[]; between: string }) {
  if (pairs.length === 0) return null;
  return (
    <div class="guide-cards" role="group" aria-label={title}>
      <h4>{title}</h4>
      <ul>
        {pairs.map(([one, other]) => (
          <li key={one + other} class="guide-pair" aria-label={`${lookupText(one).name} ${between} ${lookupText(other).name}`}>
            <span class="guide-card" data-read={one}>
              <CardImage card={one} />
            </span>
            {between}
            <span class="guide-card" data-read={other}>
              <CardImage card={other} />
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

type PaceProps = { numbers: Numbers; name: string; foe: string | null; win: number | null };

/** Whom a long game helps, and whether this is a match to trade in. `win`: what the matchup table says by now. */
function Pace({ numbers, win, ...match }: PaceProps) {
  const counted = clockOf(numbers, match);
  if (!counted) return null;
  const clock = win == null ? counted : movedTo(counted, win);
  const { turn, soon, later } = pace(clock);
  const leader = atLeader(numbers, match);
  const last = END_TURNS.length - 1;
  return (
    <div class="guide-pace">
      <p>
        {soon - later >= 10 ? <b>Be quick. </b> : later - soon >= 10 ? <b>Take your time. </b> : null}
        You win {Math.round(soon)} % of the games that end by turn {turn}, and {Math.round(later)} % of the longer ones.
      </p>
      {leader && (
        <p>
          <b>{leader.value > leader.usual ? "Go for the leader. " : "Trade. "}</b>
          Where there is a choice, the bot attacks the leader {leader.value} times in 100, usually {leader.usual}.
        </p>
      )}
      <table>
        <tbody>
          <tr>
            <th scope="row">Last turn</th>
            {END_TURNS.map((n, i) => (
              <td key={n}>{i === 0 ? `≤ ${n}` : i === last ? `≥ ${n}` : n}</td>
            ))}
          </tr>
          <tr>
            <th scope="row">Won, %</th>
            {clock.wins.map((win, i) => (
              <td key={i} data-rare={clock.ends[i]! < 4 || undefined}>
                <WinRate win={win} />
              </td>
            ))}
          </tr>
        </tbody>
      </table>
    </div>
  );
}

function Words({ of }: { of: Passage[] | undefined }) {
  if (!of) return null;
  const Line = ({ spans }: Passage) => (
    <>
      {spans.map(({ text, bold, card }, i) =>
        card ? (
          <span key={i} class="card-name" data-read={card}>
            {text}
          </span>
        ) : bold ? (
          <b key={i}>{text}</b>
        ) : (
          text
        ),
      )}
    </>
  );
  return of.every(({ point }) => point) ? (
    <ul class="guide-points">
      {of.map((passage, i) => (
        <li key={i}>
          <Line {...passage} />
        </li>
      ))}
    </ul>
  ) : (
    <>
      {of.map((passage, i) => (
        <p key={i}>
          <Line {...passage} />
        </p>
      ))}
    </>
  );
}
