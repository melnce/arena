/** Game-over review panel: table of turns, progress, Open this turn. */

import type { ReviewRowView, ReviewUiState } from "./review-session.ts";
import { hasRow } from "./review-values.ts";

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, string> = {},
  text?: string,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  if (text != null) n.textContent = text;
  return n;
}

export type ReviewOverlayHooks = {
  onClose: () => void;
  onOpenTurn: (startAt: number) => void;
  onRematchSame: () => void;
  onNewGame: () => void;
};

let hooks: ReviewOverlayHooks | null = null;
let panel: HTMLElement | null = null;

function ensurePanel(): HTMLElement {
  if (panel) return panel;
  panel = el("div", { id: "reviewPanel", hidden: "" });
  panel.innerHTML = `<div class="review-card">
    <div class="review-head">
      <p class="review-summary" id="reviewSummary"></p>
      <div class="review-head-actions">
        <button type="button" id="reviewRematchBtn">Rematch (same seed)</button>
        <button type="button" id="reviewNewGameBtn">New Game</button>
        <button type="button" id="reviewCloseBtn">Close</button>
      </div>
    </div>
    <p class="review-progress" id="reviewProgress"></p>
    <div class="review-table-wrap">
      <table class="review-table">
        <thead>
          <tr>
            <th>Turn</th>
            <th>Cost</th>
            <th>You</th>
            <th>Better</th>
            <th></th>
          </tr>
        </thead>
        <tbody id="reviewRows"></tbody>
      </table>
    </div>
  </div>`;
  document.body.appendChild(panel);
  panel.querySelector("#reviewCloseBtn")?.addEventListener("click", () => hooks?.onClose());
  panel.querySelector("#reviewRematchBtn")?.addEventListener("click", () => hooks?.onRematchSame());
  panel.querySelector("#reviewNewGameBtn")?.addEventListener("click", () => hooks?.onNewGame());
  return panel;
}

function renderRow(row: ReviewRowView): HTMLTableRowElement {
  const tr = el("tr", {
    class: `review-row${row.expensive ? " review-row-expensive" : ""}`,
    "data-turn": String(row.turn),
  });
  const cost = el("td", { class: "review-cost" });
  cost.append(el("span", {}, row.costText));
  if (row.note) cost.append(el("span", { class: "review-note" }, row.note));
  tr.append(
    el("td", { class: "review-turn" }, row.name),
    cost,
    el("td", { class: "review-you" }, row.you),
    el("td", { class: "review-better" }, row.better),
  );
  const td = el("td", { class: "review-open" });
  const btn = el("button", { type: "button", class: "review-open-btn" }, "Open this turn");
  btn.addEventListener("click", () => hooks?.onOpenTurn(row.startAt));
  td.append(btn);
  tr.append(td);
  return tr;
}

export function bindReviewOverlay(next: ReviewOverlayHooks): void {
  hooks = next;
  ensurePanel();
}

export function isReviewPanelOpen(): boolean {
  return panel != null && !panel.hidden;
}

export function closeReviewPanel(): void {
  if (!panel) return;
  panel.hidden = true;
  document.body.classList.remove("review-open");
}

export function openReviewPanel(): void {
  const p = ensurePanel();
  p.hidden = false;
  document.body.classList.add("review-open");
}

export function paintReviewState(state: ReviewUiState): void {
  const p = ensurePanel();
  if (p.hidden) return;
  const summary = p.querySelector("#reviewSummary");
  if (summary) summary.textContent = state.summary;
  const progress = p.querySelector("#reviewProgress");
  if (progress) {
    if (state.running && state.total > 0) {
      const n = Math.min(state.done + 1, state.total);
      progress.textContent = `turn ${n} of ${state.total}`;
    } else if (state.done >= state.total && state.total > 0) {
      progress.textContent = `${state.total} turns`;
    } else {
      progress.textContent = "";
    }
  }
  const body = p.querySelector("#reviewRows");
  if (!body) return;
  body.replaceChildren(...state.rows.filter(hasRow).map(renderRow));
}
