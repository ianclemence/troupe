//! The built-in viral hook formats.
//!
//! Ten fill-in templates distilled from what performs in short-form UGC, each
//! with a description, example lines, a first-visual beat and the observed
//! on-screen mix from the source cards. A hook format is not a script by
//! itself: filling it produces the first 1-2 seconds (opening line, first-frame
//! caption, first visual) that the reel pipeline opens with.

use serde_json::{json, Value};

/// One hook format.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HookFormat {
    pub id: &'static str,
    pub name: &'static str,
    /// Fill-in template; `[brackets]` are slots.
    pub template: &'static str,
    /// The slot names to fill.
    pub fields: &'static [&'static str],
    /// What it does.
    pub description: &'static str,
    /// Two example lines.
    pub examples: &'static [&'static str],
    /// What the first 1-2 seconds look like.
    pub first_beat: &'static str,
    /// Observed "median vs usual reach" multiple from the source cards.
    pub reach_multiple: &'static str,
    /// Observed on-screen mix (percent share).
    pub on_screen: &'static [(&'static str, u32)],
    /// How many breakout posts the sample had.
    pub breakout_posts: u32,
    /// How many unique accounts that reached.
    pub unique_accounts: u32,
}

/// The ten formats, ordered by the observed median reach multiple.
pub const HOOK_FORMATS: &[HookFormat] = &[
    HookFormat {
        id: "pov-relatable",
        name: "POV: You [Relatable Situation]",
        template: "POV: You [Relatable Situation]",
        fields: &["Relatable Situation"],
        description: "Puts the viewer inside a familiar moment; identity and context in five words.",
        examples: &[
            "POV: you finally organised your desk and nobody tells you how good Monday feels.",
            "POV: it's 8am and you've already dropped your coffee twice.",
        ],
        first_beat: "Handheld first-person shot, hands/product in frame, instant-on caption.",
        reach_multiple: "11x",
        on_screen: &[("skit", 30), ("talking head", 27), ("video", 27)],
        breakout_posts: 342,
        unique_accounts: 269,
    },
    HookFormat {
        id: "before-after",
        name: "[Thing] Before and After [Change]",
        template: "[Thing] Before and After [Change]",
        fields: &["Thing", "Change"],
        description: "Contrast sells the transformation; the 'after' is the promise.",
        examples: &[
            "My kitchen before and after this $19 cleaning paste.",
            "Same face, before and after 30 days of this skincare routine.",
        ],
        first_beat: "Split screen or whip-cut from messy/tired to polished in the first 2 s.",
        reach_multiple: "11x",
        on_screen: &[("talking head", 52), ("slideshow", 24), ("video", 16)],
        breakout_posts: 25,
        unique_accounts: 24,
    },
    HookFormat {
        id: "day-n-goal",
        name: "Day [N] of [Chasing a Goal]",
        template: "Day [N] of [Chasing a Goal]",
        fields: &["N", "Chasing a Goal"],
        description: "Serialises a journey; day N implies a story worth returning to.",
        examples: &[
            "Day 14 of trying to hit 10k followers with only faceless videos.",
            "Day 1 of building a side business while working a 9-5.",
        ],
        first_beat: "'DAY 14' timestamp card, quick progress montage, presenter or faceless b-roll.",
        reach_multiple: "9.7x",
        on_screen: &[("talking head", 60), ("voiceover", 19), ("video", 9)],
        breakout_posts: 75,
        unique_accounts: 57,
    },
    HookFormat {
        id: "if-you-know-this",
        name: "If You [Situation], [Know This]",
        template: "If You [Situation], [Know This]",
        fields: &["Situation", "Know This"],
        description: "Hyper-targeted call-out; qualifying an audience makes it feel personal.",
        examples: &[
            "If you work from home, you need to know this about your coffee.",
            "If your hair is thinning, check your shower filter.",
        ],
        first_beat: "Direct-to-camera or caption, pointing gesture, situational b-roll.",
        reach_multiple: "9.6x",
        on_screen: &[("talking head", 49), ("voiceover", 16), ("video", 14)],
        breakout_posts: 556,
        unique_accounts: 474,
    },
    HookFormat {
        id: "ranking-tier",
        name: "Ranking Every [Choice] by [Tier]",
        template: "Ranking Every [Choice] by [Tier]",
        fields: &["Choice", "Tier"],
        description: "Ranking invites agreement or argument and holds attention.",
        examples: &["Ranking every protein bar from worst to best.", "Every way to get someone to text back, ranked."],
        first_beat: "Tier-list grid or items placed one by one; bold S/A/B/C/F labels.",
        reach_multiple: "9.5x",
        on_screen: &[("talking head", 65), ("slideshow", 24), ("video", 5)],
        breakout_posts: 74,
        unique_accounts: 57,
    },
    HookFormat {
        id: "i-did-this",
        name: "I [Did This] and [What Happened]",
        template: "I [Did This] and [What Happened]",
        fields: &["Did This", "What Happened"],
        description: "Personal experiment with a payoff; high trust, low ad-feel.",
        examples: &[
            "I tried the viral $12 lip oil for a week and here's what happened.",
            "I used this app for 7 days so you don't have to.",
        ],
        first_beat: "Selfie/head or faceless hands; '48 hours later...' stamp; show the result.",
        reach_multiple: "8.9x",
        on_screen: &[("talking head", 53), ("slideshow", 14), ("video", 13)],
        breakout_posts: 809,
        unique_accounts: 689,
    },
    HookFormat {
        id: "why-do-people",
        name: "Why Do People [Common Habit]?",
        template: "Why Do People [Common Habit]?",
        fields: &["Common Habit"],
        description: "Curiosity question about something the viewer does mindlessly; product enters as the answer.",
        examples: &[
            "Why do people drink lemon water first thing in the morning?",
            "Why does everyone buy this at 11pm?",
        ],
        first_beat: "Question on screen and spoken; puzzled look; cut to the reveal.",
        reach_multiple: "8.8x",
        on_screen: &[("talking head", 60), ("voiceover", 11), ("video", 10)],
        breakout_posts: 1028,
        unique_accounts: 831,
    },
    HookFormat {
        id: "nobody-tells-you",
        name: "Nobody Tells You [Hidden Fact]",
        template: "Nobody Tells You [Hidden Fact]",
        fields: &["Hidden Fact"],
        description: "Insider secret / curiosity gap; the viewer stays for the answer.",
        examples: &[
            "Nobody tells you this part about buying skincare off TikTok.",
            "Nobody talks about the one thing this AI still can't do.",
        ],
        first_beat: "Hushed tone, leaning toward camera, overlay 'nobody tells you this...'.",
        reach_multiple: "8.7x",
        on_screen: &[("talking head", 33), ("video", 27), ("voiceover", 22)],
        breakout_posts: 210,
        unique_accounts: 175,
    },
    HookFormat {
        id: "how-to-result",
        name: "How To [Get the Result]",
        template: "How To [Get the Result]",
        fields: &["Get the Result"],
        description: "Utility how-to; the product is the step that was missing.",
        examples: &[
            "How to get glass skin in 3 steps (step 2 costs $8).",
            "How to make an ad in 60 seconds without filming.",
        ],
        first_beat: "Show the end result first, then 'step 1...' overlays; hands/desk shot.",
        reach_multiple: "8.5x",
        on_screen: &[("talking head", 54), ("voiceover", 16), ("video", 12)],
        breakout_posts: 665,
        unique_accounts: 574,
    },
    HookFormat {
        id: "item-under-price",
        name: "[Item] for Under $[Price]",
        template: "[Item] for Under $[Price]",
        fields: &["Item", "Price"],
        description: "Price-led discovery; value + specificity drives clicks.",
        examples: &["My 3 self-care essentials for under $25.", "The best desk-setup upgrade for under $50."],
        first_beat: "Product close-up with price sticker, haul-style hands, fast three-item cut.",
        reach_multiple: "8.4x",
        on_screen: &[("talking head", 48), ("video", 15), ("voiceover", 15)],
        breakout_posts: 357,
        unique_accounts: 300,
    },
];

/// All formats as JSON, for a capability or the web UI.
pub fn formats_json() -> Value {
    json!(HOOK_FORMATS
        .iter()
        .map(|f| json!({
            "id": f.id,
            "name": f.name,
            "template": f.template,
            "fields": f.fields,
            "description": f.description,
            "examples": f.examples,
            "first_beat": f.first_beat,
            "benchmark": {
                "reach_multiple": f.reach_multiple,
                "on_screen": f.on_screen.iter().map(|(k, v)| json!({"kind": k, "pct": v})).collect::<Vec<_>>(),
                "breakout_posts": f.breakout_posts,
                "unique_accounts": f.unique_accounts,
            },
        }))
        .collect::<Vec<_>>())
}

/// Find one format by id.
pub fn find(id: &str) -> Option<&'static HookFormat> {
    HOOK_FORMATS.iter().find(|f| f.id == id)
}

/// Fill a format's slots from a map of values. Missing slots stay as `[slot]`.
pub fn fill(f: &HookFormat, values: &serde_json::Map<String, Value>) -> String {
    let mut out = f.template.to_string();
    for field in f.fields {
        if let Some(v) = values.get(*field).and_then(Value::as_str) {
            out = out.replace(&format!("[{field}]"), v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_ten_well_formed_formats() {
        assert_eq!(HOOK_FORMATS.len(), 10);
        for f in HOOK_FORMATS {
            assert!(!f.name.is_empty());
            assert!(f.template.contains('['), "{} template has a slot", f.id);
            assert!(!f.examples.is_empty());
            assert!(!f.first_beat.is_empty());
            let sum: u32 = f.on_screen.iter().map(|(_, p)| *p).sum();
            assert!(sum > 0 && sum <= 100, "{} on-screen mix sums to {sum}", f.id);
        }
    }

    #[test]
    fn filling_a_template_replaces_its_slots() {
        let f = find("pov-relatable").unwrap();
        let mut map = serde_json::Map::new();
        map.insert("Relatable Situation".into(), json!("you got a raise"));
        assert_eq!(fill(f, &map), "POV: You you got a raise");
        let empty = serde_json::Map::new();
        assert_eq!(fill(f, &empty), "POV: You [Relatable Situation]");
    }
}
