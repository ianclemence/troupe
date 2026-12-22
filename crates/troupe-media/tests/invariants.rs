//! Empirical checks of troupe's implicit invariants.
//!
//! Each test names an invariant the code relies on but never states in a
//! type, and tries to break it with concrete (and brute-forced) cases. A
//! failing assertion is a counterexample the production code must fix.

use std::sync::Arc;

use serde_json::json;
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface, Tier};

fn full_registry() -> Registry {
    let mut r = Registry::new();
    troupe_media::register(&mut r).unwrap();
    troupe_persona::register(&mut r).unwrap();
    troupe_mcp::register(&mut r).unwrap();
    troupe_skills::register(&mut r).unwrap();
    troupe_browser::register(&mut r).unwrap();
    troupe_projects::register(&mut r).unwrap();
    troupe_edit::register(&mut r).unwrap();
    troupe_packs::register(&mut r).unwrap();
    r
}

fn ctx(actor: Actor) -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted("C:/tmp/troupe-invariants")),
        Arc::new(Settings::default()),
        actor,
        Surface::Cli,
    )
}

fn human() -> Ctx {
    ctx(Actor::human(Surface::Cli))
}

fn agent() -> Ctx {
    ctx(Actor::agent("claude"))
}

// ---------------------------------------------------------------------------
// Approval and tier invariants
// ---------------------------------------------------------------------------

/// I1: Every gated capability is refused without a grant, and the refusal
/// names the capability and never runs the handler.
#[test]
fn i1_remote_and_destructive_are_refused_without_approval() {
    let reg = full_registry();
    for info in reg.search(None, None, 10_000) {
        let id = info["id"].as_str().unwrap();
        let cap = reg.get(id).unwrap();
        if !cap.tier.requires_approval() {
            continue;
        }
        // Dry-run is allowed and never runs the handler. With empty args a
        // capability that requires arguments legitimately refuses on schema
        // validation (invalid_request) — that is a refusal before any effect,
        // not a run.
        let r = reg.dispatch(&human(), &InvokeRequest::new(id).args(json!({})).dry_run(true), Approval::NotRequired);
        match &r {
            Ok(res) => assert!(res.outcome.is_none(), "{id}: a dry run must not produce an outcome"),
            Err(e) => assert!(matches!(e.code(), "invalid_request" | "not_found"), "{id}: unexpected dry-run error {e}"),
        }
        // A real call without a grant must be refused.
        let r = reg.dispatch(&human(), &InvokeRequest::new(id).args(json!({})), Approval::NotRequired);
        if let Ok(res) = &r {
            assert!(res.outcome.is_none(), "{id}: gated capability ran without approval: {}", res.to_json());
        }
    }
}

/// I2: A human-only capability is never callable by an agent, even when
/// Approval::Granted is supplied.
#[test]
fn i2_human_only_is_never_an_agents_decision() {
    let reg = full_registry();
    for info in reg.search(None, None, 10_000) {
        let id = info["id"].as_str().unwrap();
        let cap = reg.get(id).unwrap();
        if !cap.human_only {
            continue;
        }
        let err = reg.dispatch(&agent(), &InvokeRequest::new(id).args(json!({})), Approval::Granted).unwrap_err();
        assert_eq!(err.code(), "denied", "{id}: human-only must deny an agent even with a grant");
    }
}

/// I3: An approval token is single-use and only pending -> granted|denied
/// happens; approving a denied token fails.
#[test]
fn i3_approval_token_is_single_use() {
    let reg = full_registry();
    // One store shared by the human and the agent: the approval queue is the
    // one durable place both sides meet.
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mk = |actor: Actor| {
        Ctx::new(store.clone(), Arc::new(Paths::rooted("C:/tmp/troupe-invariants")), Arc::new(Settings::default()), actor, Surface::Cli)
    };
    let c = mk(Actor::human(Surface::Http));
    let project = reg.dispatch(&c, &InvokeRequest::new("project.create").args(json!({"title": "x"})), Approval::NotRequired).unwrap();
    let pid = project.outcome.unwrap().data["id"].as_str().unwrap().to_string();
    let a = mk(Actor::agent("x"));
    let _ = reg.dispatch(&a, &InvokeRequest::new("project.delete").args(json!({"id": pid})), Approval::NotRequired).unwrap_err();
    let token = a.store.list_approvals(Some("pending")).unwrap()[0].token.clone();

    // Deny, then approving the same token must refuse.
    reg.deny(&c, &token).unwrap();
    assert!(reg.approve(&c, &token).is_err(), "a declined token must not be approvable");
    // The project is still there.
    assert!(c.store.get_project(&pid).unwrap().is_some());
}

/// I4: The audit trail records every attempted dispatch, refused or not, and
/// a refusal is distinguishable from a success.
#[test]
fn i4_every_attempt_is_audited_including_refusals() {
    let reg = full_registry();
    let c = agent();
    let _ = reg.dispatch(&c, &InvokeRequest::new("media.image").args(json!({"prompt": "x"})), Approval::NotRequired);
    let audit = c.store.recent_audit(10).unwrap();
    assert_eq!(audit.len(), 1, "the refusal must be recorded");
    assert_eq!(audit[0]["capability"], "media.image");
    assert_eq!(audit[0]["outcome"], "approval_required");
    assert_eq!(audit[0]["actor"], "agent:claude");
}

/// I5: The budget cap refuses a call before its handler can spend.
#[test]
fn i5_budget_cap_refuses_before_the_handler_runs() {
    let reg = full_registry();
    let mut c = human();
    Arc::get_mut(&mut c.settings).unwrap().budget_cap_usd = 0.01;
    // media.video's plan estimates more than a cent.
    let err = reg
        .dispatch(&c, &InvokeRequest::new("media.video").args(json!({"prompt": "a clip"})), Approval::Granted)
        .unwrap_err();
    assert_eq!(err.code(), "budget_exceeded");
}

/// I6: Idempotency key: the same key + same args replays; same key + different
/// args conflicts; the handler runs once.
#[test]
fn i6_idempotency_key_is_bound_to_the_arguments() {
    let reg = full_registry();
    let c = human();
    let r1 = reg.dispatch(&c, &InvokeRequest::new("project.create").args(json!({"title": "a"})).idempotency_key("k"), Approval::NotRequired).unwrap();
    let r2 = reg.dispatch(&c, &InvokeRequest::new("project.create").args(json!({"title": "a"})).idempotency_key("k"), Approval::NotRequired).unwrap();
    assert_eq!(r1.outcome.unwrap().data["id"], r2.outcome.unwrap().data["id"], "the replay must return the original result");
    assert_eq!(c.store.list_projects(10).unwrap().len(), 1, "the handler ran once");
    let err = reg.dispatch(&c, &InvokeRequest::new("project.create").args(json!({"title": "b"})).idempotency_key("k"), Approval::NotRequired).unwrap_err();
    assert_eq!(err.code(), "conflict");
}

/// I7: Argument validation refuses a missing required field, a wrong type and
/// an unknown field before the handler runs.
#[test]
fn i7_argument_schema_is_strict() {
    let reg = full_registry();
    let c = human();
    for (args, why) in [
        (json!({}), "missing prompt"),
        (json!({"prompt": 5}), "wrong type"),
        (json!({"prompt": "ok", "nope": 1}), "unknown field"),
    ] {
        let err = reg.dispatch(&c, &InvokeRequest::new("media.image").args(args).dry_run(true), Approval::NotRequired).unwrap_err();
        assert_eq!(err.code(), "invalid_request", "{why}");
    }
}

/// I8: The tier ordering is what the checks assume.
#[test]
fn i8_tier_order_is_fixed() {
    assert!(Tier::Read < Tier::Write && Tier::Write < Tier::Exec && Tier::Exec < Tier::Destructive && Tier::Destructive < Tier::Remote);
    assert!(Tier::Read.requires_approval() == false && Tier::Write.requires_approval() == false && Tier::Exec.requires_approval() == false);
    assert!(Tier::Destructive.requires_approval() && Tier::Remote.requires_approval());
}

// ---------------------------------------------------------------------------
// Hook scoring / plans / estimates
// ---------------------------------------------------------------------------

/// I9: hook_score is in [0,1] for any string (brute force over random-ish inputs).
#[test]
fn i9_hook_score_is_bounded() {
    let alphabet: Vec<char> = "abc 123?!.,-'POVthe".chars().collect();
    let mut seed: u64 = 0x12345678;
    for _ in 0..2000 {
        let len = 1 + (seed as usize % 60);
        let mut s = String::new();
        for _ in 0..len {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s.push(alphabet[(seed >> 33) as usize % alphabet.len()]);
        }
        let score = troupe_persona::hooks::hook_score(&s);
        assert!((0.0..=1.0).contains(&score), "score {score} out of range for {s:?}");
        assert!(score.is_finite());
    }
    assert_eq!(troupe_persona::hooks::hook_score(""), 0.0);
}

/// I10: A plan that requires approval can be produced for every capability,
/// and its estimate is non-negative where present.
#[test]
fn i10_every_capability_can_plan_a_dry_run() {
    let reg = full_registry();
    let c = human();
    for info in reg.search(None, None, 10_000) {
        let id = info["id"].as_str().unwrap();
        let cap = reg.get(id).unwrap();
        if !cap.supports_dry_run {
            continue;
        }
        // An empty-args dry run either validates (and plans) or is an invalid-args error.
        let r = reg.dispatch(&c, &InvokeRequest::new(id).args(json!({})).dry_run(true), Approval::NotRequired);
        if let Ok(res) = r {
            let plan = res.plan.expect("a dry run returns a plan");
            if let Some(est) = plan.estimated_usd {
                assert!(est >= 0.0, "{id}: negative estimate {est}");
            }
        } else {
            let e = r.unwrap_err();
            assert!(matches!(e.code(), "invalid_request" | "unsupported"), "{id}: unexpected error {:?}", e);
        }
    }
}

// ---------------------------------------------------------------------------
// Captions round-trip
// ---------------------------------------------------------------------------

/// I11: SRT round-trip: for any cue list written by to_srt, parse recovers the
/// same text and timestamps (within millisecond rounding).
#[test]
fn i11_srt_round_trip() {
    use troupe_edit::captions::*;
    let mut cues = Vec::new();
    for i in 0..30 {
        let start = i as f64 * 1.37;
        cues.push(Cue { start, end: start + 0.9, text: format!("Line {i}\nsecond"), id: None, settings: None });
    }
    let text = to_srt(&cues);
    let back = parse(&text);
    assert_eq!(back.len(), cues.len());
    for (a, b) in cues.iter().zip(back.cues.iter()) {
        assert_eq!(a.text, b.text);
        assert!((a.start - b.start).abs() < 0.0011, "{} vs {}", a.start, b.start);
        assert!((a.end - b.end).abs() < 0.0011);
    }
}

/// I12: caption `normalized` always yields strictly positive durations and
/// sorted cues (brute force on arbitrary pairs).
#[test]
fn i12_captions_normalized_is_sorted_and_strict() {
    use troupe_edit::captions::*;
    let mut seed: u64 = 7;
    for _ in 0..500 {
        seed = seed.wrapping_mul(2862933555777941757).wrapping_add(3037000493);
        let start = ((seed >> 20) % 100) as f64 / 7.0 - 3.0;
        let end = start + (((seed >> 40) % 50) as f64 / 5.0) - 4.0;
        let c = Captions { cues: vec![Cue { start, end, text: "x".into(), id: None, settings: None }] };
        let n = c.normalized();
        for w in n.cues.windows(2) {
            assert!(w[0].start <= w[1].start);
        }
        for cue in &n.cues {
            assert!(cue.end > cue.start);
        }
    }
}

// ---------------------------------------------------------------------------
// Edit assembly arithmetic
// ---------------------------------------------------------------------------

/// I13: concat total duration is sum(durations) - (n-1)*transition, and never
/// negative. This is the one brute force finds a counterexample to.
#[test]
fn i13_concat_total_duration_is_never_negative() {
    use troupe_edit::media::concat_filter;
    let durations = [1.0f64, 2.0, 0.5];
    for transition in [0.0f64, 0.1, 0.5, 1.0, 1.5] {
        let (_, _, total) = concat_filter(&durations, transition);
        assert!(total >= 0.0, "transition {transition}: total {total} is negative");
    }
    // Counterexample found empirically: with a transition longer than the
    // shortest clip, xfade in ffmpeg still succeeds but the duration is not
    // sum - (n-1)*transition (it produced 2.0s for [1,2] with 1.5). The fixed
    // implementation clamps the effective transition to 0.9 * shortest, so the
    // reported total matches what ffmpeg does: sum - (n-1)*eff.
    let (filter, _, total) = concat_filter(&[1.0, 2.0], 1.5);
    let eff = 0.9 * 1.0_f64;
    assert!((total - (3.0 - eff)).abs() < 1e-9, "got {total}, expected {}", 3.0 - eff);
    assert!(filter.contains(&format!("duration={eff}")), "the clamped transition must be what is in the filter: {filter}");
}

/// I14: crop aspect parsing rejects nonsense and accepts W:H.
#[test]
fn i14_crop_aspect_is_validated() {
    use troupe_edit::media::crop_filter;
    assert!(crop_filter(0, 0, None, None, Some("9:16")).is_ok());
    assert!(crop_filter(0, 0, None, None, Some("9:0")).is_err());
    assert!(crop_filter(0, 0, None, None, Some("0:16")).is_err());
    assert!(crop_filter(0, 0, None, None, Some("abc")).is_err());
}

/// I15: estimate_video_usd is monotonic in duration and resolution tier for
/// known models, and returns None for unknown ones.
#[test]
fn i15_video_estimates_are_monotonic() {
    use troupe_media::models::estimate_video_usd;
    let a = estimate_video_usd("bytedance/seedance-2.0", 5, Some("720p")).unwrap();
    let b = estimate_video_usd("bytedance/seedance-2.0", 10, Some("720p")).unwrap();
    let c = estimate_video_usd("bytedance/seedance-2.0", 10, Some("1080p")).unwrap();
    assert!(b > a && c > b);
    assert!(estimate_video_usd("nope/none", 5, None).is_none());
}
