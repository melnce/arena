# Sweep `sweep122`

- tag: `sweep122`
- baseline: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- seed: 122
- engine: `3f5f2a6ecdb41ff05c25dd543323e32e1bb78f27`
- wall: 22554.6s
- stages: screen 6864.7s, final 15689.9s, summary 0.0s

## screen

| index | spec | rate | games | g/s vs baseline | decision |
|---|---:|---|---:|---|---|
| 1 | `h0:nodes=44000,horizon=3,k=11,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=1,kmin=4,kbatch=4` | 0.527 [0.484, 0.570] | 512 | 0.37 / 0.30 | finalist |
| 2 | `h0:nodes=52000,horizon=3,k=13,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=0.5,kmin=4,kbatch=4` | 0.486 [0.443, 0.530] | 512 | 0.42 / 0.30 | not in top 1 |
| 3 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=1,kmin=4,kbatch=4` | 0.461 [0.418, 0.504] | 512 | 0.43 / 0.30 | not in top 1 |

## final

final games per pair: 2 … 17 (after the screen's 2 games per pair)

| index | spec | main | reverse | pooled |
|---|---|---:|---:|---:|
| 1 | `h0:nodes=44000,horizon=3,k=11,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=1,kmin=4,kbatch=4` | 0.499 [0.483, 0.516] | 0.505 [0.483, 0.527] | 0.501 [0.488, 0.514] |

verdict: h0:nodes=44000,horizon=3,k=11,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=1,kmin=4,kbatch=4 coin flip — main 0.499 [0.483, 0.516], reverse 0.505 [0.483, 0.527], pooled 0.501 [0.488, 0.514] (not gated)

early stop: stopped after 3584/4096 main and 2048/2048 reverse games — not better, pooled < 0.51 settled at P = 1.000 (γ 0.02, thresholds 0.51)

best: h0:nodes=44000,horizon=3,k=11,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,kstop=1,kmin=4,kbatch=4 (coin flip)
