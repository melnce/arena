# H0 own-kill reply floor (`ownkill`) — December 2026

## Harness

52 review + meta self-play decisions (`engine/tests/h0_speed_profile.rs`, same method as
`docs/research/h0-speed-2026-11.md`). Two interleaved wall-time passes per spec. Baseline:

`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256`

Reproduce: `cargo test --release -p arena-engine --test h0_speed_profile write_ownkill_measure -- --ignored --nocapture`

## At baseline budget

| `ownkill` | time ratio vs baseline | same-move agreement | checks / decision | kills found / decision |
|----------:|-----------------------:|--------------------:|--------------------:|-----------------------:|
| 50 | 1.120 | 0.885 | 436.54 | 192.04 |
| 80 | 1.175 | 0.750 | 470.48 | 221.83 |

Baseline mean wall: **325.4 ms/decision** (`nproc=4`).
