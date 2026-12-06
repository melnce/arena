# Sweep `sweep116`

- tag: `sweep116`
- baseline: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- seed: 116
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`
- wall: 8970.7s
- stages: screen 4836.9s, final 4133.8s, summary 0.0s

## screen

| index | spec | rate | games | g/s vs baseline | decision |
|---|---:|---|---:|---|---|
| 2 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run116/leaf116rq.json,mull=leaf,mulls=256` | 0.529 [0.486, 0.572] | 512 | 0.35 / 0.37 | finalist |
| 1 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run116/leaf116q.json,mull=leaf,mulls=256` | 0.514 [0.470, 0.557] | 512 | 0.40 / 0.37 | not in top 1 |

## final

final games per pair: 2 … 17 (after the screen's 2 games per pair)

| index | spec | main | reverse | pooled |
|---|---|---:|---:|---:|
| 2 | `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run116/leaf116rq.json,mull=leaf,mulls=256` | 0.485 [0.455, 0.516] | 0.490 [0.447, 0.533] | 0.487 [0.462, 0.512] |

verdict: h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run116/leaf116rq.json,mull=leaf,mulls=256 coin flip — main 0.485 [0.455, 0.516], reverse 0.490 [0.447, 0.533], pooled 0.487 [0.462, 0.512] (not gated)

early stop: stopped after 1024/4096 main and 512/2048 reverse games — not better, pooled < 0.51 settled at P = 0.981 (γ 0.02, thresholds 0.51)

best: h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run116/leaf116rq.json,mull=leaf,mulls=256 (coin flip)
