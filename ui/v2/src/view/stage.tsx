/**
 * How a move looks. It is first made on the table as it was: a card flies to its place, an attacker runs
 * into its target. Then the table changes, and everything travels from where it was to where it is now:
 * what was hit shakes, what died breaks, what came appears.
 *
 * Moves of others are told more slowly than your own, with the card held up and an arrow to its target.
 */
import { render } from "preact";
import { cardImageUrl } from "../../../src/images.ts";
import { lookupText } from "../../../src/catalog.ts";
import type { PlayerId } from "../../../src/types.ts";
import type { MatchState } from "../app/match.ts";
import type { Performer, Step } from "../app/playback.ts";
import type { SettingsStore } from "../app/settings.ts";
import type { Take } from "../lib/take.ts";
import type { Named } from "../model/moves.ts";
import { evolveRef, leaderRef } from "../model/refs.ts";
import { spotOf, type Hit, type Scene, type Spot } from "../model/scene.ts";
import { hiddenSeat, seatName } from "../model/table.ts";
import { CardImage } from "./art.tsx";
import { Arrow } from "./arrow.ts";
import { dropBurned, showBurned } from "./burning.tsx";

/** Centre and size, on the screen. */
export type Box = { x: number; y: number; w: number; h: number };

type Piece = { el: HTMLElement; box: Box; zone: "field" | "hand"; seat: PlayerId };
type Table = Map<number, Piece>;

/** Between two groups of hits, and how long a number stays. */
const BEAT = 170;
const NUMBER_MS = 1200;
/** An attacker waits for that long with what it is given, so that its new numbers are seen before the blow. */
const GIVEN_MS = 480;
/** After a move of somebody else, before the next. */
const PAUSE = 90;
/** The bot's card on show while animations are off. */
const NOTE_MS = 1500;
/** The bot's next move leaves you that long to see what you lost by this one. */
const BURN_MS = 900;

export class Stage implements Performer {
  /** Where you let go of the card you play next. */
  private from: Box | null = null;
  private readonly root: HTMLElement;
  private readonly settings: SettingsStore;
  /** The card held up: on its way to the field, or a spell until its effect is over. */
  private held: HTMLElement | null = null;
  /** Set while the held card is only a note that goes by itself. */
  private note = 0;
  /** Moves whose burned cards have been shown. */
  private readonly burned = new WeakSet<Scene>();

  constructor(root: HTMLElement, settings: SettingsStore) {
    this.root = root;
    this.settings = settings;
  }

  set letGo(at: DOMRect | null) {
    this.from = at && { x: at.left + at.width / 2, y: at.top + at.height / 2, w: at.width, h: at.height };
  }

  takeLetGo(): Box | null {
    const { from } = this;
    this.from = null;
    return from;
  }

  /** Its pictures had better be there by then. */
  expect({ scene: { move, burned }, to }: Step): void {
    const hidden = hiddenSeat(to.session!.cfg);
    const urls = burned.filter(({ seat }) => seat !== hidden).map(({ card }) => cardImageUrl(card, false));
    if (move?.by && ["play", "evolve", "super"].includes(move.act)) urls.push(cardImageUrl(move.by.card, move.act !== "play"));
    for (const src of urls) if (src) Object.assign(new Image(), { referrerPolicy: "no-referrer", src });
  }

  async play(step: Step, take: Take, draw: (state: MatchState) => void): Promise<void> {
    const layer = this.layer;
    if (!layer) return;
    await new Act(this, this.root, layer, step, take, draw, this.settings.get()).run();
  }

  tell(step: Step, draw: () => void): void {
    const { scene, pace, to } = step;
    const { damageNumbers, spotlight } = this.settings.get();
    if (damageNumbers) {
      [...scene.closing, ...scene.hits].forEach((group, i) => {
        for (const hit of group) this.number(hit, boxOf(this.find(hit.on)), i * BEAT);
      });
    }
    draw();
    this.burn(step, 0, true);
    const { move } = scene;
    if (pace !== "own" && spotlight && move?.act === "play" && move.by) {
      this.hold(move.by.card, scene.form);
      this.note = window.setTimeout(() => this.drop(), NOTE_MS);
    } else if (!this.note) {
      this.holdAsking(to);
    }
  }

  jump(state: MatchState, skipped: Step[]): void {
    this.from = null;
    this.holdAsking(state);
    if (skipped.length === 0) dropBurned(this.root);
    for (const step of skipped) this.burn(step);
  }

  /** Once the table shows the position after the move. */
  burn({ scene }: Step, delay = 0, still = false): void {
    if (this.burned.has(scene)) return;
    this.burned.add(scene);
    showBurned(this.root, scene.burned, delay, still);
  }

  private holdAsking(state: MatchState): void {
    this.drop();
    const card = askerInTheAir(state);
    if (card) this.hold(card, null);
  }

  get layer(): HTMLElement | null {
    return this.root.querySelector<HTMLElement>(".stage");
  }

  find(spot: Spot): HTMLElement | null {
    const name = typeof spot === "number" ? `[data-uid="${spot}"]` : `[data-ref="${leaderRef(spot)}"]`;
    return this.root.querySelector<HTMLElement>(`.middle ${name}, .stage ${name}`);
  }

  /** Holds a card up at its place beside the fields. */
  hold(card: string, form: string | null): HTMLElement {
    this.drop();
    const el = document.createElement("div");
    el.className = "spotlight";
    el.dataset.card = card;
    render(
      <>
        <CardImage card={card} />
        {form && <span class="spotlight-form">{form.charAt(0).toUpperCase() + form.slice(1)}</span>}
      </>,
      el,
    );
    this.layer?.append(el);
    this.held = el;
    return el;
  }

  drop(): void {
    clearTimeout(this.note);
    this.note = 0;
    this.held?.remove();
    this.held = null;
  }

  get heldCard(): HTMLElement | null {
    return this.held;
  }

  number({ amount, heal }: Hit, at: Box | null, delay: number): void {
    if (!at) return;
    const el = document.createElement("span");
    el.className = "number";
    el.dataset.kind = heal ? "heal" : "damage";
    el.textContent = `${amount === 0 ? "" : heal ? "+" : "−"}${amount}`;
    el.style.left = `${at.x}px`;
    el.style.top = `${at.y - at.h * 0.1}px`;
    el.style.animationDelay = `${delay}ms`;
    this.layer?.append(el);
    setTimeout(() => el.remove(), delay + NUMBER_MS);
  }

  /** Says what is going to be shown. Without animations it is there at once, and speaks for itself. */
  title(text: string): void {
    if (this.settings.get().animations !== "off") this.banner(text);
  }

  banner(text: string): void {
    const el = document.createElement("p");
    el.className = "banner";
    el.textContent = text;
    this.layer?.append(el);
    el.addEventListener("animationend", () => el.remove());
  }
}

/** One move being shown. */
class Act {
  private readonly stage: Stage;
  private readonly root: HTMLElement;
  private readonly layer: HTMLElement;
  private readonly step: Step;
  private readonly take: Take;
  private readonly draw: (state: MatchState) => void;
  /** Somebody else's move: it has to be told, not only done. */
  private readonly told: boolean;
  private readonly numbers: boolean;
  private readonly shows: boolean;
  /** Undone at the moment the table changes. What has moved ahead by then travels on from where it is. */
  private readonly untilChange: Array<() => void> = [];

  constructor(
    stage: Stage,
    root: HTMLElement,
    layer: HTMLElement,
    step: Step,
    take: Take,
    draw: (state: MatchState) => void,
    settings: { damageNumbers: boolean; spotlight: boolean },
  ) {
    this.stage = stage;
    this.root = root;
    this.layer = layer;
    this.step = step;
    this.take = take;
    this.draw = draw;
    this.told = step.pace !== "own";
    this.numbers = settings.damageNumbers;
    this.shows = settings.spotlight;
  }

  async run(): Promise<void> {
    const { scene } = this.step;
    await this.lead();
    if (scene.closing.length > 0) {
      this.strike(scene.closing, this.survey());
      await this.take.wait(scene.closing.length * BEAT + 160);
    }
    const before = this.survey();
    this.draw(this.step.to);
    for (const undo of this.untilChange) undo();
    await this.settle(before, this.survey());
  }

  // --- the move itself ----------------------------------------------------

  private async lead(): Promise<void> {
    const { move } = this.step.scene;
    if (!move) return;
    const { act, by, at } = move;
    if (act === "play" && by) await this.playCard(move.seat, by);
    else if (act === "attack" && by && at) await this.attack(by, spotOf(at));
    else if ((act === "evolve" || act === "super") && by) await this.evolve(move.seat, by, act === "super");
    else if (act === "engage" && by) await this.stir(by);
    else if (act === "choose" && this.told && !this.unseen) await this.point(by);
    for (const { card } of this.step.scene.passing) {
      this.fly(this.stage.hold(card, null), this.handBox(move.seat), null, 260);
      await this.take.wait(900);
      this.stage.drop();
    }
  }

  /** What the bot picks in its hand or deck is not to be seen. */
  private get unseen(): boolean {
    const { move } = this.step.scene;
    return !!move?.secret && move.seat === hiddenSeat(this.step.to.session!.cfg);
  }

  private async playCard(seat: PlayerId, { uid, card }: Named): Promise<void> {
    const { form } = this.step.scene;
    const inHand = this.survey().get(uid);
    const from = this.stage.takeLetGo() ?? inHand?.box ?? this.handBox(seat);
    this.hide(inHand?.el ?? this.lastBack(seat));
    const flyer = this.stage.hold(card, this.told ? form : null);
    const stays = this.step.to.snap!.full.players[seat].field.some((c) => c?.id === uid);
    if (this.told && this.shows) {
      this.fly(flyer, from, null, 210);
      await this.pictureOf(flyer);
      await this.take.wait(form ? 900 : 720);
      if (stays) await this.land(flyer, null, seat, 180);
    } else if (stays) {
      await this.land(flyer, from, seat, 210);
    } else {
      this.fly(flyer, from, null, 200);
      await this.take.wait(230);
    }
  }

  /** Onto the field, where the others make room for it. */
  private async land(flyer: HTMLElement, from: Box | null, seat: PlayerId, ms: number): Promise<void> {
    const row = this.root.querySelector<HTMLElement>(`.field[data-field-of="${seat}"]`);
    if (!row) return;
    const pieces = [...row.children] as HTMLElement[];
    const { x, y, h } = boxOf(row)!;
    const style = getComputedStyle(row);
    const height = parseFloat(getComputedStyle(row).minHeight) || h;
    const pace = height / 1.22 + parseFloat(style.columnGap);
    const side = style.flexDirection === "row-reverse" ? -1 : 1;
    for (const el of pieces) this.ahead(el, [{ transform: "none" }, { transform: `translateX(${(-side * pace) / 2}px)` }], ms);
    this.fly(flyer, from, { x: x + (side * pieces.length * pace) / 2, y, w: height / 1.22, h: height }, ms);
    await this.take.wait(ms);
  }

  private async attack(by: Named, spot: Spot | null): Promise<void> {
    const el = this.stage.find(by.uid);
    const target = spot == null ? null : this.stage.find(spot);
    const [a, b] = [boxOf(el), boxOf(target)];
    if (!el || !target || !a || !b) return;
    this.mark(el, "acting");
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    const far = Math.hypot(dx, dy);
    if (this.told) {
      const arrow = this.arrow("attack", a, b);
      this.mark(target, "struck");
      await this.take.wait(270);
      arrow.remove();
    }
    // It stops short, so both can be seen.
    const reach = 1 - Math.min(1, (typeof spot === "number" ? a.h * 0.6 : b.h * 0.5 + a.h * 0.3) / far);
    const back = (0.12 * a.h) / far;
    const ms = this.told ? 250 : 210;
    const drawnBack = 0.42;
    const run = this.ahead(
      el,
      [
        { transform: "none", easing: "ease-out" },
        {
          transform: `translate(${-dx * back}px, ${-dy * back}px) scale(1.09)`,
          offset: drawnBack,
          easing: "cubic-bezier(0.6, 0, 1, 0.7)",
        },
        { transform: `translate(${dx * reach}px, ${dy * reach}px) scale(1.09)` },
      ],
      ms,
    );
    const { blow, scene } = this.step;
    if (!blow) {
      await this.take.wait(ms);
      return;
    }
    await this.take.wait(ms * drawnBack);
    run.pause();
    run.currentTime = (ms * drawnBack) / this.take.tempo; // the timer may have been late
    this.draw(blow);
    for (const { uid, attack, defense } of scene.given) this.shineOn(uid, attack + defense > 0);
    await this.take.wait(GIVEN_MS);
    run.play();
    await this.take.wait(ms * (1 - drawnBack));
  }

  /** As in the game: light fills a follower that is given something and streams up. If it loses some, the light sinks. */
  private shineOn(uid: number, gain: boolean): void {
    const box = boxOf(this.stage.find(uid))!;
    const kind = gain ? "gain" : "loss";
    const light = this.prop("light", box, { kind });
    this.take.animate(
      light,
      [
        { opacity: 0, transform: "scale(0.7)" },
        { opacity: 1, transform: "scale(1.04)", offset: 0.16 },
        { opacity: 0.85, transform: "scale(1.06)", offset: 0.5 },
        { opacity: 0, transform: "scale(1.1)" },
      ],
      { ms: GIVEN_MS, easing: "linear", fill: "both" },
    );
    const beams = this.prop("beams", { ...box, y: box.y - box.h * 0.38, h: box.h * 0.92 }, { kind });
    const path = ["translateY(24%) scaleY(0.5)", "translateY(-30%) scaleY(1.1)"];
    if (!gain) path.reverse();
    this.take.animate(beams, [{ opacity: 0, transform: path[0] }, { opacity: 1, offset: 0.2 }, { opacity: 0, transform: path[1] }], {
      ms: GIVEN_MS * 1.15,
      fill: "both",
    });
  }

  private async evolve(seat: PlayerId, by: Named, superEvolve: boolean): Promise<void> {
    const el = this.stage.find(by.uid);
    const box = boxOf(el);
    const orb = boxOf(this.root.querySelector(`[data-ref="${evolveRef(seat, superEvolve)}"]`));
    if (!el || !box) return;
    const kind = superEvolve ? "super" : "evolve";
    if (orb) {
      const ms = this.told ? 300 : 190;
      const spark = this.prop("spark", { ...orb, w: orb.w * 0.6, h: orb.h * 0.6 }, { kind });
      this.take.animate(spark, [{ transform: "none" }, { transform: `translate(${box.x - orb.x}px, ${box.y - orb.y}px) scale(0.7)` }], {
        ms,
        easing: "ease-in",
        fill: "both",
      });
      await this.take.wait(ms);
      spark.remove();
    }
    this.mark(el, "acting");
    const ms = this.told ? 340 : 200;
    this.ahead(el, [{ transform: "none" }, { transform: "scale(1.24)" }], ms);
    this.flare(box, kind, ms);
    await this.take.wait(ms);
  }

  /** The light in which a follower changes its picture. */
  private flare(box: Box, kind: string, ms: number): void {
    const size = box.h * 2.1;
    const el = this.prop("flare", { ...box, w: size, h: size }, { kind });
    this.take.animate(el, [{ opacity: 0, transform: "scale(0.35)" }, { opacity: 1, transform: "scale(0.9)" }], { ms, fill: "both" });
    this.take.animate(el, [{ opacity: 1, transform: "scale(0.9)" }, { opacity: 0, transform: "scale(1.15)" }], {
      ms: 380,
      delay: ms,
      fill: "both",
    });
  }

  private async stir(by: Named): Promise<void> {
    const el = this.stage.find(by.uid);
    if (!el) return;
    this.mark(el, "acting");
    const ms = this.told ? 420 : 240;
    this.take.animate(el, [{ transform: "none" }, { transform: "scale(1.14)", offset: 0.45 }, { transform: "none" }], { ms });
    await this.take.wait(ms);
  }

  /** What was chosen: an arrow to it on the table, or its words beside the card that asks. */
  private async point(by: Named | null): Promise<void> {
    const at = this.step.scene.move!.at;
    const asker = (by && this.stage.find(by.uid)) ?? this.stage.heldCard;
    const spot = at && spotOf(at);
    const target = spot == null ? null : this.stage.find(spot);
    if (target) {
      const from = boxOf(asker);
      this.mark(target, "struck", "effect");
      if (from) {
        const arrow = this.arrow("effect", from, boxOf(target)!);
        this.untilChange.push(() => arrow.remove());
      }
      await this.take.wait(600);
      return;
    }
    const words = at && ("text" in at ? at.text : "card" in at ? lookupText(at.card).name : "");
    if (!words) return;
    const el = this.prop("saying", null);
    el.textContent = words;
    this.take.animate(el, [{ opacity: 0 }, { opacity: 1 }], { ms: 140, fill: "both" });
    await this.take.wait(Math.min(2200, 700 + words.length * 18));
  }

  // --- the table after it ---------------------------------------------------

  private async settle(before: Table, after: Table): Promise<void> {
    const { scene, to } = this.step;
    const { move, hits, destroyed } = scene;
    const actor = move?.by?.uid;
    const flyer = this.stage.heldCard;
    const asks = askerInTheAir(to);
    const ends: number[] = [0];

    const { burned, drawn, turn } = scene;
    if (burned.length > 0) {
      const delay = drawn.size * 90;
      this.stage.burn(this.step, delay / this.take.tempo);
      if (this.told && !turn && burned.some(({ seat }) => seat !== hiddenSeat(to.session!.cfg))) ends.push(delay + BURN_MS);
    }

    // Hits come first, on whoever stood there.
    const lastHit = this.strike(hits, before);
    let hitsOver = 0;
    for (const at of lastHit.values()) hitsOver = Math.max(hitsOver, at + 120);
    ends.push(hitsOver);

    // Whoever is gone goes, and then the row closes up.
    const closes: Record<string, number> = { a: 0, b: 0 };
    const turned = new Map(scene.turned.map(({ was, is }) => [was, is]));
    for (const [uid, { el, box, zone, seat }] of before) {
      if (after.has(uid) || (zone === "hand" && uid === actor)) continue;
      const at = (lastHit.get(uid) ?? -80) + 120;
      if (turned.has(uid)) this.flip(el, box, 0);
      else if (zone === "hand") this.vanish(el, box, 0);
      else if (destroyed.has(uid)) this.shatter(el, box, at);
      else this.vanish(el, box, at);
      if (zone === "field" && !turned.has(uid)) closes[seat] = Math.max(closes[seat]!, at + 180);
      ends.push(at + 280);
    }

    for (const [uid, now] of after) {
      // The card just played has left its place in the hand long ago.
      const was = flyer && uid === actor ? null : before.get(uid);
      const onField = now.zone === "field";
      if (was) {
        const wait = onField && uid !== actor ? closes[now.seat]! : 0;
        const slides = this.slide(now, was.box, wait, uid === actor ? 220 : 160);
        if (slides) ends.push(wait + 160);
        continue;
      }
      if ([...turned.values()].includes(uid)) {
        this.take.animate(now.el, [{ transform: "rotateY(-90deg)" }, { transform: "none" }], { ms: 170, delay: 150 });
        ends.push(320);
      } else if (uid === actor && flyer && onField) {
        this.arrive(now, flyer);
        ends.push(200);
      } else if (onField) {
        const others = [...after.values()].filter((p) => p.seat === now.seat && p.zone === "field" && !known(before, p));
        const delay = Math.max(closes[now.seat]!, hitsOver) + others.findIndex((p) => p.el === now.el) * 90;
        this.appear(now, delay);
        ends.push(delay + 260);
      } else {
        const delay = [...scene.drawn].indexOf(uid) * 90;
        this.comeToHand(now, Math.max(0, delay), scene.drawn.has(uid));
        ends.push(Math.max(0, delay) + 260);
      }
    }

    for (const { seat, id } of scene.crests) this.shine(seat, id, hitsOver);
    // After a turn that is played alone comes no other.
    if (scene.turn && to.session && to.session.cfg.oneTurnFrom == null) {
      const name = seatName(to.session, scene.turn.seat);
      this.stage.banner(name === "You" ? "Your turn" : `${name}’s turn`);
    }
    if (asks && !flyer) {
      this.fly(this.stage.hold(asks, null), before.get(to.asking!.uid)?.box ?? null, null, 260);
      ends.push(260);
    } else if (flyer && !asks) {
      const stays = actor != null && after.get(actor)?.zone === "field";
      this.take.animate(flyer, [{ opacity: 1 }, { opacity: 0, transform: stays ? undefined : "scale(1.12)" } as Keyframe], {
        ms: stays ? 130 : 260,
        delay: stays ? 0 : this.told ? 60 : 160,
        fill: "both",
      });
      ends.push(stays ? 130 : 330);
      this.take.onEnd(() => flyer === this.stage.heldCard && this.stage.drop());
    }
    await this.take.wait(Math.max(...ends) + (this.told ? PAUSE : 0));
  }

  /** Numbers, sparks and shaking, one group after the other. Returns when each was last hit. */
  private strike(groups: Hit[][], table: Table): Map<Spot, number> {
    const last = new Map<Spot, number>();
    groups.forEach((group, i) => {
      const delay = i * BEAT;
      for (const hit of group) {
        const el = this.stage.find(hit.on);
        const box = (typeof hit.on === "number" ? table.get(hit.on)?.box : null) ?? boxOf(el);
        if (!box) continue;
        last.set(hit.on, delay);
        if (this.numbers) this.stage.number(hit, box, delay / this.take.tempo);
        const size = Math.min(box.h, box.w) * 1.5;
        const burst = this.prop("burst", { ...box, w: size, h: size }, { kind: hit.heal ? "heal" : "damage" });
        this.take.animate(burst, [{ opacity: 1, transform: "scale(0.25)" }, { opacity: 0, transform: "scale(1)" }], {
          ms: hit.heal ? 420 : 300,
          delay,
          fill: "both",
        });
        if (el && !hit.heal && hit.amount > 0) {
          this.take.animate(
            el,
            [{ translate: "0 0" }, { translate: "-6px 3px" }, { translate: "5px -3px" }, { translate: "-3px 1px" }, { translate: "0 0" }],
            { ms: 240, delay, easing: "linear" },
          );
        }
      }
    });
    return last;
  }

  private slide({ el, box }: Piece, from: Box, delay: number, ms: number): boolean {
    const [dx, dy, size] = [from.x - box.x, from.y - box.y, from.h / box.h];
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1 && Math.abs(size - 1) < 0.02) return false;
    this.take.animate(el, [{ transform: `translate(${dx}px, ${dy}px) scale(${size})` }, { transform: "none" }], { ms, delay });
    return true;
  }

  private arrive({ el, box }: Piece, flyer: HTMLElement): void {
    const from = boxOf(flyer)!;
    const start = `translate(${from.x - box.x}px, ${from.y - box.y}px)`;
    this.take.animate(
      el,
      [{ opacity: 0, transform: `${start} scale(1.12)` }, { opacity: 1, transform: "scale(0.96)", offset: 0.7 }, { opacity: 1, transform: "none" }],
      { ms: 200 },
    );
  }

  private appear({ el }: Piece, delay: number): void {
    this.take.animate(
      el,
      [{ opacity: 0, transform: "scale(0.5)" }, { opacity: 1, transform: "scale(1.07)", offset: 0.7 }, { opacity: 1, transform: "none" }],
      { ms: 260, delay },
    );
  }

  private comeToHand({ el, box, seat }: Piece, delay: number, fromDeck: boolean): void {
    const deck = fromDeck ? boxOf(this.root.querySelector(`.corner[data-seat="${seat}"] [data-count="Deck"]`)) : null;
    const start = deck ? `translate(${deck.x - box.x}px, ${deck.y - box.y}px) scale(0.2)` : "translateY(25%) scale(0.85)";
    this.take.animate(el, [{ opacity: 0, transform: start }, { opacity: 1, offset: 0.35 }, { opacity: 1, transform: "none" }], { ms: 260, delay });
  }

  /** Breaks in two. */
  private shatter(el: HTMLElement, box: Box, delay: number): void {
    const cut = [
      { shape: "polygon(-40% -40%, 140% -40%, 140% 28%, -40% 72%)", to: "translate(7%, -5%) rotate(7deg)" },
      { shape: "polygon(140% 28%, 140% 140%, -40% 140%, -40% 72%)", to: "translate(-7%, 12%) rotate(-7deg)" },
    ];
    cut.forEach(({ shape, to }, i) => {
      const half = this.ghost(i ? (el.cloneNode(true) as HTMLElement) : el, box);
      half.style.clipPath = shape;
      this.take.animate(
        half,
        [
          { opacity: 1, transform: "none", filter: "brightness(1.9)" },
          { opacity: 1, transform: "none", filter: "brightness(1.1)", offset: 0.25 },
          { opacity: 0, transform: to, filter: "brightness(0.5)" },
        ],
        // Until then it stands there as it was.
        { ms: 280, delay, easing: "ease-in", fill: "forwards" },
      );
    });
  }

  private vanish(el: HTMLElement, box: Box, delay: number): void {
    const ghost = this.ghost(el, box);
    this.take.animate(ghost, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(-22%) scale(1.04)" }], { ms: 260, delay, fill: "both" });
  }

  private flip(el: HTMLElement, box: Box, delay: number): void {
    this.take.animate(this.ghost(el, box), [{ transform: "none" }, { transform: "rotateY(90deg)" }], { ms: 150, delay, easing: "ease-in", fill: "both" });
  }

  private shine(seat: PlayerId, crest: string, delay: number): void {
    const el = this.root.querySelector(`.corner[data-seat="${seat}"] [data-crest="${CSS.escape(crest)}"]`);
    if (!el) return;
    this.take.animate(el, [{ transform: "scale(0.2)", opacity: 0 }, { transform: "scale(1.5)", opacity: 1, offset: 0.6 }, { transform: "none" }], { ms: 420, delay });
  }

  // --- tools ----------------------------------------------------------------

  /** Moves something of the table before the table changes. */
  private ahead(el: HTMLElement, frames: Keyframe[], ms: number): Animation {
    const move = this.take.animate(el, frames, { ms, fill: "both", easing: frames.some((f) => f.easing) ? "linear" : undefined });
    this.untilChange.push(() => move.cancel());
    return move;
  }

  /** Every card on the table that can be told from the others, by its instance number. */
  private survey(): Table {
    const table: Table = new Map();
    for (const el of this.root.querySelectorAll<HTMLElement>(".field > [data-uid], .hand > [data-uid]")) {
      const { fieldOf, handOf } = el.parentElement!.dataset;
      const box = boxOf(el);
      if (box) table.set(Number(el.dataset.uid), { el, box, zone: fieldOf ? "field" : "hand", seat: (fieldOf ?? handOf) as PlayerId });
    }
    return table;
  }

  private lastBack(seat: PlayerId): HTMLElement | null {
    return this.root.querySelector<HTMLElement>(`.hand[data-hand-of="${seat}"] > .card-back:last-child`);
  }

  private handBox(seat: PlayerId): Box | null {
    return boxOf(this.lastBack(seat) ?? this.root.querySelector(`.hand[data-hand-of="${seat}"]`));
  }

  private hide(el: HTMLElement | null): void {
    if (!el) return;
    el.style.visibility = "hidden";
    this.take.onEnd(() => (el.style.visibility = ""));
  }

  private mark(el: HTMLElement, as: "acting" | "struck", how = ""): void {
    el.dataset[as] = how;
    this.take.onEnd(() => delete el.dataset[as]);
  }

  /** From one box to another; null is the place where the card is held up. */
  private fly(el: HTMLElement, from: Box | null, to: Box | null, ms: number): void {
    const home = boxOf(el)!;
    const at = (box: Box | null) =>
      box ? `translate(${box.x - home.x}px, ${box.y - home.y}px) scale(${box.h / home.h})` : "none";
    this.take.animate(el, [{ transform: at(from), opacity: from ? 0.4 : 1 }, { opacity: 1, offset: 0.3 }, { transform: at(to), opacity: 1 }], {
      ms,
      easing: "cubic-bezier(0.3, 0.7, 0.3, 1)",
      fill: "both",
    });
  }

  /** A card nobody has seen yet may still be loading. */
  private async pictureOf(el: HTMLElement): Promise<void> {
    const img = el.querySelector("img");
    if (img && !img.complete) await Promise.race([img.decode().catch(() => {}), this.take.wait(600)]);
  }

  /** Something that is only there while the move is shown. */
  private prop(cls: string, box: Box | null, data: Record<string, string> = {}): HTMLElement {
    const el = document.createElement("span");
    el.className = cls;
    Object.assign(el.dataset, data);
    if (box) put(el, box);
    this.layer.append(el);
    this.take.onEnd(() => el.remove());
    return el;
  }

  private ghost(el: HTMLElement, box: Box): HTMLElement {
    for (const name of ["ref", "uid"]) delete el.dataset[name];
    put(el, box);
    this.layer.append(el);
    this.take.onEnd(() => el.remove());
    return el;
  }

  private arrow(kind: string, from: Box, to: Box): SVGSVGElement {
    const arrow = new Arrow(kind);
    arrow.point(from, to, true);
    this.layer.append(arrow.el);
    this.take.onEnd(() => arrow.el.remove());
    return arrow.el;
  }
}

/**
 * The card whose effect is being chosen, when it lies nowhere: a spell, or an amulet that was the price of its
 * own effect. One in a hand stays there; it may be nobody else's business.
 */
function askerInTheAir({ asking, snap }: MatchState): string | null {
  if (!asking || !snap) return null;
  const { a, b } = snap.full.players;
  const lies = [a.field, b.field, a.hand, b.hand].some((cards) => cards.some((c) => c?.id === asking.uid));
  return lies ? null : asking.card;
}

const known = (table: Table, piece: Piece) => [...table.values()].some((p) => p.el === piece.el);

function boxOf(el: Element | null | undefined): Box | null {
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height };
}

function put(el: HTMLElement, { x, y, w, h }: Box): void {
  Object.assign(el.style, { left: `${x - w / 2}px`, top: `${y - h / 2}px`, width: `${w}px`, height: `${h}px` });
}
