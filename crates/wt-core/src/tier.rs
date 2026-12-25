//! Up-tier / down-tier detection from the kill feed.
//!
//! The matchmaker puts every lineup into a window `[top - 1.0, top]`, where `top`
//! is the match's highest BR. Two facts are certain:
//!   * `top >= highest BR seen in the kill feed` (nobody can field a vehicle
//!     above the match's top), and
//!   * `top <= your lineup BR + 1.0`.
//!
//! So every vehicle seen above you proves an uptier of at least that much. The
//! reverse (proving you're top tier) can't be certain because players may spawn
//! lower vehicles, so we report it as "likely" once enough vehicles are seen.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TierStatus {
    /// Not in a battle or own BR unknown.
    Unknown,
    /// In battle but not enough evidence yet.
    TooEarly,
    /// At least one vehicle above you; `uptier` holds the proven amount.
    Uptier,
    /// Proven full +1.0 uptier.
    FullUptier,
    /// Many vehicles seen, none above you.
    LikelyTopTier,
}

#[derive(Debug, Clone, Serialize)]
pub struct TierEstimate {
    pub status: TierStatus,
    pub my_br: Option<f32>,
    /// Lowest possible match top BR given the evidence.
    pub top_min: Option<f32>,
    /// Highest possible match top BR.
    pub top_max: Option<f32>,
    /// Proven uptier amount (top_min - my_br).
    pub uptier: f32,
    pub seen: usize,
    /// Vehicles seen at or below my BR - 0.7 (evidence of a downtier).
    pub seen_far_below: usize,
    pub highest_seen: Option<SeenBr>,
    pub label: String,
    /// 0..1, how sure we are of the label.
    pub confidence: f32,
    /// Where `my_br` comes from when it isn't simply your highest spawned vehicle
    /// (e.g. "your lineup (TAM 2IP)").
    pub my_br_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeenBr {
    pub vehicle: String,
    pub br: f32,
}

impl Default for TierEstimate {
    fn default() -> Self {
        Self {
            status: TierStatus::Unknown,
            my_br: None,
            top_min: None,
            top_max: None,
            uptier: 0.0,
            seen: 0,
            seen_far_below: 0,
            highest_seen: None,
            label: "Waiting for battle".into(),
            confidence: 0.0,
            my_br_note: None,
        }
    }
}

/// How many distinct vehicles we want before saying "likely top tier".
pub const LIKELY_TOP_THRESHOLD: usize = 6;

/// `seen` is (vehicle name, br) for every distinct vehicle seen this battle in the
/// same domain, excluding your own vehicles.
pub fn estimate(my_br: Option<f32>, seen: &[(String, f32)]) -> TierEstimate {
    let Some(mut me) = my_br else {
        return TierEstimate { label: "Own BR unknown".into(), seen: seen.len(), ..Default::default() };
    };
    let highest = seen
        .iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .map(|(v, br)| SeenBr { vehicle: v.clone(), br: *br });
    let max_seen = highest.as_ref().map(|h| h.br).unwrap_or(me);
    // Something more than +1.0 above us means our real lineup BR is higher than
    // the vehicle we're in (the matchmaker uses the lineup's top BR).
    let mut note = String::new();
    if max_seen > me + 1.05 {
        me = max_seen - 1.0;
        note = format!(" — your lineup BR must be ≥ {:.1}", me);
    }
    // Clamp: the matchmaker never puts you more than 1.0 below the top.
    let top_min = max_seen.max(me).min(me + 1.0);
    let top_max = me + 1.0;
    let uptier = ((top_min - me) * 10.0).round() / 10.0;
    let far_below = seen.iter().filter(|(_, br)| *br <= me - 0.65).count();

    let (status, label, confidence) = if uptier >= 0.95 {
        (TierStatus::FullUptier, format!("Full uptier: +1.0 (match top {:.1})", top_min), 1.0)
    } else if uptier > 0.05 {
        (
            TierStatus::Uptier,
            format!("Uptier: at least +{:.1} (match top ≥ {:.1})", uptier, top_min),
            1.0,
        )
    } else if seen.len() >= LIKELY_TOP_THRESHOLD {
        // More vehicles seen without anything above us -> more confident.
        let c = (seen.len() as f32 / 16.0).clamp(0.5, 0.95)
            + if far_below > 0 { 0.05 } else { 0.0 };
        let what = if far_below > 0 { "downtier" } else { "top tier" };
        (
            TierStatus::LikelyTopTier,
            format!("Likely {what}: {} vehicles seen, none above {:.1}", seen.len(), me),
            c.min(0.99),
        )
    } else {
        (
            TierStatus::TooEarly,
            format!("Too early: {} vehicle(s) seen, none above {:.1}", seen.len(), me),
            0.0,
        )
    };

    let label = label + &note;
    TierEstimate {
        status,
        my_br: Some(me),
        top_min: Some(top_min),
        top_max: Some(top_max),
        uptier,
        seen: seen.len(),
        seen_far_below: far_below,
        highest_seen: highest,
        label,
        confidence,
        my_br_note: None,
    }
}

/// The verdict once the battle's replay has said both BRs: nothing left to estimate.
pub fn known(my_br: f32, top: f32) -> TierEstimate {
    let uptier = ((top - my_br).max(0.0) * 10.0).round() / 10.0;
    let (status, label) = if uptier >= 0.95 {
        (TierStatus::FullUptier, format!("Full uptier: +1.0 (match top {top:.1})"))
    } else if uptier > 0.05 {
        (TierStatus::Uptier, format!("Uptier: +{uptier:.1} (match top {top:.1})"))
    } else {
        (TierStatus::LikelyTopTier, format!("Top tier: nobody above your {my_br:.1}"))
    };
    TierEstimate { status, my_br: Some(my_br), top_min: Some(top), top_max: Some(top), uptier, label, confidence: 1.0, ..Default::default() }
}

impl TierEstimate {
    /// `vehicle` was in your lineup lately and may still be there. Then an uptier would
    /// be smaller, or none, so the verdict says so.
    pub fn doubt(&mut self, br: f32, vehicle: &str) {
        let uptier = matches!(self.status, TierStatus::Uptier | TierStatus::FullUptier);
        if uptier && self.my_br.is_some_and(|me| br > me + 0.05) {
            self.label += &format!(" — less if the {vehicle} ({br:.1}) is still in your lineup");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[(&str, f32)]) -> Vec<(String, f32)> {
        v.iter().map(|(a, b)| (a.to_string(), *b)).collect()
    }

    #[test]
    fn full_uptier() {
        let e = estimate(Some(4.0), &s(&[("A", 4.3), ("B", 5.0)]));
        assert_eq!(e.status, TierStatus::FullUptier);
        assert_eq!(e.top_min, Some(5.0));
    }

    #[test]
    fn partial_uptier() {
        let e = estimate(Some(4.0), &s(&[("A", 4.7)]));
        assert_eq!(e.status, TierStatus::Uptier);
        assert!((e.uptier - 0.7).abs() < 1e-4);
    }

    #[test]
    fn says_when_an_uptier_hangs_on_an_older_lineup() {
        let mut e = estimate(Some(9.7), &s(&[("A", 10.7)]));
        e.doubt(10.3, "M1128 Wolfpack");
        assert_eq!(e.label, "Full uptier: +1.0 (match top 10.7) — less if the M1128 Wolfpack (10.3) is still in your lineup");
        // A lineup that isn't higher changes nothing, and neither does a verdict without an uptier.
        let mut e = estimate(Some(10.3), &s(&[("A", 10.7)]));
        e.doubt(10.3, "M1128 Wolfpack");
        assert!(!e.label.contains("lineup"));
        let mut e = estimate(Some(9.7), &s(&[("A", 9.3)]));
        e.doubt(10.3, "M1128 Wolfpack");
        assert!(!e.label.contains("lineup"));
    }

    #[test]
    fn too_early_then_likely_top() {
        let e = estimate(Some(6.7), &s(&[("A", 6.3), ("B", 6.0)]));
        assert_eq!(e.status, TierStatus::TooEarly);
        let many = s(&[("A", 6.3), ("B", 6.0), ("C", 5.7), ("D", 6.7), ("E", 6.3), ("F", 5.7)]);
        let e = estimate(Some(6.7), &many);
        assert_eq!(e.status, TierStatus::LikelyTopTier);
        assert!(e.label.contains("downtier"));
    }

    #[test]
    fn raises_own_br_when_evidence_demands() {
        // Seeing a 6.0 while in a 4.0 means our lineup has something >= 5.0.
        let e = estimate(Some(4.0), &s(&[("A", 6.0)]));
        assert_eq!(e.my_br, Some(5.0));
        assert_eq!(e.status, TierStatus::FullUptier);
        assert!(e.label.contains("lineup BR"));
    }
}
