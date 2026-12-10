# Sweep `sweep137`

- tag: `sweep137`
- baseline: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12`
- seed: 137
- engine: `7e036617fe7605fbb49f14d115ce6ffa6a7a11c5`
- wall: 8185.4s
- stages: screen 4483.6s, final 3701.7s, summary 0.0s

## screen

| index | spec | rate | games | g/s vs baseline | decision |
|---|---:|---|---:|---|---|
| 1 | `h0:nodes=12000,horizon=3,k=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=2,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12,hres=1200` | 0.488 [0.445, 0.532] | 512 | 0.21 / 0.27 | finalist |

## final

final games per pair: 2 … 17 (after the screen's 2 games per pair)

| index | spec | main | reverse | pooled |
|---|---|---:|---:|---:|
| 1 | `h0:nodes=12000,horizon=3,k=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=2,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12,hres=1200` | 0.473 [0.430, 0.516] | 0.461 [0.418, 0.504] | 0.467 [0.436, 0.497] |

verdict: h0:nodes=12000,horizon=3,k=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=2,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12,hres=1200 coin flip — main 0.473 [0.430, 0.516], reverse 0.461 [0.418, 0.504], pooled 0.467 [0.436, 0.497] (not gated)

early stop: stopped after 512/4096 main and 512/2048 reverse games — not better, pooled < 0.51 settled at P = 0.997 (γ 0.02, thresholds 0.51)

best: h0:nodes=12000,horizon=3,k=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=2,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12,hres=1200 (coin flip)
