"""Reference implementation of the policy network (numpy). `logits(model, g, who, last)` = one number per entry of `g.legal_engine()`; `acted(...)` = the context card for the next call. The engine's `pnet` must give the same numbers (1e-3)."""
import base64
import json

import numpy as np

KINDS = ["play", "attack", "leader", "evolve", "super", "engage", "fuse", "bonus_pp", "own", "opp", "card", "mode", "face", "confirm", "end_turn"]
NUM = 18
HAND_COST, HAND_FUSED, OWN, OPP, PP, OPP_LIFE = 99, 126, 153, 253, 43, 70  # places in the features of encoding 3
IDS_HAND, IDS_OPP_BOARD, IDS_OWN_BOARD = 0, 105, 110  # places in its ids


def load(path):
    m = json.load(open(path, encoding="utf-8"))
    assert m["version"] == "arena-policy-v1"
    a = {k: np.frombuffer(base64.b64decode(v["data"]), "<f2").astype(np.float32).reshape(v["shape"]) for k, v in m["arrays"].items()}
    m.update(a, vocab=np.array(m["vocab"], np.int64), mean=np.array(m["feat_mean"], np.float32), std=np.array(m["feat_std"], np.float32))
    m["zero"] = np.clip(-m["mean"] / m["std"], -5, 5)
    m["live"] = np.array([i not in set(m["dead_inputs"]) for i in range(961)])
    return m


def card_index(m, card):
    p = int(np.searchsorted(m["vocab"], card))
    return p if p < len(m["vocab"]) and m["vocab"][p] == card else 0


def position(m, g, who):
    """hidden state (h) of the position, and what the action rows need"""
    e = g.encode(who, 3)
    f, ids = np.array(e["features"], np.float32), [card_index(m, int(c)) for c in e["ids"]]
    h = m["b"].copy()
    for i in range(961):
        if f[i] != 0 and m["live"][i]:
            h += (np.clip((f[i] - m["mean"][i]) / m["std"][i], -5, 5) - m["zero"][i]) * m["f"][i]
    for z, zone in enumerate(m["zones"]):
        s = np.zeros(m["C"].shape[1], np.float32)
        for k in range(zone["count"]):
            c = ids[zone["id_offset"] + k]
            n = 1.0 if zone["hist_offset"] is None else f[zone["hist_offset"] + k]
            s += n * m["C"][c]
        h += s @ m["M"][z]
    h = np.maximum(h, 0)
    h = np.maximum(m["l2w"] @ h + m["l2b"], 0)
    return m["stw"] @ h + m["stb"], f, ids


def row(m, a, who, f, ids, last):
    """(kind, acting card, target card, 18 numbers) of one legal action in its neutral form"""
    k = next(iter(a))
    v, x, c1, c2 = a[k], [0.0] * NUM, 0, 0
    own, opp = (lambda s: f[OWN + 20 * s:OWN + 20 * s + 20]), (lambda s: f[OPP + 20 * s:OPP + 20 * s + 20])
    if k == "play":
        cost = f[HAND_COST + v["hand_pos"]]
        c1, x[0], x[1], x[2], x[3] = card_index(m, int(v["card"])), cost / 5, (f[PP] - cost) / 5, f[HAND_FUSED + v["hand_pos"]], float(f[PP] == cost)
    elif k == "fuse":
        c1, x[0] = ids[IDS_HAND + v["host_pos"]], f[HAND_COST + v["host_pos"]] / 5
    elif k == "attack":
        b = own(v["attacker_slot"])
        c1, x[4], x[5], x[6], x[7] = ids[IDS_OWN_BOARD + v["attacker_slot"]], b[0] / 5, b[1] / 5, float(b[3] or b[4]), b[8]
        if v["target"] == "leader":
            k, x[13], x[15] = "leader", b[0] / max(1.0, f[OPP_LIFE]), float(b[0] >= f[OPP_LIFE])
        else:
            q = opp(v["target"]["slot"])
            c2, x[8], x[9], x[12] = ids[IDS_OPP_BOARD + v["target"]["slot"]], q[0] / 5, q[1] / 5, q[5]
            x[10] = float((b[0] >= q[1] or b[8]) and not q[10])
            x[11] = float((q[0] >= b[1] or q[8]) and not b[10] and not b[4])
            x[13], x[14] = (b[0] - q[1]) / 5, (b[1] - q[0]) / 5
    elif k == "evolve":
        b = own(v["slot"])
        k, c1, x[4], x[5], x[16] = "super" if v["super"] else "evolve", ids[IDS_OWN_BOARD + v["slot"]], b[0] / 5, b[1] / 5, float(b[15] > 0)
    elif k == "engage":
        c1 = ids[IDS_OWN_BOARD + v["slot"]]
    elif k == "choose":
        o, c1 = v["option"], last
        if o == "leader":
            k = "face"
        elif "slot" in o:
            s = o["slot"]
            if "player" in o:
                mine = o["player"] == who
            else:
                mine = bool(ids[IDS_OWN_BOARD + s]) and not ids[IDS_OPP_BOARD + s]
            b = own(s) if mine else opp(s)
            k, c2 = ("own", ids[IDS_OWN_BOARD + s]) if mine else ("opp", ids[IDS_OPP_BOARD + s])
            x[8], x[9], x[12] = b[0] / 5, b[1] / 5, b[5]
        elif "card" in o:
            k, c2 = "card", card_index(m, int(o["card"]))
        else:
            k, x[17] = "mode", o["mode"] / 4 + 0.1
    elif k == "confirm":
        c1 = last
    elif k == "end_turn":
        x[1] = f[PP] / 5
    return KINDS.index(k), c1, c2, x


def logits(m, g, who, last):
    st, f, ids = position(m, g, who)
    out = []
    for a in g.legal_engine():
        k, c1, c2, x = row(m, a, who, f, ids, last)
        y = m["actw"] @ np.concatenate([m["kind"][k], m["C"][c1], m["C"][c2], np.array(x, np.float32)]) + m["actb"] + st
        y = np.maximum(m["o1w"] @ np.maximum(y, 0) + m["o1b"], 0)
        out.append(float(m["o2w"] @ y + m["o2b"][0]))
    return np.array(out)


def acted(m, g, who, a, last):
    """context card after action `a` (looked up BEFORE it is applied); 0 at the start of every own turn"""
    k = next(iter(a))
    ids = [card_index(m, int(c)) for c in g.encode(who, 3)["ids"]]
    if k == "play":
        return card_index(m, int(a[k]["card"]))
    if k in ("evolve", "engage"):
        return ids[IDS_OWN_BOARD + a[k]["slot"]]
    if k == "fuse":
        return ids[IDS_HAND + a[k]["host_pos"]]
    return last
