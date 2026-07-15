use std::collections::HashMap;

pub const ANALYSIS_SCHEMA_VERSION: u16 = 1;
const FALLBACK_MAX_ESTIMATED_GAP_MS: i64 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum StageKind {
    Thinking,
    ApiRequest,
    ToolCall,
    Waiting,
    Output,
}

impl StageKind {
    pub const ALL: [Self; 5] = [
        Self::Thinking,
        Self::ApiRequest,
        Self::ToolCall,
        Self::Waiting,
        Self::Output,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thinking => "thinking",
            Self::ApiRequest => "api_request",
            Self::ToolCall => "tool_call",
            Self::Waiting => "waiting",
            Self::Output => "output",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub enum EvidenceLevel {
    Exact,
    Derived,
    Estimated,
    Unknown,
}

impl EvidenceLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Derived => "derived",
            Self::Estimated => "estimated",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RolloutAnalysisFact {
    pub event_kind: String,
    pub lifecycle_kind: String,
    pub lifecycle_id: Option<String>,
    pub turn_id: Option<String>,
    pub item_id: Option<String>,
    pub item_kind: Option<String>,
    pub occurred_at_ms: i64,
    pub duration_ms: Option<u64>,
    pub time_to_first_token_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtlpAnalysisFact {
    pub event_name: String,
    pub tool_kind: Option<String>,
    pub duration_ms: Option<u64>,
    pub occurred_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisSegment {
    pub stage: StageKind,
    pub start_at_ms: i64,
    pub end_at_ms: i64,
    pub duration_ms: u64,
    pub evidence: EvidenceLevel,
    pub source: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageSummary {
    pub stage: StageKind,
    pub duration_ms: u64,
    pub share_millis: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisSnapshot {
    pub schema_version: u16,
    pub revision: u64,
    pub activity_start_at_ms: Option<i64>,
    pub activity_end_at_ms: Option<i64>,
    pub activity_duration_ms: u64,
    pub summary: Vec<StageSummary>,
    pub bottleneck: Option<StageKind>,
    pub segments: Vec<AnalysisSegment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Candidate {
    stage: StageKind,
    start_at_ms: i64,
    end_at_ms: i64,
    evidence: EvidenceLevel,
    source: &'static str,
}

#[derive(Clone, Copy)]
struct TurnWindow {
    start_at_ms: i64,
    end_at_ms: i64,
    duration_ms: Option<u64>,
    time_to_first_token_ms: Option<u64>,
}

pub fn build_analysis(
    rollout_facts: &[RolloutAnalysisFact],
    otlp_facts: &[OtlpAnalysisFact],
) -> AnalysisSnapshot {
    let turns = turn_windows(rollout_facts);
    let mut activity_windows = turns
        .iter()
        .map(|turn| (turn.start_at_ms, turn.end_at_ms))
        .collect::<Vec<_>>();
    let mut candidates = rollout_candidates(rollout_facts, &turns);
    candidates.extend(otlp_candidates(otlp_facts));
    if activity_windows.is_empty() {
        if let Some((start, end)) = bounds(&candidates) {
            activity_windows.push((start, end));
        }
    } else {
        for candidate in &candidates {
            if let Some(window) = activity_windows
                .iter_mut()
                .find(|(start, end)| candidate.start_at_ms <= *end && candidate.end_at_ms >= *start)
            {
                window.0 = window.0.min(candidate.start_at_ms);
                window.1 = window.1.max(candidate.end_at_ms);
            }
        }
    }
    activity_windows = merge_windows(activity_windows);
    let mut segments = Vec::new();
    for (start, end) in activity_windows.iter().copied() {
        if start >= end {
            continue;
        }
        segments.extend(split_window(start, end, &candidates));
    }
    segments.sort_by_key(|segment| (segment.start_at_ms, segment.end_at_ms));
    let activity_duration_ms = segments.iter().map(|segment| segment.duration_ms).sum();
    let summary = StageKind::ALL
        .into_iter()
        .map(|stage| {
            let duration_ms = segments
                .iter()
                .filter(|segment| segment.stage == stage)
                .map(|segment| segment.duration_ms)
                .sum();
            StageSummary {
                stage,
                duration_ms,
                share_millis: duration_ms
                    .saturating_mul(1000)
                    .checked_div(activity_duration_ms)
                    .unwrap_or_default(),
            }
        })
        .collect::<Vec<_>>();
    let bottleneck = summary
        .iter()
        .max_by_key(|summary| summary.duration_ms)
        .filter(|summary| summary.duration_ms > 0)
        .map(|summary| summary.stage);
    AnalysisSnapshot {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        revision: 0,
        activity_start_at_ms: segments.iter().map(|segment| segment.start_at_ms).min(),
        activity_end_at_ms: segments.iter().map(|segment| segment.end_at_ms).max(),
        activity_duration_ms,
        summary,
        bottleneck,
        segments,
    }
}

fn turn_windows(facts: &[RolloutAnalysisFact]) -> Vec<TurnWindow> {
    let mut starts = HashMap::<String, i64>::new();
    let mut windows = Vec::new();
    for fact in facts {
        if fact.lifecycle_kind != "turn" || fact.turn_id.is_none() {
            continue;
        }
        let key = fact.turn_id.clone().unwrap_or_default();
        if fact.event_kind == "turn_started" {
            starts.insert(key, fact.occurred_at_ms);
        } else if fact.event_kind == "turn_completed"
            && let Some(start) = starts.remove(&key)
            && start < fact.occurred_at_ms
        {
            windows.push(TurnWindow {
                start_at_ms: start,
                end_at_ms: fact.occurred_at_ms,
                duration_ms: fact.duration_ms,
                time_to_first_token_ms: fact.time_to_first_token_ms,
            });
        }
    }
    windows.sort_by_key(|window| (window.start_at_ms, window.end_at_ms));
    windows
}

fn merge_windows(mut windows: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    windows.sort_unstable();
    let mut merged = Vec::with_capacity(windows.len());
    for (start, end) in windows {
        let Some((_, previous_end)) = merged.last_mut() else {
            merged.push((start, end));
            continue;
        };
        if start <= *previous_end {
            *previous_end = (*previous_end).max(end);
        } else {
            merged.push((start, end));
        }
    }
    merged
}

fn rollout_candidates(facts: &[RolloutAnalysisFact], turns: &[TurnWindow]) -> Vec<Candidate> {
    let mut starts = HashMap::<String, &RolloutAnalysisFact>::new();
    let mut candidates = Vec::new();
    for fact in facts {
        if fact.lifecycle_kind != "item" || fact.item_id.is_none() {
            continue;
        }
        let key = fact.item_id.clone().unwrap_or_default();
        if fact.event_kind == "item_started" {
            starts.insert(key, fact);
        } else if fact.event_kind == "item_completed"
            && let Some(start) = starts.remove(&key)
            && start.occurred_at_ms < fact.occurred_at_ms
        {
            candidates.push(Candidate {
                stage: stage_for_item(start.item_kind.as_deref()),
                start_at_ms: start.occurred_at_ms,
                end_at_ms: fact.occurred_at_ms,
                evidence: EvidenceLevel::Derived,
                source: "rollout",
            });
        }
    }
    for turn in turns {
        if let Some(end_at_ms) = time_to_first_token_end(turn) {
            candidates.push(Candidate {
                stage: StageKind::ApiRequest,
                start_at_ms: turn.start_at_ms,
                end_at_ms,
                evidence: EvidenceLevel::Derived,
                source: "rollout",
            });
        }
    }
    candidates.extend(estimated_model_candidates(facts, turns));
    candidates
}

fn estimated_model_candidates(
    facts: &[RolloutAnalysisFact],
    turns: &[TurnWindow],
) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for turn in turns {
        let max_gap_ms = turn
            .duration_ms
            .and_then(|duration| i64::try_from(duration).ok())
            .filter(|duration| *duration > 0)
            .unwrap_or(FALLBACK_MAX_ESTIMATED_GAP_MS);
        let mut boundary = time_to_first_token_end(turn).unwrap_or(turn.start_at_ms);
        let mut previous_model_kind = None;
        for fact in facts.iter().filter(|fact| {
            fact.occurred_at_ms > turn.start_at_ms && fact.occurred_at_ms < turn.end_at_ms
        }) {
            let item_kind = fact.item_kind.as_deref();
            if fact.event_kind == "item_completed" && item_kind == Some("tool_call") {
                boundary = fact.occurred_at_ms;
                previous_model_kind = None;
                continue;
            }
            let stage = match (fact.event_kind.as_str(), item_kind) {
                ("item_completed", Some("reasoning")) => Some(StageKind::Thinking),
                ("item_completed", Some("assistant_message")) => Some(StageKind::Output),
                ("item_started", Some("tool_call")) => {
                    Some(if previous_model_kind == Some("reasoning") {
                        StageKind::Output
                    } else {
                        StageKind::Thinking
                    })
                }
                _ => None,
            };
            let Some(stage) = stage else {
                continue;
            };
            push_estimated_candidate(
                &mut candidates,
                stage,
                boundary,
                fact.occurred_at_ms,
                max_gap_ms,
            );
            boundary = fact.occurred_at_ms;
            previous_model_kind = match item_kind {
                Some("reasoning") => Some("reasoning"),
                Some("assistant_message") => Some("assistant_message"),
                _ => None,
            };
        }
    }
    candidates
}

fn time_to_first_token_end(turn: &TurnWindow) -> Option<i64> {
    let duration_ms = i64::try_from(turn.time_to_first_token_ms?).ok()?;
    let end_at_ms = turn.start_at_ms.checked_add(duration_ms)?;
    (turn.start_at_ms < end_at_ms && end_at_ms <= turn.end_at_ms).then_some(end_at_ms)
}

fn push_estimated_candidate(
    candidates: &mut Vec<Candidate>,
    stage: StageKind,
    start_at_ms: i64,
    end_at_ms: i64,
    max_gap_ms: i64,
) {
    if start_at_ms >= end_at_ms || end_at_ms - start_at_ms > max_gap_ms {
        return;
    }
    candidates.push(Candidate {
        stage,
        start_at_ms,
        end_at_ms,
        evidence: EvidenceLevel::Estimated,
        source: "rollout",
    });
}

fn otlp_candidates(facts: &[OtlpAnalysisFact]) -> Vec<Candidate> {
    facts
        .iter()
        .filter_map(|fact| {
            let duration_ms = fact.duration_ms?;
            let stage = stage_for_otlp(&fact.event_name)?;
            let end_at_ms = fact.occurred_at_ms;
            let start_at_ms = end_at_ms.checked_sub(i64::try_from(duration_ms).ok()?)?;
            (start_at_ms < end_at_ms).then_some(Candidate {
                stage,
                start_at_ms,
                end_at_ms,
                evidence: EvidenceLevel::Exact,
                source: "otlp",
            })
        })
        .collect()
}

fn stage_for_item(item_kind: Option<&str>) -> StageKind {
    let item_kind = item_kind.unwrap_or_default();
    if item_kind.contains("command") || item_kind.contains("tool") {
        StageKind::ToolCall
    } else if item_kind.contains("reason") {
        StageKind::Thinking
    } else if item_kind.contains("message") || item_kind.contains("output") {
        StageKind::Output
    } else {
        StageKind::Waiting
    }
}

fn stage_for_otlp(event_name: &str) -> Option<StageKind> {
    match event_name {
        "codex.api_request" | "codex.websocket_request" => Some(StageKind::ApiRequest),
        "codex.tool_result" => Some(StageKind::ToolCall),
        _ => None,
    }
}

fn bounds(candidates: &[Candidate]) -> Option<(i64, i64)> {
    let start = candidates
        .iter()
        .map(|candidate| candidate.start_at_ms)
        .min()?;
    let end = candidates
        .iter()
        .map(|candidate| candidate.end_at_ms)
        .max()?;
    (start < end).then_some((start, end))
}

fn split_window(start: i64, end: i64, candidates: &[Candidate]) -> Vec<AnalysisSegment> {
    let mut boundaries = vec![start, end];
    for candidate in candidates {
        if candidate.end_at_ms <= start || candidate.start_at_ms >= end {
            continue;
        }
        boundaries.push(candidate.start_at_ms.max(start));
        boundaries.push(candidate.end_at_ms.min(end));
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    let mut segments = Vec::new();
    for pair in boundaries.windows(2) {
        let [slice_start, slice_end] = *pair else {
            continue;
        };
        if slice_start >= slice_end {
            continue;
        }
        let selected = candidates
            .iter()
            .filter(|candidate| {
                candidate.start_at_ms <= slice_start && candidate.end_at_ms >= slice_end
            })
            .max_by_key(|candidate| {
                (
                    evidence_priority(candidate.evidence),
                    candidate.start_at_ms,
                    u8::MAX - stage_priority(candidate.stage),
                )
            });
        let (stage, evidence, source) = selected
            .map(|candidate| (candidate.stage, candidate.evidence, candidate.source))
            .unwrap_or((StageKind::Waiting, EvidenceLevel::Unknown, "analysis"));
        push_segment(
            &mut segments,
            AnalysisSegment {
                stage,
                start_at_ms: slice_start,
                end_at_ms: slice_end,
                duration_ms: (slice_end - slice_start) as u64,
                evidence,
                source,
            },
        );
    }
    segments
}

fn stage_priority(stage: StageKind) -> u8 {
    match stage {
        StageKind::ApiRequest => 0,
        StageKind::ToolCall => 1,
        StageKind::Thinking => 2,
        StageKind::Output => 3,
        StageKind::Waiting => 4,
    }
}

fn evidence_priority(evidence: EvidenceLevel) -> u8 {
    match evidence {
        EvidenceLevel::Exact => 3,
        EvidenceLevel::Derived => 2,
        EvidenceLevel::Estimated => 1,
        EvidenceLevel::Unknown => 0,
    }
}

fn push_segment(segments: &mut Vec<AnalysisSegment>, next: AnalysisSegment) {
    if let Some(previous) = segments.last_mut()
        && previous.stage == next.stage
        && previous.evidence == next.evidence
        && previous.source == next.source
        && previous.end_at_ms == next.start_at_ms
    {
        previous.end_at_ms = next.end_at_ms;
        previous.duration_ms = previous.duration_ms.saturating_add(next.duration_ms);
    } else {
        segments.push(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_overlapping_intervals_are_exclusive() {
        let analysis = build_analysis(
            &[],
            &[
                OtlpAnalysisFact {
                    event_name: "codex.api_request".to_owned(),
                    tool_kind: None,
                    duration_ms: Some(80),
                    occurred_at_ms: 180,
                },
                OtlpAnalysisFact {
                    event_name: "codex.tool_result".to_owned(),
                    tool_kind: Some("shell".to_owned()),
                    duration_ms: Some(40),
                    occurred_at_ms: 180,
                },
            ],
        );
        assert_eq!(analysis.activity_duration_ms, 80);
        assert_eq!(
            analysis
                .segments
                .iter()
                .map(|segment| segment.duration_ms)
                .sum::<u64>(),
            80
        );
        assert_eq!(analysis.summary[1].duration_ms, 40);
        assert_eq!(analysis.summary[2].duration_ms, 40);
    }

    #[test]
    fn unknown_gap_is_explicit_and_turn_idle_is_excluded() {
        let analysis = build_analysis(
            &[
                rollout_fact("turn_started", "turn-1", 100),
                rollout_fact("turn_completed", "turn-1", 300),
                rollout_fact("turn_started", "turn-2", 1_000),
                rollout_fact("turn_completed", "turn-2", 1_200),
            ],
            &[OtlpAnalysisFact {
                event_name: "codex.api_request".to_owned(),
                tool_kind: None,
                duration_ms: Some(50),
                occurred_at_ms: 150,
            }],
        );
        assert_eq!(analysis.activity_duration_ms, 400);
        assert!(
            analysis
                .segments
                .iter()
                .any(|segment| segment.evidence == EvidenceLevel::Unknown)
        );
    }

    fn rollout_fact(event_kind: &str, turn_id: &str, occurred_at_ms: i64) -> RolloutAnalysisFact {
        RolloutAnalysisFact {
            event_kind: event_kind.to_owned(),
            lifecycle_kind: "turn".to_owned(),
            lifecycle_id: Some(turn_id.to_owned()),
            turn_id: Some(turn_id.to_owned()),
            item_id: None,
            item_kind: None,
            occurred_at_ms,
            duration_ms: None,
            time_to_first_token_ms: None,
        }
    }
}
