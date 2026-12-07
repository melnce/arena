# Sweep `sweep120`

- tag: `sweep120`
- baseline: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- seed: 120
- engine: `4a5319d9272f066578f4c439d1b10839770074d5`
- wall: 15639.3s
- stages: screen 7278.3s, final 8360.9s, summary 0.0s

## screen

| index | spec | rate | games | g/s vs baseline | decision |
|---|---:|---|---:|---|---|
| 3 | `h0:nodes=37395,horizon=3,k=9,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,obeam=2,okillskip=1` | 0.512 [0.468, 0.555] | 512 | 0.37 / 0.35 | finalist |
| 1 | `h0:nodes=61394,horizon=3,k=15,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,oppick=greedy` | 0.479 [0.436, 0.522] | 512 | 0.34 / 0.35 | not in top 1 |
| 2 | `h0:nodes=64148,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,oppick=greedy,obeam=2,okillskip=1` | 0.453 [0.411, 0.496] | 512 | 0.35 / 0.35 | skipped: interval high 0.50 < 0.50 |

## final

final games per pair: 2 … 17 (after the screen's 2 games per pair)

| index | spec | main | reverse | pooled |
|---|---|---:|---:|---:|
| 3 | `h0:nodes=37395,horizon=3,k=9,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,obeam=2,okillskip=1` | 0.496 [0.474, 0.518] | 0.492 [0.462, 0.523] | 0.495 [0.477, 0.512] |

verdict: h0:nodes=37395,horizon=3,k=9,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,obeam=2,okillskip=1 coin flip — main 0.496 [0.474, 0.518], reverse 0.492 [0.462, 0.523], pooled 0.495 [0.477, 0.512] (not gated)

early stop: stopped after 2048/4096 main and 1024/2048 reverse games — not better, pooled < 0.51 settled at P = 0.992 (γ 0.02, thresholds 0.51)

best: h0:nodes=37395,horizon=3,k=9,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,obeam=2,okillskip=1 (coin flip)
