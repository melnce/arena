# Browser game captures

Every vs-bot game in the web client can be stored on the device and uploaded to
the `captures` branch of this repository. The JSON matches the format written by
`py/serve.py` (`_handle_game` / `maybe_write_game`) so `py/review.py` can read
PC server games and browser uploads the same way.

## On disk in git

Uploaded files land at:

```
captures/<YYYY-MM>/<game_id>-<session_id>.json
```

`game_id` is `"{seed}-{sha1}"` with the same canonical deck encoding as
`serve.make_game_id`. `session_id` is a per-browser-session id (rematches get a
new session).

Fetch them with:

```bash
git fetch origin captures
git checkout captures -- captures/
```

Captures made before the 2026-12-24 turn-boundary death fix (E47) and the rules review of the same day (E48 to E54) replay with `Game(..., boundary_deaths="as_recorded")`, or with `crest_order="as_recorded"` which implies that order. That switch also keeps the pre-E55 "oldest copy drawn" rule and the two rules from before E56 (27 December 2026). Captures from 24 to 27 December replay under today's rules; one in which Hark to the Night Song was played with exactly five shadows, or in which Ruflet or Tia evolved, comes out differently from there on. The wasm constructor takes the same optional fifth argument (`boundaryDeaths`); a replay-log may set `boundaryDeaths: "as_recorded"` so the browser session and bot workers stay on the recorded order.

## Capture JSON (v1)

Browser captures add `source: "browser"` (the other kind: "Ranked matches" below), `session_id`, `bot_meta` (per bot ply:
`backend` = `worker` | `main` | `server`, optional `ms` and `value`), and
`device`. Bot steps may carry `bot_value` on the action object when the server
returned a root value. Other fields align with the local server: `policy`,
`strong` (the UI build’s `__SERVED_STRONG__`), `engine`, `humanSide`, `winner`,
`final`, timestamps, and the action log. Since 28 December 2026 there are also `deckAId` and `deckBId`, the ids of
the lists in the deck menu, and `patch`, the day of the balance patch whose cards it was played with
(`cards/official/patches.json`). Matches from before that go by `created` and by `here` in that file, when the arena
got the patch. Since 2 January 2027 a `seed` ends in the hex digits `dea1ed`, unless somebody has typed it: then the decks
keep their order (`docs/engine-api.md`, "A seed that keeps the order of the decks"), and only an engine from that day or
later deals the same cards.

The device keeps the latest 3,000 matches. They are also the match history of the client (`docs/ui-v2.md`). A line
that is tried out or watched from a match of the history is not a match and is not recorded.

## Retries

A match that is over can be taken back with Undo and played on in another way. **How it ended the first time stays in the
record**, whatever comes after that; only its review is still added. What is played then is a retry (since 2 January
2027): a match of its own, with its own `session_id` and one more field.

```json
"retry": {"of": "<session_id of the match that was taken back>", "from": 53}
```

- `from` is the place in `actions` of the first step that differs. Everything before it is as in the other match. The other
  match may be a retry too: of all the ends the session has come to, it is the one with the most steps in common.
- A retry goes into the record once the bot has ended a turn in it, or when it is won. One that is lost before that was
  only a try.
- **It is no second match.** Whoever counts matches, or learns from them, leaves out those with `retry`. Of its review only
  the decisions are new that end with step `from` or later: `at + (human_luck ?? human.length) >= from` (`itsOwn` in
  `ui/v2/src/model/retry.ts`). The others stand in the other match too.

Until then the last end took the place of the first on the device, while the branch kept the longer of the two. So a few
older matches end there in another way than on the device, or have half a review for good.

## The review of a match

In the new client (`/`) every match is reviewed by itself when it is over (`docs/ui-v2.md`, "The review"). Until the end
of December 2026 only those had a review for which "Review my turns" was pressed. When a review ends or is stopped, what
it found goes up with the match again, in the same file, as `review`:

| Field | Holds |
|---|---|
| `policy` | the bot the human is compared with; how both are judged: `docs/ui-v2.md`, "The review" |
| `created` | when |
| `total` | how many turns the human had |
| `better` | the turns in which the human did better than the bot, as the review says on the screen (2 % or more); 0 is the opening hand |
| `mulligan` | `at`, `cost`, and both swaps (`human`, `bot`; true = sent back), or null |
| `turns[]` | the decisions, one or more of each turn: `turn`, `at` (where in `actions` it begins), `after` (the action of the same turn whose luck it follows, or null), `cost` (win chance lost to the bot's line however luck fell, negative when the human's was better, 0 when it is under 2 % or under two standard errors; since 31 December 2026 one `error` nearer to zero than the deals say), `error` (its standard error) from `deals` deals played to the end with each line, `missed_lethal` (true when the bot's line wins in this very turn whatever luck does and the human's turn did not; missing in reviews from before 30 December 2026), both lines to the end of the turn as actions (`human`, `bot`) and in words (`human_text`, `bot_text`), and the step of each whose luck ends this decision (`human_luck`, `bot_luck`, or null). In reviews from before 31 December 2026 the page shows the costs of `ui/public/rejudged.json` instead of these |

The title of the commit says it too ("8 of 8 turns reviewed, better than the bot: turn 5 (+2 %), turn 7 (+18 %)"),
so the turns that beat the bot are one command away. In the title of a retry there is "retry" before that, because some of
its turns stand in that of the other match too.

```bash
git fetch origin captures && git log FETCH_HEAD --grep "better than the bot" --format="%cI %s"
```

The client reads `human_text` and `bot_text` as well: its list of costly turns is made of them (`lineInWords` in
`ui/v2/src/model/log.ts`). Whoever changes how a move is said there has to keep the old words readable.

A match that has not been reviewed has no `review`. In reviews from before 26 December 2026 (no `after` in `turns[]`) the
cost of a turn still holds the luck it met. The review is only as good as its bot: play both lines on with a stronger
one before drawing conclusions from one turn.

## How often the bot wins the deal

A match that was lost has `odds` since 2 January 2027: bots have played its deal out, one of them with the human's cards
(`docs/ui-v2.md`, "How often the bot wins a deal"). It goes up with the review.

| Field | Holds |
|---|---|
| `won`, `of` | how many of how many matches the one with the human's cards has won |
| `policy` | the bot that played both sides. It is a small one: its share is not that of Full strength, and `chanceOf` in `ui/v2/src/model/odds.ts` says what follows from it |

## Ranked matches

Since 1 January 2027 the branch also holds ranked matches that were played in the game itself, against other players.
They have `source: "ranked"`. **They are no matches against the bot**: whoever counts those, or learns from them, leaves
these out. They were read from recordings of the screen. The engine has played each of them through, and its fields,
hands and life totals were compared with the pictures.

| Field | In a ranked match |
|---|---|
| `policy`, `strong`, `bot_meta` | `"ranked"`, `""` and `[]`: there was no bot |
| `seed`, and `{"reseed": …}` among the `actions` | not the game's own, which nobody knows. They were searched for until the engine dealt the same hands, drew the same cards and hit the same targets. A reseed stands before each move with luck in it. In the matches of 30 and 31 December one serves for a whole turn: it stands before the `end_turn` of the turn before, and only turns with many draws needed a second one |
| `conceded` | the side that gave up, if nobody's leader fell. `final` is true and `winner` is the other side, although the position after the last action is not the end of the game |
| `deckB` | the cards that were seen, filled up with a known list of the same kind. What the opponent never showed is a guess, also in their hand |
| `created`, `session_id` | the minute in which the game's list has the match, and the same in Swiss time after `rk` (`rk12311804`: 31 December, 18:04) |
| `review` | went up with the match. Those of 1 January are the client's own. Those of 30 and 31 December were made outside it, by the bot in `policy` and with more deals: 512 to 1,536, or 160 with twelve games each where luck has a part. A turn in the middle of which somebody gave up is not in it |

## Vercel function

`POST /api/capture` (see `api/capture.ts`) validates the body, then commits via
the GitHub Contents API on branch `captures` (created from `main` if missing).
The function creates that branch from `main`'s head when it does not exist yet,
so `vercel.json` on **`main`** must include `"git": {"deploymentEnabled":
{"captures": false}}` before the first upload — otherwise every capture commit
would trigger a full Vercel deployment (wasm rebuild). GitHub Actions already
deploy only from `main` and pull requests.

Existing files are kept when the stored capture is `final` and the upload is
partial, or when the same `final` flag applies and the stored log is longer. With
logs of the same length, the one whose review has looked at more decisions stays.

Environment variables (Vercel project settings):

| Variable | Purpose |
|----------|---------|
| `ARENA_CAPTURE_KEY` | Shared secret; clients send `x-capture-key` |
| `ARENA_CAPTURE_GH_TOKEN` | GitHub token with Contents read/write on this repo |
| `ARENA_CAPTURE_REPO` | Default `melnce/arena` |
| `ARENA_CAPTURE_BRANCH` | Default `captures` |

Missing key or token → `503`. Wrong key → `401`.

`GET /api/capture` is the way back, with the same key. Alone it answers `{"names": ["2026-12/<game_id>-<session_id>", …]}`
with every match on the branch (GitHub lists up to 1,000 files of a month). With `?name=…`, up to 25 times, it
answers `{"matches": […]}`. When the match history is opened, the client asks for the names and then for the matches
this device does not have, 20 at a time (`fetchOtherMatches` in `ui/src/captures.ts`). A match that is already there is
not asked for again, so a review made on another device later does not come over.

## Putting the upload key on a device

1. **One-time link:** open the site with `#capturekey=<key>` in the URL. The
   key is saved to `localStorage["svwb.captureKey"]` and stripped from the hash.
2. **Settings → Game uploads:** paste the key in **Upload key** and click **Save**.

Toggle **Upload my games** (default on). **Export games** downloads every stored
capture as one JSON file if upload is unavailable.

## Local server capture unchanged

Games played through `py/serve.py` still write under `results/games/` on the PC.
`reportFinishedGame` still POSTs to `http://127.0.0.1:8765/game`. When the local
server is used, the browser capture also records those bot plies with
`backend: "server"` in `bot_meta` — the same game may exist on the PC and on the
`captures` branch.
