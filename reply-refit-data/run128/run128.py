"""Runbook 128 (bots thread, 2026-12-09): the reply-fidelity harness on data127's M'-vs-M' games.

Runs 24 shards of tools\\research\\reply_fidelity\\probe_reply.py in parallel (a random 32 000 of the 69 077 turn
boundaries of results\\run127\\data127.games.jsonl.gz, both seats, K=8), then analyze_reply.py over all shards.
Output: results\\run128\\reply128.s<i>.jsonl, reply128-summary.txt / .json. Exit 0 when every step succeeded.
"""
import os
import subprocess
import sys
import time

N = 24
PROBE = os.path.join("tools", "research", "reply_fidelity", "probe_reply.py")
ANALYZE = os.path.join("tools", "research", "reply_fidelity", "analyze_reply.py")
ARCHIVE = os.path.join("results", "run127", "data127.games.jsonl.gz")
SPECS = os.path.join("results", "run128", "specs128.json")
OUTDIR = os.path.join("results", "run128")
LEAF = "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12"


def log(msg):
    print(f"[run128 {time.strftime('%Y-%m-%d %H:%M:%S')}] {msg}", flush=True)


def main():
    outs = [os.path.join(OUTDIR, f"reply128.s{i}.jsonl") for i in range(N)]
    base = [sys.executable, PROBE, "--cards", "cards", "--archive", ARCHIVE, "--decks-dir", os.path.join("oracle", "decks"),
            "--specs", SPECS, "--leaf", LEAF, "--seat", "both", "-k", "8", "--sample", "32000", "--sample-seed", "128",
            "--shards", str(N)]
    log(f"starting {N} shards")
    t0 = time.time()
    procs = []
    for i in range(N):
        err = open(os.path.join(OUTDIR, f"reply128.s{i}.err"), "w")
        procs.append((subprocess.Popen(base + ["--shard", str(i), "--out", outs[i]], stdout=err, stderr=err), err))
    rcs = []
    for p, err in procs:
        rcs.append(p.wait())
        err.close()
    log(f"shards done in {time.time() - t0:.0f} s, exit codes {rcs}")
    if any(rcs):
        log("a shard failed: see results\\run128\\reply128.s<i>.err")
        return 1
    res = subprocess.run([sys.executable, ANALYZE, *outs, "--json-out", os.path.join(OUTDIR, "reply128-summary.json")],
                         capture_output=True, text=True)
    with open(os.path.join(OUTDIR, "reply128-summary.txt"), "w", encoding="utf-8") as f:
        f.write(res.stdout)
        f.write(res.stderr)
    print(res.stdout, flush=True)
    log(f"analyze exit {res.returncode}")
    return res.returncode


if __name__ == "__main__":
    sys.exit(main())
