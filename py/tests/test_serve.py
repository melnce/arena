"""HTTP tests for `py/serve.py` (in-process ThreadingHTTPServer)."""

from __future__ import annotations

import importlib.util
import json
import sys
import threading
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

import pytest

pytest.importorskip("arena")


def _repo_root() -> Path:
    here = Path(__file__).resolve()
    for d in here.parents:
        if (d / "cards").is_dir() and (d / "engine").is_dir():
            return d
    return Path.cwd()


def _load_serve():
    root = _repo_root()
    path = root / "py" / "serve.py"
    spec = importlib.util.spec_from_file_location("arena_serve", path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["arena_serve"] = mod
    spec.loader.exec_module(mod)
    return mod


serve = _load_serve()

DEFAULT_STRONG = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1,earlycap=7"


def _max_from_strong(strong: str) -> str:
    """Max is Full with mulldeals=512, roundw=96, endp=20, endcost=0.00005, endscreen=32."""
    repl = {
        "mulldeals": "512",
        "roundw": "96",
        "endp": "20",
        "endcost": "0.00005",
        "endscreen": "32",
    }
    parts = []
    for part in strong[3:].split(","):
        key, _, _val = part.partition("=")
        parts.append(f"{key}={repl[key]}" if key in repl else part)
    return "h0:" + ",".join(parts)


DEFAULT_MAX = _max_from_strong(DEFAULT_STRONG)
DEFAULT_CHEAT = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v112"
CHEAT_SPEC = "h0:nodes=200,info=all"


def test_default_strong_constant_and_parse_args(db, root: Path) -> None:
    assert serve.DEFAULT_STRONG == DEFAULT_STRONG
    assert serve.DEFAULT_MAX == DEFAULT_MAX
    args = serve.parse_args(["--cards", str(root / "cards"), "--no-games"])
    assert args.strong == DEFAULT_STRONG
    import arena

    decks = {"basic-forest": {str(k): int(v) for k, v in json.loads(
        (root / "oracle" / "decks" / "basic-forest.json").read_text(encoding="utf-8")
    ).items()}}
    stripped = serve.strip_bestof_keys(DEFAULT_STRONG)
    arena.Bot(stripped)
    arena.Bot(serve.strip_bestof_keys(DEFAULT_MAX))
    arena.matchup(db, decks, 0, 1, policy=stripped, threads=1)
    arena.matchup(db, decks, 0, 1, policy="h0:tkill=2000", threads=1)
    arena.matchup(db, decks, 0, 1, policy="h0:tkill=2000,tkroll=8", threads=1)
    arena.matchup(db, decks, 0, 1, policy="h0:hbcheck=2000", threads=1)


def test_default_cheat_constant_and_parse_args(db, root: Path) -> None:
    assert serve.DEFAULT_CHEAT == DEFAULT_CHEAT
    args = serve.parse_args(["--cards", str(root / "cards"), "--no-games"])
    assert args.cheat == DEFAULT_CHEAT
    import arena

    decks = {"basic-forest": {str(k): int(v) for k, v in json.loads(
        (root / "oracle" / "decks" / "basic-forest.json").read_text(encoding="utf-8")
    ).items()}}
    arena.matchup(db, decks, 0, 1, policy=DEFAULT_CHEAT, threads=1)


@pytest.mark.parametrize(
    ("requested", "expected"),
    [
        ("h0", "h0:nodes=16000"),
        ("h0:nodes=6000", "h0:nodes=16000"),
        ("h0:nodes=6000,info=all", CHEAT_SPEC),
        ("h0:info=all", CHEAT_SPEC),
        ("h0:info=open", "h0:nodes=16000"),
        ("h0:info=allx", "h0:nodes=16000"),
        ("random", "random"),
    ],
)
def test_effective_policy(requested: str, expected: str) -> None:
    assert serve.effective_policy(requested, "h0:nodes=16000", CHEAT_SPEC) == expected


def test_strip_bestof_keys_before_bot_action_value() -> None:
    """Fresh-per-request serve.py cannot follow a bestof / plans / rounds plan."""
    src = (Path(__file__).resolve().parents[1] / "serve.py").read_text(encoding="utf-8")
    assert "run_policy = strip_bestof_keys(policy)" in src
    assert "maybe_log_bestof_stripped(policy, run_policy)" in src
    assert (
        serve.strip_bestof_keys("h0:nodes=100,bestof=2,bestofk=8,bestofre=0,k=4")
        == "h0:nodes=100,k=4"
    )
    assert (
        serve.strip_bestof_keys(
            "h0:nodes=100,plans=8,planw=4,planin=12,planoopen=3,planhres=1600,"
            "rounds=2,roundw=8,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,"
            "roundn0=8,roundk=2.2,rounddrop=0.1,roundeps=0.3,roundsd=6,roundgrow=1,roundown=0.4,roundavg=3-4,endw=64,endp=4,endcost=0.002,endsys=0.3,endsd=40,endnodes=100,endcap=12,planadapt=1,roundline=1,planrace=1,vardraw=1,drawfirst=1,roundbot=h0-quick-v1,k=4"
        )
        == "h0:nodes=100,k=4"
    )
    assert serve.strip_bestof_keys("h0:nodes=100") == "h0:nodes=100"
    assert serve.strip_bestof_keys("h0") == "h0"
    assert serve.strip_bestof_keys("random") == "random"
    stripped = serve.strip_bestof_keys(DEFAULT_MAX)
    assert "bestof" not in stripped
    assert "plans=" not in stripped
    assert "rounds=" not in stripped
    assert "roundbot=" not in stripped
    assert "lostrace=" not in stripped
    assert "rsync=" not in stripped
    assert "vardraw=" not in stripped
    assert "drawfirst=" not in stripped
    assert "planopen=" not in stripped
    assert "earlycap=" not in stripped
    assert "trim=1" in stripped
    assert stripped == (
        "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,"
        "okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,"
        "oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,"
        "mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,"
        "xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,"
        "beam=12,depth=10,trim=1"
    )
    stripped_strong = serve.strip_bestof_keys(DEFAULT_STRONG)
    assert "plans=" not in stripped_strong
    assert "rounds=" not in stripped_strong
    assert "roundbot=" not in stripped_strong
    assert "roundown=" not in stripped_strong
    assert "roundk=" not in stripped_strong
    assert "planfirst=" not in stripped_strong
    assert "planvar=" not in stripped_strong
    assert "planvarof=" not in stripped_strong
    assert "planrace=" not in stripped_strong
    assert "vardraw=" not in stripped_strong
    assert "drawfirst=" not in stripped_strong
    assert "planopen=" not in stripped_strong
    assert "earlycap=" not in stripped_strong
    assert "roundeps=" not in stripped_strong
    assert "rounddrop=" not in stripped_strong
    assert "roundgrow=" not in stripped_strong
    assert "roundavg=" not in stripped_strong
    assert "mulldeals=" not in stripped_strong
    assert "endcap=" not in stripped_strong
    assert "endsd=" not in stripped_strong
    assert "endw=" not in stripped_strong
    assert "endnodes=" not in stripped_strong
    assert "endpk=" not in stripped_strong
    assert "endabs=" not in stripped_strong
    assert "endscreen=" not in stripped_strong
    assert "endscreenn=" not in stripped_strong
    assert "endearly=" not in stripped_strong
    assert "endcost=" not in stripped_strong
    assert "planbot=" not in stripped_strong
    assert "planpol=" not in stripped_strong
    assert "lostrace=" not in stripped_strong
    assert "rsync=" not in stripped_strong
    assert "trim=1" in stripped_strong
    assert stripped_strong == (
        "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,"
        "okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,"
        "oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,"
        "mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,"
        "xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,"
        "beam=12,depth=10,trim=1"
    )


def test_default_strong_parses_builtins_only() -> None:
    import arena

    bot = arena.Bot(DEFAULT_STRONG)
    printed = bot.spec()
    assert "h0-hand-v2" in printed
    assert "h0-quick-v9" in printed
    assert "h0-quick-v8" in printed
    assert "roundown=0.4" in printed
    assert "roundline=1" in printed
    assert "planfirst=1" in printed
    assert "planvar=3" in printed
    assert "planvarof=2" in printed
    assert "planvarin=60" in printed
    assert "planrace=1" in printed
    assert "vardraw=1" in printed
    assert "drawfirst=1" in printed
    assert "planpol=8" in printed
    assert "okcheck=32" in printed
    assert "endw=4096" in printed
    assert "endp=12" in printed
    assert "endcost=0.0002" in printed
    assert "endpk=8" in printed
    assert "roundavg=4-4" in printed
    assert "endcap=5" in printed
    assert "endsd=27" in printed
    assert "rounds=3" in printed
    assert "lostrace=1" in printed
    assert "trim=1" in printed
    assert "rsync=1" in printed
    for part in (
        p
        for p in DEFAULT_STRONG.split(",")
        if p.split("=", 1)[0] in ("endabs", "endscreen", "endearly")
    ):
        assert part in printed
    assert "planadapt=" not in printed
    assert "roundk" not in printed
    assert arena.Bot(printed).spec() == printed


def test_default_max_parses_builtins_only() -> None:
    import arena

    bot = arena.Bot(DEFAULT_MAX)
    printed = bot.spec()
    assert "h0-hand-v2" in printed
    assert "h0-quick-v9" in printed
    assert "h0-quick-v8" in printed
    assert "roundown=0.4" in printed
    assert "roundline=1" in printed
    assert "endw=4096" in printed
    assert "endp=20" in printed
    assert "endcost=0.00005" in printed
    assert "endpk=8" in printed
    assert "roundw=96" in printed
    assert "endscreen=32" in printed
    assert "roundavg=4-4" in printed
    assert "endcap=5" in printed
    assert "endsd=27" in printed
    assert "lostrace=1" in printed
    assert "trim=1" in printed
    assert "rsync=1" in printed
    for part in (
        p
        for p in DEFAULT_MAX.split(",")
        if p.split("=", 1)[0] in ("endabs", "endscreen", "endearly")
    ):
        assert part in printed
    assert "planfirst=1" in printed
    assert "planvar=3" in printed
    assert "planvarof=2" in printed
    assert "planrace=1" in printed
    assert "vardraw=1" in printed
    assert "drawfirst=1" in printed
    assert "planpol=8" in printed
    assert "okcheck=32" in printed
    assert "planadapt=" not in printed
    assert "roundk" not in printed
    assert arena.Bot(printed).spec() == printed


END_TURN_A = {"end_turn": {"player": "a"}}


def _end_turn_a() -> dict:
    return {"end_turn": {"player": "a"}}


def test_annotate_bot_values_single_candidate_end_turn() -> None:
    """A valued End Turn at ply 5 must not attach to an earlier identical step."""
    end2 = _end_turn_a()
    end5 = _end_turn_a()
    pending = {2: (end2, None), 5: (end5, 12.5)}
    record = {
        "actions": [
            {"play": {"card": "x", "player": "a"}},
            {"play": {"card": "y", "player": "b"}},
            end2,
            {"play": {"card": "z", "player": "a"}},
            {"play": {"card": "w", "player": "b"}},
            end5,
        ]
    }
    serve.annotate_bot_values(record, pending)
    assert "bot_value" not in record["actions"][2]
    assert record["actions"][5]["bot_value"] == 12.5


def test_annotate_bot_values_undo_replaces_ply() -> None:
    """After undo, only plies still in the log are annotated."""
    act3 = {"play": {"card": "c", "player": "a"}}
    act4 = {"attack": {"attacker": "1", "target": "2"}}
    pending = {3: (act3, 1.0), 4: (act4, 2.0)}
    record = {
        "actions": [
            {"play": {"card": "a", "player": "a"}},
            {"play": {"card": "b", "player": "b"}},
            {"play": {"card": "x", "player": "a"}},
            act3,
            act4,
            _end_turn_a(),
        ]
    }
    serve.annotate_bot_values(record, pending)
    assert record["actions"][3]["bot_value"] == 1.0
    assert record["actions"][4]["bot_value"] == 2.0
    assert "bot_value" not in record["actions"][5]
    assert 6 not in pending


def test_annotate_bot_values_reseed_at_ply() -> None:
    """A reseed at the stored ply attaches the value to the next action."""
    act = {"play": {"card": "after", "player": "a"}}
    pending = {2: (act, 3.0)}
    record = {
        "actions": [
            {"play": {"card": "a", "player": "a"}},
            {"play": {"card": "b", "player": "b"}},
            {"reseed": "42"},
            act,
        ]
    }
    serve.annotate_bot_values(record, pending)
    assert "bot_value" not in record["actions"][2]
    assert record["actions"][3]["bot_value"] == 3.0


def test_annotate_bot_values_mismatch_attaches_nothing() -> None:
    """A step body that differs from the stored action gets no value."""
    stored = {"play": {"card": "expected", "player": "a"}}
    pending = {2: (stored, 1.0)}
    record = {
        "actions": [
            {"play": {"card": "a", "player": "a"}},
            {"play": {"card": "b", "player": "b"}},
            {"play": {"card": "other", "player": "a"}},
        ]
    }
    serve.annotate_bot_values(record, pending)
    for step in record["actions"]:
        assert "bot_value" not in step


def _decks(root: Path) -> tuple[dict[str, int], dict[str, int]]:
    forest = json.loads((root / "oracle" / "decks" / "basic-forest.json").read_text())
    rune = json.loads((root / "oracle" / "decks" / "basic-rune.json").read_text())
    return serve.parse_deck_json(forest), serve.parse_deck_json(rune)


@pytest.fixture
def server(db, root: Path):
    args = serve.parse_args(
        [
            "--host",
            "127.0.0.1",
            "--port",
            "0",
            "--strong",
            "h0:nodes=16000",
            "--cards",
            str(root / "cards"),
            "--no-games",
        ]
    )
    httpd = serve.make_server(args, db=db)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    host, port = httpd.server_address[:2]
    yield f"http://{host}:{port}"
    httpd.shutdown()
    httpd.server_close()
    thread.join(timeout=2)


def _request(
    url: str,
    method: str = "GET",
    body: dict | None = None,
    origin: str | None = None,
    timeout: float = 180.0,
):
    data = None if body is None else json.dumps(body).encode("utf-8")
    headers = {}
    if data is not None:
        headers["Content-Type"] = "application/json"
    if origin is not None:
        headers["Origin"] = origin
    req = Request(url, data=data, headers=headers, method=method)
    try:
        with urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
            payload = json.loads(raw.decode("utf-8")) if raw else {}
            return resp.status, payload, dict(resp.headers)
    except HTTPError as e:
        raw = e.read()
        payload = json.loads(raw.decode("utf-8")) if raw else {}
        return e.code, payload, dict(e.headers)


def test_health_echoes_strong(server: str) -> None:
    status, payload, _ = _request(f"{server}/health")
    assert status == 200
    assert payload["ok"] is True
    assert payload["strong"] == "h0:nodes=16000"
    assert payload["cheat"] == DEFAULT_CHEAT
    assert payload["cpus"] is None or int(payload["cpus"]) >= 1
    assert payload["version"]


def _play_plies(db, root: Path, plies: int = 6, seed: int = 1):
    import arena

    deck_a, deck_b = _decks(root)
    game = arena.Game(db, seed, deck_a, deck_b, "a")
    actions = []
    for i in range(plies):
        act = game.bot_action("first-legal", seed + i)
        actions.append(act)
        game.apply(act)
    return game, actions, deck_a, deck_b


def test_bot_cheat_uses_cheat_spec(db, root: Path) -> None:
    httpd, thread, url = _start_server(
        db,
        root,
        ["--no-games", "--cheat", CHEAT_SPEC],
    )
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root)
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "policy": "h0:nodes=6000,info=all",
                "botSeed": "99",
                "hash": str(game.hash()),
            },
        )
        assert status == 200, payload
        assert payload["policy"] == CHEAT_SPEC
    finally:
        _stop_server(httpd, thread)


def test_cheat_without_info_all_fails(db, root: Path) -> None:
    args = serve.parse_args(
        ["--cards", str(root / "cards"), "--no-games", "--cheat", "h0:nodes=200"]
    )
    with pytest.raises(ValueError, match="info=all"):
        serve.make_server(args, db=db)


def test_bot_h0_uses_strong_and_matches_hash(server: str, db, root: Path) -> None:
    game, actions, deck_a, deck_b = _play_plies(db, root)
    client_hash = str(game.hash())
    legal = game.legal()
    status, payload, _ = _request(
        f"{server}/bot",
        method="POST",
        body={
            "seed": "1",
            "deckA": json.dumps(deck_a),
            "deckB": json.dumps(deck_b),
            "first": "a",
            "actions": actions,
            "policy": "h0",
            "botSeed": "99",
            "hash": client_hash,
        },
    )
    assert status == 200, payload
    assert payload["policy"] == "h0:nodes=16000"
    assert payload["hash"] == client_hash
    assert payload["action"] in legal
    assert payload["ms"] >= 0


def test_bot_wrong_hash_is_409(server: str, db, root: Path) -> None:
    game, actions, deck_a, deck_b = _play_plies(db, root)
    client_hash = str(game.hash())
    status, payload, _ = _request(
        f"{server}/bot",
        method="POST",
        body={
            "seed": "1",
            "deckA": json.dumps(deck_a),
            "deckB": json.dumps(deck_b),
            "first": "a",
            "actions": actions,
            "policy": "h0",
            "botSeed": "99",
            "hash": "0",
        },
    )
    assert status == 409
    assert payload["error"] == "state hash mismatch"
    assert payload["server"] == client_hash
    assert payload["client"] == "0"


def test_bot_random_passes_through(server: str, db, root: Path) -> None:
    game, actions, deck_a, deck_b = _play_plies(db, root)
    status, payload, _ = _request(
        f"{server}/bot",
        method="POST",
        body={
            "seed": "1",
            "deckA": json.dumps(deck_a),
            "deckB": json.dumps(deck_b),
            "first": "a",
            "actions": actions,
            "policy": "random",
            "botSeed": "7",
            "hash": str(game.hash()),
        },
    )
    assert status == 200, payload
    assert payload["policy"] == "random"
    assert payload["action"] in game.legal()


def test_reseed_step_replays(server: str, db, root: Path) -> None:
    import arena

    deck_a, deck_b = _decks(root)
    seed = 1
    game = arena.Game(db, seed, deck_a, deck_b, "a")
    actions = []
    for i in range(2):
        act = game.bot_action("first-legal", seed + i)
        actions.append(act)
        game.apply(act)
    game.reseed(42)
    actions.append({"reseed": "42"})
    for i in range(2):
        act = game.bot_action("first-legal", seed + 10 + i)
        actions.append(act)
        game.apply(act)
    expected = str(game.hash())
    status, payload, _ = _request(
        f"{server}/bot",
        method="POST",
        body={
            "seed": "1",
            "deckA": json.dumps(deck_a),
            "deckB": json.dumps(deck_b),
            "first": "a",
            "actions": actions,
            "policy": "first-legal",
            "botSeed": "3",
            "hash": expected,
        },
    )
    assert status == 200, payload
    assert payload["hash"] == expected
    check = arena.Game(db, seed, deck_a, deck_b, "a")
    for step in actions:
        if "reseed" in step:
            check.reseed(int(step["reseed"]))
        else:
            check.apply(step)
    assert str(check.hash()) == expected


def test_unknown_policy_is_400(server: str, db, root: Path) -> None:
    game, actions, deck_a, deck_b = _play_plies(db, root, plies=1)
    status, payload, _ = _request(
        f"{server}/bot",
        method="POST",
        body={
            "seed": "1",
            "deckA": json.dumps(deck_a),
            "deckB": json.dumps(deck_b),
            "first": "a",
            "actions": actions,
            "policy": "no-such-policy",
            "botSeed": "1",
            "hash": str(game.hash()),
        },
    )
    assert status == 400
    assert "no-such-policy" in payload["error"]


def test_cors_origin_allow_list(server: str) -> None:
    allowed = "http://localhost:5173"
    denied = "https://evil.example"
    _, _, good_headers = _request(f"{server}/health", origin=allowed)
    _, _, bad_headers = _request(f"{server}/health", origin=denied)
    allow_keys = [k for k in good_headers if k.lower() == "access-control-allow-origin"]
    deny_keys = [k for k in bad_headers if k.lower() == "access-control-allow-origin"]
    assert allow_keys
    assert good_headers[allow_keys[0]] == allowed
    assert not deny_keys


def _start_server(db, root: Path, extra: list[str]):
    args = serve.parse_args(
        [
            "--host",
            "127.0.0.1",
            "--port",
            "0",
            "--strong",
            "h0:nodes=16000",
            "--cards",
            str(root / "cards"),
            *extra,
        ]
    )
    httpd = serve.make_server(args, db=db)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    host, port = httpd.server_address[:2]
    return httpd, thread, f"http://{host}:{port}"


def _stop_server(httpd, thread) -> None:
    httpd.shutdown()
    httpd.server_close()
    thread.join(timeout=2)


def test_bot_writes_game_and_longer_log_wins(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=2)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "policy": "first-legal",
                "botSeed": "3",
                "hash": str(game.hash()),
            },
        )
        assert status == 200, payload
        path = games / f"{gid}.json"
        assert path.is_file()
        first = json.loads(path.read_text())
        assert first["game_id"] == gid
        assert first["final"] is False
        assert first["actions"] == actions
        assert first["policy"] == "first-legal"
        shorter = actions[:1]
        status, _, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": shorter,
                "policy": "first-legal",
                "botSeed": "4",
            },
        )
        assert status == 200
        mid = json.loads(path.read_text())
        assert mid["actions"] == actions
        game2, longer, _, _ = _play_plies(db, root, plies=4)
        status, _, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": longer,
                "policy": "first-legal",
                "botSeed": "5",
                "hash": str(game2.hash()),
            },
        )
        assert status == 200
        last = json.loads(path.read_text())
        assert last["actions"] == longer
    finally:
        _stop_server(httpd, thread)


def test_post_game_sets_final_and_winner(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=3)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions[:2],
                "policy": "first-legal",
                "botSeed": "3",
            },
        )
        status, payload, _ = _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "winner": "a",
            },
        )
        assert status == 200, payload
        assert payload["ok"] is True
        assert payload["game_id"] == gid
        rec = json.loads((games / f"{gid}.json").read_text())
        assert rec["final"] is True
        assert rec["winner"] == "a"
        assert rec["finished"]
        assert rec["actions"] == actions
        assert rec.get("humanSide") is None
        stale = _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions[:1],
                "winner": "b",
            },
        )
        assert stale[0] == 200
        rec2 = json.loads((games / f"{gid}.json").read_text())
        assert rec2["winner"] == "a"
        assert rec2["actions"] == actions
    finally:
        _stop_server(httpd, thread)


def test_no_games_writes_nothing(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games), "--no-games"])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=2)
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "policy": "first-legal",
                "botSeed": "3",
                "hash": str(game.hash()),
            },
        )
        assert status == 200, payload
        _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "winner": None,
            },
        )
        assert not games.exists() or not any(games.glob("*.json"))
    finally:
        _stop_server(httpd, thread)


def test_bot_after_final_rolls_over_and_keeps_winner(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=3)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions[:2],
                "policy": "first-legal",
                "botSeed": "3",
            },
        )
        _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "winner": "a",
            },
        )
        first_path = games / f"{gid}.json"
        first = json.loads(first_path.read_text())
        assert first["final"] is True
        assert first["winner"] == "a"
        first_text = first_path.read_text()
        rematch, rematch_actions, _, _ = _play_plies(db, root, plies=2)
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": rematch_actions,
                "policy": "first-legal",
                "botSeed": "9",
                "hash": str(rematch.hash()),
            },
        )
        assert status == 200, payload
        second = games / f"{gid}-2.json"
        assert second.is_file()
        rec2 = json.loads(second.read_text())
        assert rec2["final"] is False
        assert rec2["actions"] == rematch_actions
        assert rec2["game_id"] == gid
        assert first_path.read_text() == first_text
        assert json.loads(first_path.read_text())["winner"] == "a"
        assert not (games / f"{gid}-3.json").exists()
    finally:
        _stop_server(httpd, thread)


def test_game_after_rollover_finalises_second_file(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=3)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions[:2],
                "policy": "first-legal",
                "botSeed": "3",
            },
        )
        _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "winner": "b",
            },
        )
        rematch, rematch_actions, _, _ = _play_plies(db, root, plies=4)
        _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": rematch_actions[:2],
                "policy": "first-legal",
                "botSeed": "11",
            },
        )
        status, payload, _ = _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": rematch_actions,
                "winner": "a",
            },
        )
        assert status == 200, payload
        first = json.loads((games / f"{gid}.json").read_text())
        second = json.loads((games / f"{gid}-2.json").read_text())
        assert first["final"] is True
        assert first["winner"] == "b"
        assert first["actions"] == actions
        assert second["final"] is True
        assert second["winner"] == "a"
        assert second["actions"] == rematch_actions
        assert second["finished"]
        assert payload["game_id"] == gid
    finally:
        _stop_server(httpd, thread)


def test_games_dir_write_failure_still_replies(db, root: Path, tmp_path: Path) -> None:
    blocked = tmp_path / "not-a-dir"
    blocked.write_text("file", encoding="utf-8")
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(blocked)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=2)
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "policy": "first-legal",
                "botSeed": "3",
                "hash": str(game.hash()),
            },
        )
        assert status == 200, payload
        assert payload["action"]
    finally:
        _stop_server(httpd, thread)


def test_game_persists_human_side(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=3)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        status, payload, _ = _request(
            f"{url}/game",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "winner": "b",
                "humanSide": "b",
            },
        )
        assert status == 200, payload
        rec = json.loads((games / f"{gid}.json").read_text())
        assert rec["humanSide"] == "b"
        assert rec["winner"] == "b"
    finally:
        _stop_server(httpd, thread)


def test_bot_records_root_value_on_next_capture(db, root: Path, tmp_path: Path) -> None:
    games = tmp_path / "games"
    httpd, thread, url = _start_server(db, root, ["--games-dir", str(games)])
    try:
        game, actions, deck_a, deck_b = _play_plies(db, root, plies=2)
        gid = serve.make_game_id(1, deck_a, deck_b, "a")
        status, payload, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": actions,
                "policy": "h0",
                "botSeed": "99",
                "hash": str(game.hash()),
                "humanSide": "a",
            },
        )
        assert status == 200, payload
        action = payload["action"]
        assert action
        if "value" in payload:
            assert isinstance(payload["value"], (int, float))
        first = json.loads((games / f"{gid}.json").read_text())
        assert first["humanSide"] == "a"
        game.apply(action)
        longer = [*actions, action]
        status, payload2, _ = _request(
            f"{url}/bot",
            method="POST",
            body={
                "seed": "1",
                "deckA": json.dumps(deck_a),
                "deckB": json.dumps(deck_b),
                "first": "a",
                "actions": longer,
                "policy": "h0",
                "botSeed": "100",
                "hash": str(game.hash()),
                "humanSide": "a",
            },
        )
        assert status == 200, payload2
        rec = json.loads((games / f"{gid}.json").read_text())
        stored = rec["actions"][-1]
        if "value" in payload:
            assert stored.get("bot_value") == payload["value"]
    finally:
        _stop_server(httpd, thread)
