#!/usr/bin/env python3
"""Local HTTP server: native-engine bot decisions for the web UI.

Stdlib only. Bind 127.0.0.1 by default. See docs/local-bot.md.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8765
DEFAULT_STRONG = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1,earlycap=7"
# Max is Full with mulldeals=512, roundw=96, endp=20, endcost=0.00005, endscreen=32.
DEFAULT_MAX = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=512,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1,earlycap=7"
DEFAULT_CHEAT = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v112"
DEFAULT_GAMES_DIR = "results/games"
DEFAULT_ORIGINS = (
    "https://arena-nu-one.vercel.app,"
    "http://localhost:5173,"
    "http://127.0.0.1:5173"
)


def repo_root() -> Path:
    """Same walk as `matchup.py`: repo root has `oracle/decks` and `cards/`."""
    here = Path(__file__).resolve().parent
    for d in (Path.cwd(), here, *here.parents):
        if (d / "oracle" / "decks").is_dir() and (d / "cards").is_dir():
            return d
    return Path.cwd()


def parse_deck_json(raw: object) -> dict[str, int]:
    """Client import shapes: `{id: count}` or `[ids]` — same as `matchup.py`."""
    if isinstance(raw, list):
        out: dict[str, int] = {}
        for item in raw:
            key = str(item)
            out[key] = out.get(key, 0) + 1
        return out
    if isinstance(raw, dict):
        out: dict[str, int] = {}
        for k, n in raw.items():
            try:
                count = int(n)
            except (TypeError, ValueError):
                continue
            if count <= 0:
                continue
            out[str(k)] = count
        return out
    raise ValueError("deck JSON must be {id: count} or [ids]")


def decode_deck(raw: object) -> dict[str, int]:
    """Accept a JSON string (UI position log) or an already-parsed object."""
    if isinstance(raw, str):
        raw = json.loads(raw)
    return parse_deck_json(raw)


def is_h0_variant(policy: str) -> bool:
    return policy == "h0" or policy.startswith("h0:")


_PLAN_FOLLOW_STRIP_KEYS = frozenset(
    {
        "bestof",
        "bestofk",
        "bestofre",
        "plans",
        "planw",
        "planin",
        "planoopen",
        "planhres",
        "rounds",
        "roundw",
        "roundp",
        "roundin",
        "roundshare",
        "roundn0",
        "roundk",
        "rounddrop",
        "roundeps",
        "roundsd",
        "roundgrow",
        "roundown",
        "roundavg",
        "endw",
        "endp",
        "endcost",
        "endsys",
        "endsd",
        "endnodes",
        "endcap",
        "planadapt",
        "planfirst",
        "planbonus",
        "planpol",
        "planpoln",
        "planpolk",
        "planvar",
        "planvarof",
        "planvarp",
        "planvarin",
        "planrace",
        "vardraw",
        "drawfirst",
        "planopen",
        "planbot",
        "roundline",
        "roundbot",
        "finbot",
        "mulldeals",
        "okcheck",
        "oknodes",
        "oknear",
        "endpk",
        "endabs",
        "endscreen",
        "endscreenn",
        "endearly",
        "earlycap",
        "lostrace",
        "rsync",
    }
)
_bestof_stripped_logged = False


def strip_bestof_keys(spec: str) -> str:
    """Drop plan-follow keys. Fresh-per-request policies cannot follow a plan.

    Strips `bestof*` (today's Max until this change) and `plans*` / `rounds*`
    (the served Max now). Search keys stay, including `nodes` / `beam` / `depth`.
    """
    spec = spec.strip()
    if spec == "h0" or not spec.startswith("h0:"):
        return spec
    kept: list[str] = []
    for part in spec[3:].split(","):
        part = part.strip()
        if not part:
            continue
        key = part.split("=", 1)[0]
        if key in _PLAN_FOLLOW_STRIP_KEYS:
            continue
        kept.append(part)
    return "h0" if not kept else "h0:" + ",".join(kept)


def maybe_log_bestof_stripped(original: str, stripped: str) -> None:
    global _bestof_stripped_logged
    if original == stripped or _bestof_stripped_logged:
        return
    _bestof_stripped_logged = True
    print(
        "bestof/plans/rounds stripped (serve.py fresh policy cannot follow a plan); "
        f"using {stripped}",
        flush=True,
    )


def h0_keys(policy: str) -> list[str]:
    if not is_h0_variant(policy) or policy == "h0":
        return []
    return [part.strip() for part in policy[3:].split(",") if part.strip()]


def has_info_all(policy: str) -> bool:
    return "info=all" in h0_keys(policy)


def effective_policy(requested: str, strong: str, cheat: str) -> str:
    if not is_h0_variant(requested):
        return requested
    return cheat if has_info_all(requested) else strong


def validate_cheat_spec(spec: str) -> None:
    if not is_h0_variant(spec):
        raise ValueError(f'--cheat must be an h0 variant, got "{spec}"')
    if not has_info_all(spec):
        raise ValueError(f'--cheat must include info=all in its keys, got "{spec}"')


def git_version(root: Path) -> str:
    try:
        out = subprocess.check_output(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=root,
            text=True,
            stderr=subprocess.DEVNULL,
        )
        rev = out.strip()
        return rev or "dev"
    except (OSError, subprocess.CalledProcessError):
        return "dev"


def parse_origins(raw: str) -> list[str]:
    return [part.strip() for part in raw.split(",") if part.strip()]


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def canonical_deck_json(deck: dict[str, int]) -> str:
    return json.dumps(deck, sort_keys=True, separators=(",", ":"))


def make_game_id(seed: int, deck_a: dict[str, int], deck_b: dict[str, int], first: str) -> str:
    blob = f"{canonical_deck_json(deck_a)}|{canonical_deck_json(deck_b)}|{first}"
    digest = hashlib.sha1(blob.encode("utf-8")).hexdigest()[:8]
    return f"{seed}-{digest}"


def resolve_games_dir(raw: str | None, disabled: bool, root: Path) -> Path | None:
    if disabled or raw is None:
        return None
    path = Path(raw)
    if not path.is_absolute():
        path = root / path
    return path


def _actions_len(payload: dict[str, Any]) -> int:
    actions = payload.get("actions")
    return len(actions) if isinstance(actions, list) else 0


def _load_game_file(path: Path) -> dict[str, Any] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    return data if isinstance(data, dict) else None


def _game_path(games_dir: Path, game_id: str, n: int) -> Path:
    if n <= 1:
        return games_dir / f"{game_id}.json"
    return games_dir / f"{game_id}-{n}.json"


def _existing_game_paths(games_dir: Path, game_id: str) -> list[Path]:
    paths: list[Path] = []
    n = 1
    while True:
        path = _game_path(games_dir, game_id, n)
        if not path.is_file():
            break
        paths.append(path)
        n += 1
    return paths


def _next_free_game_path(games_dir: Path, game_id: str) -> Path:
    n = 1
    while _game_path(games_dir, game_id, n).is_file():
        n += 1
    return _game_path(games_dir, game_id, n)


def _highest_open_game_path(games_dir: Path, game_id: str) -> Path | None:
    for path in reversed(_existing_game_paths(games_dir, game_id)):
        stored = _load_game_file(path)
        if stored is not None and not stored.get("final"):
            return path
    return None


def recorded_human_side(body: dict[str, Any]) -> str | None:
    human = body.get("humanSide") or body.get("human")
    return human if human in ("a", "b") else None


def _actions_match(a: Any, b: Any) -> bool:
    return json.dumps(a, sort_keys=True, separators=(",", ":")) == json.dumps(
        b, sort_keys=True, separators=(",", ":")
    )


def _step_body(step: dict[str, Any]) -> dict[str, Any]:
    return {k: v for k, v in step.items() if k not in ("value", "bot_value")}


def _resolve_ply_step(actions: list[Any], ply: int) -> dict[str, Any] | None:
    if ply >= len(actions):
        return None
    step = actions[ply]
    if not isinstance(step, dict):
        return None
    if "reseed" in step:
        for j in range(ply + 1, len(actions)):
            next_step = actions[j]
            if isinstance(next_step, dict) and "reseed" not in next_step:
                return next_step
        return None
    return step


def annotate_bot_values(
    record: dict[str, Any],
    pending: dict[int, tuple[Any, float | None]],
) -> None:
    """Attach stored bot root values to matching actions at the decision ply."""
    actions = record.get("actions")
    if not isinstance(actions, list) or not pending:
        return
    for ply, (act, val) in pending.items():
        if ply >= len(actions):
            continue
        step = _resolve_ply_step(actions, ply)
        if step is None:
            continue
        if not _actions_match(_step_body(step), act):
            continue
        if val is None:
            continue
        if "bot_value" in step or "value" in step:
            continue
        step["bot_value"] = val


def maybe_write_game(
    games_dir: Path | None,
    record: dict[str, Any],
    *,
    allow_equal: bool,
) -> None:
    """Write the capture file for `game_id` if the incoming log is long enough.

    `/bot` overwrites only when the new actions list is strictly longer.
    `/game` overwrites when it is at least as long. A stored `"final": true`
    plus a non-final write rolls over to `<game_id>-2.json`, `-3.json`, …
    without comparing lengths. `/game` finalises the highest-numbered file
    that is not yet final (creating one if none exists). IO errors are
    logged and swallowed so a capture failure never breaks a reply.
    """
    if games_dir is None:
        return
    game_id = str(record.get("game_id") or "")
    if not game_id:
        return
    try:
        games_dir.mkdir(parents=True, exist_ok=True)
        incoming_final = bool(record.get("final"))
        incoming = _actions_len(record)
        if incoming_final:
            path = _highest_open_game_path(games_dir, game_id)
            if path is None:
                path = _next_free_game_path(games_dir, game_id)
                path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
                return
        else:
            existing = _existing_game_paths(games_dir, game_id)
            if not existing:
                path = _game_path(games_dir, game_id, 1)
            else:
                latest = existing[-1]
                stored = _load_game_file(latest)
                if stored is not None and stored.get("final"):
                    path = _next_free_game_path(games_dir, game_id)
                    path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
                    return
                path = latest
        if path.is_file():
            stored = _load_game_file(path)
            if stored is not None:
                have = _actions_len(stored)
                if allow_equal:
                    if incoming < have:
                        return
                elif incoming <= have:
                    return
                for key in ("policy", "strong", "engine", "humanSide"):
                    if not record.get(key) and stored.get(key):
                        record[key] = stored[key]
        path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    except OSError as e:
        print(f"games write failed: {e}", flush=True)


class ServerContext:
    def __init__(
        self,
        db: Any,
        strong: str,
        cheat: str,
        origins: list[str],
        version: str,
        games_dir: Path | None = None,
    ) -> None:
        self.db = db
        self.strong = strong
        self.cheat = cheat
        self.origins = set(origins)
        self.version = version
        self.games_dir = games_dir
        self.lock = threading.Lock()
        self.bot_values: dict[str, dict[int, tuple[Any, float | None]]] = {}


def make_handler(ctx: ServerContext) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        server_version = "arena-local-bot/1"

        def log_message(self, fmt: str, *args: object) -> None:
            return

        def _origin(self) -> str | None:
            origin = self.headers.get("Origin")
            if origin and origin in ctx.origins:
                return origin
            return None

        def _send_cors(self) -> None:
            allowed = self._origin()
            if allowed:
                self.send_header("Access-Control-Allow-Origin", allowed)
            self.send_header("Access-Control-Allow-Headers", "content-type")

        def _write_json(self, code: int, payload: dict[str, Any]) -> None:
            body = json.dumps(payload).encode("utf-8")
            self.send_response(code)
            self._send_cors()
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def _error(self, code: int, message: str, extra: dict[str, Any] | None = None) -> None:
            payload: dict[str, Any] = {"error": message}
            if extra:
                payload.update(extra)
            self._write_json(code, payload)

        def do_OPTIONS(self) -> None:  # noqa: N802
            self.send_response(204)
            self._send_cors()
            self.end_headers()

        def do_GET(self) -> None:  # noqa: N802
            path = urlparse(self.path).path
            if path != "/health":
                self._error(404, "not found")
                return
            self._write_json(
                200,
                {
                    "ok": True,
                    "strong": ctx.strong,
                    "cheat": ctx.cheat,
                    "cpus": os.cpu_count(),
                    "version": ctx.version,
                },
            )

        def do_POST(self) -> None:  # noqa: N802
            path = urlparse(self.path).path
            if path not in ("/bot", "/game"):
                self._error(404, "not found")
                return
            try:
                length = int(self.headers.get("Content-Length") or "0")
            except ValueError:
                self._error(400, "invalid Content-Length")
                return
            try:
                raw = self.rfile.read(length)
                body = json.loads(raw.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as e:
                self._error(400, f"invalid JSON: {e}")
                return
            if not isinstance(body, dict):
                self._error(400, "body must be a JSON object")
                return
            with ctx.lock:
                if path == "/bot":
                    self._handle_bot(body)
                else:
                    self._handle_game(body)

        def _bot_line(
            self,
            policy: str,
            turn: int,
            t_ms: float,
            hash_ok: str,
            game_id: str | None,
        ) -> None:
            extra = f" game={game_id}" if game_id else ""
            print(
                f"bot policy={policy} turn={turn} ms={t_ms:.1f} hash={hash_ok}{extra}",
                flush=True,
            )

        def _handle_bot(self, body: dict[str, Any]) -> None:
            import arena

            game_id: str | None = None
            try:
                seed = int(body["seed"])
                bot_seed = int(body["botSeed"])
                first = str(body.get("first") or "coin")
                requested = str(body.get("policy") or "")
                if not requested:
                    raise ValueError("policy is required")
                deck_a = decode_deck(body["deckA"])
                deck_b = decode_deck(body["deckB"])
            except (KeyError, TypeError, ValueError) as e:
                self._error(400, str(e))
                return

            policy = effective_policy(requested, ctx.strong, ctx.cheat)
            game_id = make_game_id(seed, deck_a, deck_b, first)
            actions = body.get("actions") or []
            if not isinstance(actions, list):
                self._error(400, "actions must be a list")
                return
            hash_ok = "n/a"
            t_ms = 0.0
            turn = 0
            root_value: float | None = None
            try:
                game = arena.Game(ctx.db, seed, deck_a, deck_b, first)
                for i, step in enumerate(actions):
                    if not isinstance(step, dict):
                        raise ValueError(f"actions[{i}] must be an object")
                    if "reseed" in step:
                        game.reseed(int(step["reseed"]))
                    else:
                        apply_body = {
                            k: v
                            for k, v in step.items()
                            if k not in ("value", "bot_value")
                        }
                        game.apply(apply_body)
                turn = int(game.turn)
                server_hash = str(game.hash())
                client_hash = body.get("hash")
                if client_hash is not None and str(client_hash) != server_hash:
                    hash_ok = "mismatch"
                    self._bot_line(policy, turn, 0.0, hash_ok, game_id)
                    self._write_json(
                        409,
                        {
                            "error": "state hash mismatch",
                            "server": server_hash,
                            "client": str(client_hash),
                        },
                    )
                    return
                hash_ok = "ok"
                t0 = time.perf_counter()
                run_policy = strip_bestof_keys(policy)
                maybe_log_bestof_stripped(policy, run_policy)
                decided = game.bot_action_value(run_policy, bot_seed)
                t_ms = (time.perf_counter() - t0) * 1000.0
                if isinstance(decided, dict) and "action" in decided:
                    action = decided["action"]
                    root_value = decided.get("value")
                else:
                    action = decided
                    root_value = None
                ply = len(actions)
                stored_val = (
                    float(root_value) if isinstance(root_value, (int, float)) else None
                )
                ctx.bot_values.setdefault(game_id, {})[ply] = (action, stored_val)
            except arena.Illegal as e:
                self._bot_line(policy, turn, t_ms, hash_ok, game_id)
                self._error(400, str(e))
                return
            except ValueError as e:
                self._bot_line(policy, turn, t_ms, hash_ok, game_id)
                self._error(400, str(e))
                return
            except Exception as e:  # noqa: BLE001
                self._bot_line(policy, turn, t_ms, hash_ok, game_id)
                self._error(500, str(e))
                return

            capture: dict[str, Any] = {
                "v": 1,
                "game_id": game_id,
                "seed": seed,
                "deckA": deck_a,
                "deckB": deck_b,
                "first": first,
                "actions": actions,
                "policy": policy,
                "strong": ctx.strong,
                "engine": ctx.version,
                "updated": utc_now(),
                "final": False,
            }
            human_side = recorded_human_side(body)
            if human_side:
                capture["humanSide"] = human_side
            annotate_bot_values(capture, ctx.bot_values.get(game_id) or {})
            maybe_write_game(
                ctx.games_dir,
                capture,
                allow_equal=False,
            )
            self._bot_line(policy, turn, t_ms, hash_ok, game_id)
            reply: dict[str, Any] = {
                "action": action,
                "policy": policy,
                "ms": t_ms,
                "hash": server_hash,
            }
            if isinstance(root_value, (int, float)):
                reply["value"] = float(root_value)
            self._write_json(200, reply)

        def _handle_game(self, body: dict[str, Any]) -> None:
            try:
                seed = int(body["seed"])
                first = str(body.get("first") or "coin")
                deck_a = decode_deck(body["deckA"])
                deck_b = decode_deck(body["deckB"])
            except (KeyError, TypeError, ValueError) as e:
                self._error(400, str(e))
                return
            actions = body.get("actions") or []
            if not isinstance(actions, list):
                self._error(400, "actions must be a list")
                return
            winner = body.get("winner")
            if winner not in ("a", "b", None):
                self._error(400, "winner must be \"a\", \"b\", or null")
                return
            game_id = make_game_id(seed, deck_a, deck_b, first)
            requested = str(body.get("policy") or "")
            policy = effective_policy(requested, ctx.strong, ctx.cheat) if requested else ""
            finished = utc_now()
            capture: dict[str, Any] = {
                "v": 1,
                "game_id": game_id,
                "seed": seed,
                "deckA": deck_a,
                "deckB": deck_b,
                "first": first,
                "actions": actions,
                "policy": policy,
                "strong": ctx.strong,
                "engine": ctx.version,
                "updated": finished,
                "final": True,
                "winner": winner,
                "finished": finished,
            }
            human_side = recorded_human_side(body)
            if human_side:
                capture["humanSide"] = human_side
            annotate_bot_values(capture, ctx.bot_values.get(game_id) or {})
            maybe_write_game(
                ctx.games_dir,
                capture,
                allow_equal=True,
            )
            self._write_json(200, {"ok": True, "game_id": game_id})

    return Handler


def make_server(args: argparse.Namespace, db: Any | None = None) -> ThreadingHTTPServer:
    validate_cheat_spec(args.cheat)
    root = repo_root()
    cards = Path(args.cards) if args.cards else (root / "cards")
    if db is None:
        import arena

        db = arena.load_cards(str(cards))
    origins = parse_origins(args.origins)
    games_dir = resolve_games_dir(args.games_dir, args.no_games, root)
    if games_dir is not None:
        try:
            games_dir.mkdir(parents=True, exist_ok=True)
        except OSError as e:
            print(f"games-dir: {e}", flush=True)
    ctx = ServerContext(
        db=db,
        strong=args.strong,
        cheat=args.cheat,
        origins=origins,
        version=git_version(root),
        games_dir=games_dir,
    )
    handler = make_handler(ctx)
    httpd = ThreadingHTTPServer((args.host, int(args.port)), handler)
    httpd.arena_ctx = ctx  # type: ignore[attr-defined]
    return httpd


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(
        prog="py/serve.py",
        description=(
            "Serve native-engine bot decisions to the arena web UI on 127.0.0.1. "
            "The UI probes /health and POSTs the position log to /bot."
        ),
    )
    p.add_argument(
        "--host",
        default=DEFAULT_HOST,
        help="bind address (default: 127.0.0.1 — do not expose)",
    )
    p.add_argument("--port", type=int, default=DEFAULT_PORT, help="bind port (default: 8765)")
    p.add_argument(
        "--strong",
        default=DEFAULT_STRONG,
        help=f'spec used for every h0 / h0:… request (default: "{DEFAULT_STRONG}")',
    )
    p.add_argument(
        "--cheat",
        default=DEFAULT_CHEAT,
        help=(
            f'spec used for h0:… requests whose keys include info=all '
            f'(default: "{DEFAULT_CHEAT}")'
        ),
    )
    p.add_argument(
        "--origins",
        default=DEFAULT_ORIGINS,
        help="comma-separated CORS allow list",
    )
    p.add_argument(
        "--cards",
        default=None,
        help="cards/ directory or repo root (default: repo cards/ as matchup.py finds it)",
    )
    p.add_argument(
        "--games-dir",
        default=DEFAULT_GAMES_DIR,
        help=f"directory for captured vs-bot games (default: {DEFAULT_GAMES_DIR})",
    )
    p.add_argument(
        "--no-games",
        action="store_true",
        help="do not write captured games",
    )
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        httpd = make_server(args)
    except Exception as e:  # noqa: BLE001
        print(f"failed to start: {e}", file=sys.stderr)
        return 1
    host, port = httpd.server_address[:2]
    origins = parse_origins(args.origins)
    print(f"arena local bot server")
    print(f"  strong:   {args.strong}")
    print(f"  cheat:    {args.cheat}")
    print(f"  origins:  {', '.join(origins)}")
    games = "off" if args.no_games else args.games_dir
    print(f"  games:    {games}")
    print(f"  listening http://{host}:{port}/")
    print(
        "  Open the site in the same browser session. "
        "http://127.0.0.1 is a potentially-trustworthy origin, so the HTTPS "
        "site may call it; if a browser still blocks mixed content, run the "
        "UI with `npm run dev`."
    )
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("\nshutting down")
    finally:
        httpd.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
