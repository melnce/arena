//! Headless match engine. Card JSON under `cards/` is data; this crate
//! interprets it. Must stay free of `web-sys`, `js-sys`, and `wasm-bindgen`.
#![forbid(unsafe_code)]

pub mod action;
pub mod action_id;
pub mod apply;
pub mod card;
pub mod db;
pub mod determinize;
pub mod encode;
pub mod error;
pub mod event;
pub mod fxhash;
pub mod hand;
pub mod ids;
pub mod info;
pub mod lethal;
pub mod limits;
pub mod oracle;
pub mod play;
pub mod policy;
pub mod rng;
pub mod search_key;
pub mod shared;
pub mod side_resolve;
pub mod snapshot;
pub mod state;
pub mod support;
pub mod trace;

pub use action::{acting_player, from_neutral, to_neutral, Action};
pub use action_id::{legal_ids, legal_mask, ActionId};
#[doc(hidden)]
pub use apply::apply_known_legal;
pub use apply::{apply, apply_neutral, legal_actions, new_game, zone_count};
pub use card::{Card, CardId, CardKind, CardOrCrest, Effects};
pub use db::{AsRecorded, CardDb};
pub use determinize::{
    determinize, determinize_block, determinize_block_hand, weighted_hand_inclusion_probs,
    HreadDeal, HREAD_DELTA, HREAD_EPS_FA, HREAD_EPS_S, HREAD_M_DEFAULT,
};
pub use encode::{
    encode, encode_into, encode_sparse, encode_sparse_sabotage, encode_version, encode_with_vocab,
    race_features, vocab, EncodingVersion, Observation, SparseObs, VocabTable, BOARD_WIDTH,
    RACE_LEN, RACE_NAMES, SABOTAGE_EMPTY_OCCUPIED, SABOTAGE_NO_REBUILD, SABOTAGE_SKIP_AMULET,
};
pub use error::{Illegal, LoadError, OraclePickNotLegal, ReplayError, Unsupported};
pub use hand::{
    builtin_hand, builtin_hand_v2, load_hand, pp_column, HandDeal, HandOpts, HandTable,
    BUILTIN_HAND_NAME, BUILTIN_HAND_V2_NAME,
};
pub use ids::{AttackTarget, First, PlayerId, Slot};
pub use info::{
    board_info, hand_info, mode_choice_info, player_info, BoardCardInfo, GateInfo, HandCardInfo,
    ModeChoiceInfo, PlayerInfo,
};
pub use lethal::{
    confirm_det_lethal_line, confirm_lethal_line_rerolled, forced_lethal, forced_lethal_accepting,
    forced_lethal_det, lethal_action_kind, roll_confirm_seed, set_lethal_use_snapshot_hash,
    LethalActionKind, LethalVerdict,
};
pub use limits::{MAX_ACTIONS, MAX_TURNS};
pub use play::{play_game, play_game_record, End, MulliganRecord, Outcome};
#[doc(hidden)]
pub use policy::{accumulate_hidden, accumulate_hidden_avx, accumulate_hidden_scalar};
pub use policy::{
    action_plays_calge, action_plays_depths, action_plays_maker, action_plays_printed_one,
    action_plays_thestae, board_kills, builtin_endpts, builtin_endpts_quick,
    builtin_endpts_quick_v6, builtin_endpts_v2, builtin_endpts_v7, builtin_finish_v1,
    builtin_mullcards, builtin_mullcards_v4, builtin_mulligan, builtin_net, builtin_net_by_name,
    builtin_order, builtin_order_by_name, builtin_order_v59, builtin_order_v60, builtin_own_v1,
    builtin_own_v6, builtin_policy_v3, builtin_quick, builtin_quick_v2, builtin_quick_v3,
    builtin_quick_v4, builtin_quick_v5, builtin_quick_v6, builtin_quick_v7, builtin_quick_v8,
    builtin_quick_v9, builtin_value_v106, builtin_value_v112, by_name, calge1_affordable,
    calge1_applies, cevo_applies, combo3_applies, corder2_applies, corder_applies, danger,
    deck_fingerprint_counts, deck_fingerprint_player, depths_applies, depthsgo_applies,
    endpts_phase, endpts_report, faith, filter_cand_xrules, filter_cand_xrules_drops,
    fingerprint_starting, fuse_is_noop, keep1_applies, kill_det, kill_det_skip, kill_roll,
    kill_roll_skip, load_endpts, load_mullcards, mix_combine, mulligan_seat, names,
    numbers as endpts_numbers, opp_board_attack, own_face_attack, own_turn as endpts_own_turn,
    phase_from_t, pp4_applies, score_hand, shymmevo_applies, shymmsuper_applies, thestae1_applies,
    world, world_skip, ActionRow, AnyPolicy, CandidateRecord, CardNeeds, ChoosePath, DeckMulligan,
    DrawnExplain, EndptsOpts, EndptsReport, EndptsTable, ExplainRecord, FirstLegal, H0Job, JobStep,
    KillDetOutcome, KillRollOutcome, MullCardsDeck, MullCardsTable, MullCardsTerms, MullMode,
    MulliganTable, NeedsTable, NetArch, Policy, PolicyNet, PvEnd, PvLeaf, Random, Recorder, Sample,
    SkippedAmount, ValueNet, ValueVersion, Weights, WorldOutcome, WorldRecord, XRules, XRulesDrops,
    ADVENT, BEWITCHING, BUILTIN_ENDPTS_NAME, BUILTIN_ENDPTS_QUICK_NAME,
    BUILTIN_ENDPTS_QUICK_V6_NAME, BUILTIN_ENDPTS_V2_NAME, BUILTIN_ENDPTS_V7_NAME,
    BUILTIN_FINISH_V1_NAME, BUILTIN_FINISH_V1_SPEC, BUILTIN_MULLCARDS_NAME,
    BUILTIN_MULLCARDS_V4_NAME, BUILTIN_MULLIGAN_NAME, BUILTIN_NET_NAME, BUILTIN_ORDER_NAME,
    BUILTIN_ORDER_V59_NAME, BUILTIN_ORDER_V60_NAME, BUILTIN_OWN_V1_NAME, BUILTIN_OWN_V6_NAME,
    BUILTIN_POLICY_V3_NAME, BUILTIN_QUICK_NAME, BUILTIN_QUICK_SPEC, BUILTIN_QUICK_V2_NAME,
    BUILTIN_QUICK_V2_SPEC, BUILTIN_QUICK_V3_NAME, BUILTIN_QUICK_V3_SPEC, BUILTIN_QUICK_V4_NAME,
    BUILTIN_QUICK_V4_SPEC, BUILTIN_QUICK_V5_NAME, BUILTIN_QUICK_V5_SPEC, BUILTIN_QUICK_V6_NAME,
    BUILTIN_QUICK_V6_SPEC, BUILTIN_QUICK_V7_NAME, BUILTIN_QUICK_V7_SPEC, BUILTIN_QUICK_V8_NAME,
    BUILTIN_QUICK_V8_SPEC, BUILTIN_QUICK_V9_NAME, BUILTIN_QUICK_V9_SPEC, BUILTIN_VALUE_V106_NAME,
    BUILTIN_VALUE_V112_NAME, CALGE, CRYSTALSPAWN, DEPTHS, H0, NUMBER_NAMES, SHYMM, SHYMM_CREST,
    THESTAE, THESTAE_CREST,
};
pub use policy::{
    apply_plan, apply_plan_adapt, bot_plan_view_eq, bot_plan_view_key, bot_turn_still_active,
    continuation_end_game, continuation_value, continuation_value_end, deal_plan_world,
    deal_round_world, decode_engine_action, encode_engine_action, follow_index, judge_deal_seed,
    judge_end_value_at, judge_plan_end, judge_plan_reduce, judge_plan_terminal, judge_plan_world,
    judge_world_seed, local_plan_lines, mix_seed, own_part, own_turn_bot_decision, own_word,
    pack_end, parse_h0_policy, plan_base_from_spec, plan_deal_base, plan_end_value,
    plan_legal_in_world0, plan_seed_from_decision_seed, planadapt_seed, planadapt_split,
    plans_look_world, play_quick_turn, refuse_bestof, rollout_continues, rollout_decision_seed,
    rollout_search_base, rollout_spec, rounds_look_world, score_continuation, score_half_turn,
    strip_bestof_keys, take_count_look_adapted_calls, unpack_end, BestofCounters, BestofHost,
    BestofOutcome, PlanCandExplain, PlanPair, PlanTask, PlansExplain, PlansHost, PlansHostOutcome,
    RoundsEndExplain, RoundsExplain, END_DEEP, END_WORLD, JUDGE_DEAL_SEED_SALT, KILL_WORLD,
    PLANADAPT_LOOK_SALT, PLANADAPT_ROUND_SALT, ROLLOUT_SEED_BUMP, ROUND_CLIP,
};
#[cfg(not(target_arch = "wasm32"))]
pub use policy::{
    builtin_endpts_quick_v2, builtin_endpts_quick_v3, builtin_endpts_quick_v4,
    builtin_endpts_quick_v5, builtin_endpts_v3, builtin_endpts_v4, builtin_endpts_v5,
    builtin_endpts_v6, builtin_mullcards_v2, builtin_mullcards_v3, builtin_own_v2, builtin_own_v3,
    builtin_own_v4, builtin_own_v5, builtin_policy, builtin_policy_v2, builtin_value_v107,
    builtin_value_v108, builtin_value_v110, builtin_value_v111, builtin_value_v64,
    builtin_value_v65, builtin_value_v66, builtin_value_v69, builtin_value_v73, builtin_value_v75,
    builtin_value_v77, builtin_value_v83, builtin_value_v87, builtin_value_v89, builtin_value_v92,
    builtin_value_v97, BUILTIN_ENDPTS_QUICK_V2_NAME, BUILTIN_ENDPTS_QUICK_V3_NAME,
    BUILTIN_ENDPTS_QUICK_V4_NAME, BUILTIN_ENDPTS_QUICK_V5_NAME, BUILTIN_ENDPTS_V3_NAME,
    BUILTIN_ENDPTS_V4_NAME, BUILTIN_ENDPTS_V5_NAME, BUILTIN_ENDPTS_V6_NAME,
    BUILTIN_MULLCARDS_V2_NAME, BUILTIN_MULLCARDS_V3_NAME, BUILTIN_OWN_V2_NAME, BUILTIN_OWN_V3_NAME,
    BUILTIN_OWN_V4_NAME, BUILTIN_OWN_V5_NAME, BUILTIN_POLICY_NAME, BUILTIN_POLICY_V2_NAME,
    BUILTIN_VALUE_V107_NAME, BUILTIN_VALUE_V108_NAME, BUILTIN_VALUE_V110_NAME,
    BUILTIN_VALUE_V111_NAME, BUILTIN_VALUE_V64_NAME, BUILTIN_VALUE_V65_NAME,
    BUILTIN_VALUE_V66_NAME, BUILTIN_VALUE_V69_NAME, BUILTIN_VALUE_V73_NAME, BUILTIN_VALUE_V75_NAME,
    BUILTIN_VALUE_V77_NAME, BUILTIN_VALUE_V83_NAME, BUILTIN_VALUE_V87_NAME, BUILTIN_VALUE_V89_NAME,
    BUILTIN_VALUE_V92_NAME, BUILTIN_VALUE_V97_NAME,
};
#[doc(hidden)]
pub use policy::{
    encode_f16_array, encoding3_zones, encoding3_zones_with_board_strides,
    encoding3_zones_with_hand_boosts, random_policy_json, random_policy_json_with_hand_boosts,
    random_policy_json_with_vocab, random_policy_json_with_zones, random_residual_json,
};
#[cfg(feature = "h0-prof")]
pub use policy::{merge_decisions, reset_decision, take_decision, DecisionProf, DupRow, ZoneRow};
pub use rng::{policy_rng, GameRng, Xoshiro256ss};
pub use search_key::{lethal_key, search_key, search_key_id};
pub use snapshot::{hash, public_id, snapshot, snapshot_json};
pub use state::{
    CardInstance, ChoiceNode, GameConfig, OpeningHands, PendingKind, Phase, PlayForm, PlayerState,
    State, TargetOpt, TurnEnd,
};
pub use support::m1_unsupported_list;
pub use trace::{
    json_eq_first_diff, legal_divergence_parts, neutral_json, picks_from_trace_rng,
    replay_compare_legal, replay_state_diff, sort_json, ActionLine, AttackTargetJson,
    ChooseOptionJson, LeaderWord, NeutralAction, OpeningHandsJson, Pick, PickChose, PickWhat,
    TraceHeader,
};

/// Re-export used by bins that only need to list legal actions as NeutralAction.
/// `legal` is a set: identical NeutralActions appear once (hand copies of one
/// id collapse to one `choose {card}`).
pub fn legal_actions_neutral(db: &CardDb, state: &State) -> Vec<NeutralAction> {
    let mut out = Vec::new();
    for a in legal_actions(db, state) {
        let n = to_neutral(state, &a);
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

pub fn reseed(state: &mut State, seed: u64) {
    state.reseed(seed);
}

const _: fn() = || {
    fn assert_send<T: Send>() {}
    fn assert_sync<T: Sync>() {}
    fn assert_object_safe(_: &dyn Policy) {}
    assert_send::<State>();
    assert_sync::<State>();
    assert_sync::<CardDb>();
    let _: fn(&dyn Policy) = assert_object_safe;
};
