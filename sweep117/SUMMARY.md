# Sweep `sweep117`

- tag: `sweep117`
- baseline: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- seed: 117
- engine: `d29ce32b1a641a9109157fe90b2b883c6927b914`
- wall: 19906.4s
- stages: screen 4885.1s, final 15021.4s, summary 0.0s

## screen

| index | spec | rate | games | g/s vs baseline | decision |
|---|---:|---|---:|---|---|
| 1 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,spreadpess=0.25` | 0.543 [0.500, 0.586] | 512 | 0.36 / 0.36 | finalist |
| 2 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,wargmax=1` | 0.475 [0.432, 0.518] | 512 | 0.38 / 0.36 | not in top 1 |

## final

final games per pair: 2 … 17 (after the screen's 2 games per pair)

| index | spec | main | reverse | pooled |
|---|---|---:|---:|---:|
| 1 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,spreadpess=0.25` | 0.497 [0.481, 0.513] | 0.518 [0.493, 0.542] | 0.503 [0.489, 0.517] |

verdict: h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,spreadpess=0.25 coin flip — main 0.497 [0.481, 0.513], reverse 0.518 [0.493, 0.542], pooled 0.503 [0.489, 0.517] (not gated)

early stop: stopped after 3584/4096 main and 1536/2048 reverse games — not better, pooled < 0.51 settled at P = 0.984 (γ 0.02, thresholds 0.51)

best: h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,spreadpess=0.25 (coin flip)
