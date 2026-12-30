//! Thin WASM wrapper. The JS API is JSON-neutral — see `docs/engine-api.md`.
//!
//! JSON strings (not `serde-wasm-bindgen`) so the client speaks the same
//! NeutralAction / CanonicalState JSON as `arena-trace` / `arena-replay`.

use wasm_bindgen::prelude::*;

#[cfg(all(target_arch = "wasm32", target_feature = "atomics"))]
compile_error!("fastalloc requires a single-threaded WASM build (no target_feature = \"atomics\")");

#[cfg(any(target_arch = "wasm32", test))]
mod fastalloc;
#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOC: fastalloc::FastAlloc = fastalloc::FastAlloc::new();

mod bestof;
mod bundle;
mod inner;
mod job;
mod plans;
mod ser;

use crate::inner::GameInner;

#[wasm_bindgen]
pub struct Game {
    pub(crate) inner: GameInner,
}

#[wasm_bindgen]
impl Game {
    /// `seed` is a JS number, bigint, or decimal string.
    /// `boundary_deaths` is `"rulebook"` (default) or `"as_recorded"` (E47
    /// recording switch: turn passes, then 0-defense deaths settle).
    #[wasm_bindgen(constructor)]
    pub fn new(
        seed: JsValue,
        deck_a: String,
        deck_b: String,
        first: String,
        boundary_deaths: Option<String>,
    ) -> Result<Game, JsValue> {
        let seed = seed_from_js(&seed)?;
        let inner = match boundary_deaths.as_deref() {
            None | Some("") | Some("rulebook") => GameInner::new(seed, &deck_a, &deck_b, &first),
            other => GameInner::with_opts(seed, &deck_a, &deck_b, &first, other),
        };
        inner.map(|inner| Game { inner }).map_err(JsValue::from)
    }

    /// `"rulebook"` or `"as_recorded"` — turn-boundary death order for this game.
    #[wasm_bindgen(js_name = boundaryDeaths)]
    pub fn boundary_deaths(&self) -> String {
        self.inner.boundary_deaths().to_string()
    }

    pub fn legal(&self) -> Result<String, JsValue> {
        self.inner.legal().map_err(JsValue::from)
    }

    pub fn apply(&mut self, action: String) -> Result<String, JsValue> {
        self.inner.apply(&action).map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = applyEngineAction)]
    pub fn apply_engine_action(&mut self, action: String) -> Result<String, JsValue> {
        self.inner
            .apply_engine_action(&action)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = engineActionToNeutral)]
    pub fn engine_action_to_neutral(&self, action: String) -> Result<String, JsValue> {
        self.inner
            .engine_action_to_neutral(&action)
            .map_err(JsValue::from)
    }

    pub fn snapshot(&self) -> Result<String, JsValue> {
        self.inner.snapshot().map_err(JsValue::from)
    }

    pub fn full(&self) -> Result<String, JsValue> {
        self.inner.full().map_err(JsValue::from)
    }

    pub fn hash(&self) -> String {
        self.inner.hash()
    }

    pub fn phase(&self) -> String {
        self.inner.phase()
    }

    #[wasm_bindgen(js_name = clone)]
    pub fn js_clone(&self) -> Game {
        Game {
            inner: self.inner.clone(),
        }
    }

    pub fn acting(&self) -> String {
        self.inner.acting()
    }

    pub fn active(&self) -> String {
        self.inner.active()
    }

    pub fn turn(&self) -> u32 {
        self.inner.turn()
    }

    /// `"a"` / `"b"`, or `null` when the match is not over.
    pub fn winner(&self) -> JsValue {
        match self.inner.winner() {
            Some(s) => JsValue::from_str(&s),
            None => JsValue::NULL,
        }
    }

    /// One `NeutralAction` JSON for the acting player.
    #[wasm_bindgen(js_name = botAction)]
    pub fn bot_action(&self, policy: String, seed: JsValue) -> Result<String, JsValue> {
        let seed = seed_from_js(&seed)?;
        self.inner.bot_action(&policy, seed).map_err(JsValue::from)
    }

    /// Value-net evaluation from a JSON model (current position, acting seat).
    #[wasm_bindgen(js_name = valueFromJson)]
    pub fn value_from_json(&self, model_json: String) -> Result<f32, JsValue> {
        self.inner
            .value_from_json(&model_json)
            .map_err(JsValue::from)
    }

    /// Policy-network logits from a JSON model (one number per engine legal).
    #[wasm_bindgen(js_name = policyLogitsFromJson)]
    pub fn policy_logits_from_json(
        &self,
        model_json: String,
        last: u32,
    ) -> Result<Vec<f32>, JsValue> {
        self.inner
            .policy_logits(&model_json, last)
            .map_err(JsValue::from)
    }

    /// `pnet=` choose with a JSON model. Same seed as native `H0::choose`.
    #[wasm_bindgen(js_name = pnetChoose)]
    pub fn pnet_choose(
        &self,
        model_json: String,
        pk: u32,
        seed: JsValue,
    ) -> Result<String, JsValue> {
        let seed = seed_from_js(&seed)?;
        self.inner
            .pnet_choose(&model_json, pk, seed)
            .map_err(JsValue::from)
    }

    /// Inject a JSON model into an h0 spec (no `pnet=` file). Returns `{action, value}`.
    /// Extra keys stay off the spec so parse does not demand a nested `pnet=` path.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = pnetInjectChoose)]
    pub fn pnet_inject_choose(
        &self,
        model_json: String,
        spec: String,
        seed: JsValue,
        pk: u32,
        planpol: u32,
        planpoln: u32,
        planpolk: u32,
    ) -> Result<String, JsValue> {
        let seed = seed_from_js(&seed)?;
        self.inner
            .pnet_inject_choose(&model_json, &spec, seed, pk, planpol, planpoln, planpolk)
            .map_err(JsValue::from)
    }

    /// `HandCardInfo[]` JSON for `player` (`"a"` / `"b"`).
    #[wasm_bindgen(js_name = handInfo)]
    pub fn hand_info(&self, player: String) -> Result<String, JsValue> {
        self.inner.hand_info(&player).map_err(JsValue::from)
    }

    /// `BoardCardInfo[]` JSON for `player` (`"a"` / `"b"`). Occupied slots only.
    #[wasm_bindgen(js_name = boardInfo)]
    pub fn board_info(&self, player: String) -> Result<String, JsValue> {
        self.inner.board_info(&player).map_err(JsValue::from)
    }

    /// `PlayerInfo` JSON for `player` (`"a"` / `"b"`): evolve / super unlock.
    #[wasm_bindgen(js_name = playerInfo)]
    pub fn player_info(&self, player: String) -> Result<String, JsValue> {
        self.inner.player_info(&player).map_err(JsValue::from)
    }

    /// `ModeChoiceInfo` JSON while a mode choice is open; `null` otherwise.
    #[wasm_bindgen(js_name = modeChoiceInfo)]
    pub fn mode_choice_info(&self) -> Result<String, JsValue> {
        self.inner.mode_choice_info().map_err(JsValue::from)
    }

    /// `endpts_phase` (0..4) for `player` (`"a"` / `"b"`), or the acting seat.
    #[wasm_bindgen(js_name = endptsPhase)]
    pub fn endpts_phase(&self, player: Option<String>) -> Result<u8, JsValue> {
        self.inner
            .endpts_phase_for(player.as_deref())
            .map_err(JsValue::from)
    }

    /// Replace the live RNG. Canonical `hash` is unchanged.
    pub fn reseed(&mut self, seed: JsValue) -> Result<(), JsValue> {
        let seed = seed_from_js(&seed)?;
        self.inner.reseed(seed);
        Ok(())
    }

    #[wasm_bindgen(js_name = debugGrantCantAttackLeader)]
    pub fn debug_grant_cant_attack_leader(
        &mut self,
        player: String,
        slot: u8,
    ) -> Result<(), JsValue> {
        self.inner
            .debug_grant_cant_attack_leader(&player, slot)
            .map_err(JsValue::from)
    }
}

/// JSON array of policy names the client can put in a selector.
#[wasm_bindgen(js_name = botPolicies)]
pub fn bot_policies() -> String {
    crate::inner::bot_policies_json()
}

#[wasm_bindgen(js_name = cardText)]
pub fn card_text(id: String) -> Result<String, JsValue> {
    crate::bundle::card_text(&id).map_err(JsValue::from)
}

#[wasm_bindgen(js_name = bundleInfo)]
pub fn bundle_info() -> String {
    crate::bundle::bundle_info()
}

#[wasm_bindgen]
pub fn version() -> String {
    crate::bundle::version().to_string()
}

/// Seeded tiny policy model (`h=16,e=8,m=12,a=10,o=6`) for tests.
#[wasm_bindgen(js_name = randomPolicyJson)]
pub fn random_policy_json_tiny(seed: u32) -> String {
    arena_engine::random_policy_json(u64::from(seed), 16, 8, 12, 10, 6, 32, 4)
}

/// Seeded residual encoding-3 model (`hidden`, `n_zones`, `emb_dim`) for stack tests.
#[wasm_bindgen(js_name = randomResidualJson)]
pub fn random_residual_json_wasm(seed: u32, hidden: u32, n_zones: u32, emb_dim: u32) -> String {
    arena_engine::random_residual_json(
        u64::from(seed),
        hidden as usize,
        n_zones as usize,
        emb_dim as usize,
    )
}

/// simd128 vs scalar of `accumulate` (hidden 7/8/32/64/65, lists of 0/1/300).
#[wasm_bindgen(js_name = accumulateSimdMatchesScalar)]
pub fn accumulate_simd_matches_scalar() -> bool {
    use arena_engine::{accumulate_hidden, accumulate_hidden_scalar};
    for hidden in [7usize, 8, 32, 64, 65] {
        for n in [0usize, 1, 300] {
            let cols: Vec<f32> = (0..n.max(1) * hidden)
                .map(|i| ((i as i32 % 17) - 8) as f32 * 0.125)
                .collect();
            let items: Vec<(u32, f32)> = (0..n)
                .map(|i| ((i % n.max(1)) as u32, ((i as i32 % 9) - 4) as f32 * 0.25))
                .collect();
            let mut scalar = vec![0.5f32; hidden];
            accumulate_hidden_scalar(&mut scalar, &items, &cols);
            let mut dispatch = vec![0.5f32; hidden];
            accumulate_hidden(&mut dispatch, &items, &cols);
            if scalar
                .iter()
                .zip(dispatch.iter())
                .any(|(a, b)| a.to_bits() != b.to_bits())
            {
                return false;
            }
        }
    }
    true
}

pub(crate) fn seed_from_js(seed: &JsValue) -> Result<u64, JsValue> {
    if let Some(n) = seed.as_f64() {
        if n.is_finite() && n >= 0.0 {
            return Ok(n as u64);
        }
    }
    if let Some(s) = seed.as_string() {
        return s
            .parse::<u64>()
            .map_err(|e| JsValue::from_str(&e.to_string()));
    }
    if let Ok(b) = js_sys::BigInt::new(seed) {
        if let Ok(s) = b.to_string(10) {
            let s = String::from(s);
            if let Ok(v) = s.parse::<u64>() {
                return Ok(v);
            }
        }
    }
    Err(JsValue::from_str(
        "seed must be a non-negative number, bigint, or decimal string",
    ))
}

#[cfg(test)]
mod tests {
    use super::inner::GameInner;
    use std::fs;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn read_deck(name: &str) -> String {
        fs::read_to_string(repo_root().join("oracle/decks").join(name)).expect("deck")
    }

    #[test]
    fn bundle_starts_basic_forest_vs_rune() {
        let a = read_deck("basic-forest.json");
        let b = read_deck("basic-rune.json");
        let g = GameInner::new(1, &a, &b, "a").expect("new game");
        assert_eq!(g.phase(), "mulligan");
        let legal: serde_json::Value = serde_json::from_str(&g.legal().unwrap()).unwrap();
        assert!(legal.as_array().is_some_and(|a| !a.is_empty()));
        let info: serde_json::Value = serde_json::from_str(&crate::bundle::bundle_info()).unwrap();
        assert!(info["cards"].as_u64().unwrap() > 0);
        assert!(info["bytes"].as_u64().unwrap() > 0);
        assert_eq!(g.acting(), "a");
        assert_eq!(g.active(), "a");
        assert_eq!(g.turn(), 0);
        assert!(g.winner().is_none());
        let names: Vec<String> = serde_json::from_str(&crate::inner::bot_policies_json()).unwrap();
        assert_eq!(names, vec!["random", "first-legal", "h0"]);
        let first = g.bot_action("first-legal", 1).unwrap();
        let legal_arr = legal.as_array().unwrap();
        assert_eq!(first, serde_json::to_string(&legal_arr[0]).unwrap());
        let r1 = g.bot_action("random", 7).unwrap();
        let r2 = g.bot_action("random", 7).unwrap();
        assert_eq!(r1, r2);
        let h1 = g.bot_action("h0", 1).unwrap();
        let h2 = g.bot_action("h0", 1).unwrap();
        assert_eq!(h1, h2);
        let err = g.bot_action("no-such-policy", 1).unwrap_err();
        assert!(err.contains("unknown policy no-such-policy"), "{err}");
    }

    #[test]
    fn as_recorded_boundary_keeps_opening_hash() {
        let a = read_deck("basic-forest.json");
        let b = read_deck("basic-rune.json");
        let live = GameInner::new(1, &a, &b, "a").expect("live");
        let rec = GameInner::with_opts(1, &a, &b, "a", Some("as_recorded")).expect("rec");
        assert_eq!(live.hash(), rec.hash());
        assert_eq!(live.boundary_deaths(), "rulebook");
        assert_eq!(rec.boundary_deaths(), "as_recorded");
        assert_eq!(rec.clone().boundary_deaths(), "as_recorded");
    }
}
