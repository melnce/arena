#!/usr/bin/env bash
# Interleaved A/B: sweep baseline vs lever suffixes on the 52-case harness (threads=1).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
cargo test --release -p arena-engine --test h0_speed_profile write_lever_ab_artifact -- --ignored --nocapture 2>&1 | tail -n 40