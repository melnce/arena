# Owner vs Max+bestof=2 replay (2026-12-13)

Investigation-only. See `docs/research/owner-games-bestof-2026-12-13.md`.

```bash
export CARGO_TARGET_DIR=/agent/repos/arena/target
cargo build --release --manifest-path tools/research/owner_games_bestof/Cargo.toml
./target/release/owner-games-bestof fidelity --games 1,2,3,4,5,6,7 --threads 4
./target/release/owner-games-bestof probe out/mismatch-g2.json --threads 1
node tools/research/owner_games_bestof/wasm_driver.mjs out/mismatch-g2.json
./target/release/owner-games-bestof score --games 1,2,6 --threads 4 --skip-plain
./target/release/owner-games-bestof thestae --games 1,2,3,4 --threads 4
```

Captures are copies from `origin/captures`. Commands write JSON under `out/`.
