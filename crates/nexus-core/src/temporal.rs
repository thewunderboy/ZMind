use crate::model::{
    BranchComparison, CheckpointComparison, CheckpointNodeState, GraphEdge, NexusNode,
    NodeDiffEntry, NodeSummary, ResetCheckpoint, TemporalKind, TimelineBranch, TimelineSnapshot,
};
use std::collections::{HashMap, HashSet};

pub const MAIN_BRANCH_ID: &str = "main";

/// Returns the default `main` actual timeline branch if not yet recorded.
pub fn default_main_branch(created_at: &str) -> TimelineBranch {
    TimelineBranch {
        id: MAIN_BRANCH_ID.to_string(),
        name: "Actual Timeline (Main)".to_string(),
        parent_branch_id: None,
        fork_node_id: None,
        reset_line_id: None,
        description: Some("Canonical actual events, milestones, and active plans.".to_string()),
        is_hypothetical: false,
        created_at: created_at.to_string(),
    }
}

/// Builds the chronological `TimelineSnapshot` from canonical Markdown nodes, branches, and checkpoints.
pub fn build_timeline_snapshot(
    root_id: &str,
    nodes: &HashMap<String, NexusNode>,
    branches: &[TimelineBranch],
    checkpoints: &[ResetCheckpoint],
    edges: &[GraphEdge],
) -> TimelineSnapshot {
    let mut items: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| {
            n.frontmatter.temporal.is_some()
                || matches!(
                    n.frontmatter.node_type.as_str(),
                    "event" | "milestone" | "decision" | "goal" | "checkpoint"
                )
        })
        .map(NodeSummary::from)
        .collect();

    items.sort_by(|a, b| {
        effective_timestamp(a)
            .cmp(&effective_timestamp(b))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut sorted_checkpoints = checkpoints.to_vec();
    sorted_checkpoints.sort_by(|a, b| a.created_at.cmp(&b.created_at));

    TimelineSnapshot {
        root_id: root_id.to_string(),
        branches: branches.to_vec(),
        checkpoints: sorted_checkpoints,
        items,
        edges: edges.to_vec(),
    }
}

/// Compares `base_branch_id` (typically `main`) with `compare_branch_id` (a hypothetical branch).
pub fn compare_branches(
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
    base_branch_id: &str,
    compare_branch_id: &str,
) -> BranchComparison {
    let mut immutable_history_count = 0usize;
    let mut base_nodes = Vec::new();
    let mut compare_nodes = Vec::new();

    for node in nodes.values() {
        if let Some(t) = &node.frontmatter.temporal {
            if t.kind.is_immutable_history() && t.branch_id == MAIN_BRANCH_ID {
                immutable_history_count += 1;
            }
            if t.branch_id == base_branch_id {
                base_nodes.push(NodeSummary::from(node));
            } else if t.branch_id == compare_branch_id {
                compare_nodes.push(NodeSummary::from(node));
            }
        }
    }

    base_nodes.sort_by(|a, b| effective_timestamp(a).cmp(&effective_timestamp(b)));
    compare_nodes.sort_by(|a, b| effective_timestamp(a).cmp(&effective_timestamp(b)));

    let compare_ids: HashSet<&str> = compare_nodes.iter().map(|n| n.id.as_str()).collect();
    let base_ids: HashSet<&str> = base_nodes.iter().map(|n| n.id.as_str()).collect();

    let mut alternative_pairs = Vec::new();
    for edge in edges {
        if edge.rel_type == "alternative_to" {
            let src_in_cmp = compare_ids.contains(edge.source_id.as_str());
            let dst_in_base = base_ids.contains(edge.target_id.as_str());
            if src_in_cmp && dst_in_base {
                if let (Some(alt), Some(orig)) =
                    (nodes.get(&edge.source_id), nodes.get(&edge.target_id))
                {
                    let alt_date = alt
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.due_at.clone().or_else(|| t.start_at.clone()))
                        .unwrap_or_else(|| "unscheduled".to_string());
                    let orig_date = orig
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.due_at.clone().or_else(|| t.start_at.clone()))
                        .unwrap_or_else(|| "unscheduled".to_string());

                    alternative_pairs.push(NodeDiffEntry {
                        node_id: alt.frontmatter.id.clone(),
                        title: alt.frontmatter.title.clone(),
                        change_kind: "alternative_scenario".to_string(),
                        baseline_summary: format!("{} ({}, {})", orig.frontmatter.title, orig.frontmatter.status, orig_date),
                        target_summary: format!("{} ({}, {})", alt.frontmatter.title, alt.frontmatter.status, alt_date),
                    });
                }
            }
        }
    }

    BranchComparison {
        base_branch_id: base_branch_id.to_string(),
        compare_branch_id: compare_branch_id.to_string(),
        immutable_history_count,
        base_only_nodes: base_nodes,
        compare_only_nodes: compare_nodes,
        alternative_pairs,
    }
}

/// Compares intended state captured at a Reset Line checkpoint against current actual state.
pub fn compare_checkpoint(
    nodes: &HashMap<String, NexusNode>,
    checkpoint: &ResetCheckpoint,
) -> CheckpointComparison {
    let mut diffs = Vec::new();
    let mut completed_outcomes = Vec::new();
    let mut unchanged_count = 0usize;
    let mut captured_ids = HashSet::new();

    for snap in &checkpoint.node_states {
        captured_ids.insert(snap.node_id.as_str());
        match nodes.get(&snap.node_id) {
            None => {
                diffs.push(NodeDiffEntry {
                    node_id: snap.node_id.clone(),
                    title: snap.title.clone(),
                    change_kind: "removed_since_checkpoint".to_string(),
                    baseline_summary: format!("status={} due={}", snap.status, snap.due_at.as_deref().unwrap_or("none")),
                    target_summary: "removed".to_string(),
                });
            }
            Some(curr) => {
                let curr_due = curr
                    .frontmatter
                    .temporal
                    .as_ref()
                    .and_then(|t| t.due_at.clone());
                let curr_kind = curr
                    .frontmatter
                    .temporal
                    .as_ref()
                    .map(|t| t.kind.clone());

                if matches!(curr_kind, Some(TemporalKind::Outcome))
                    && !matches!(snap.temporal_kind, Some(TemporalKind::Outcome))
                {
                    completed_outcomes.push(NodeSummary::from(curr));
                }

                if curr.frontmatter.status != snap.status
                    || curr_due != snap.due_at
                    || curr_kind != snap.temporal_kind
                    || curr.frontmatter.title != snap.title
                {
                    diffs.push(NodeDiffEntry {
                        node_id: snap.node_id.clone(),
                        title: curr.frontmatter.title.clone(),
                        change_kind: "state_changed".to_string(),
                        baseline_summary: format!(
                            "status={} kind={} due={}",
                            snap.status,
                            snap.temporal_kind.as_ref().map(|k| k.as_str()).unwrap_or("none"),
                            snap.due_at.as_deref().unwrap_or("none")
                        ),
                        target_summary: format!(
                            "status={} kind={} due={}",
                            curr.frontmatter.status,
                            curr_kind.as_ref().map(|k| k.as_str()).unwrap_or("none"),
                            curr_due.as_deref().unwrap_or("none")
                        ),
                    });
                } else {
                    unchanged_count += 1;
                }
            }
        }
    }

    for node in nodes.values() {
        let branch = node
            .frontmatter
            .temporal
            .as_ref()
            .map(|t| t.branch_id.as_str())
            .unwrap_or(MAIN_BRANCH_ID);
        if branch == checkpoint.branch_id
            && !captured_ids.contains(node.frontmatter.id.as_str())
            && node.created_at_after(&checkpoint.created_at)
        {
            diffs.push(NodeDiffEntry {
                node_id: node.frontmatter.id.clone(),
                title: node.frontmatter.title.clone(),
                change_kind: "added_after_checkpoint".to_string(),
                baseline_summary: "not present at reset line".to_string(),
                target_summary: format!("status={}", node.frontmatter.status),
            });
        }
    }

    CheckpointComparison {
        checkpoint_id: checkpoint.id.clone(),
        checkpoint_label: checkpoint.label.clone(),
        branch_id: checkpoint.branch_id.clone(),
        diffs,
        completed_outcomes,
        unchanged_count,
    }
}

pub fn capture_checkpoint_states(
    nodes: &HashMap<String, NexusNode>,
    branch_id: &str,
) -> Vec<CheckpointNodeState> {
    let mut states = Vec::new();
    for node in nodes.values() {
        let node_branch = node
            .frontmatter
            .temporal
            .as_ref()
            .map(|t| t.branch_id.as_str())
            .unwrap_or(MAIN_BRANCH_ID);
        if node_branch == branch_id || (branch_id == MAIN_BRANCH_ID && node.frontmatter.temporal.is_none()) {
            states.push(CheckpointNodeState {
                node_id: node.frontmatter.id.clone(),
                title: node.frontmatter.title.clone(),
                status: node.frontmatter.status.clone(),
                temporal_kind: node.frontmatter.temporal.as_ref().map(|t| t.kind.clone()),
                branch_id: node_branch.to_string(),
                due_at: node.frontmatter.temporal.as_ref().and_then(|t| t.due_at.clone()),
                start_at: node.frontmatter.temporal.as_ref().and_then(|t| t.start_at.clone()),
                content_hash: node.content_hash.clone(),
            });
        }
    }
    states.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    states
}

fn effective_timestamp(node: &NodeSummary) -> String {
    if let Some(t) = &node.temporal {
        if let Some(s) = &t.start_at {
            return s.clone();
        }
        if let Some(d) = &t.due_at {
            return d.clone();
        }
    }
    node.created_at_fallback()
}

trait NodeSummaryExt {
    fn created_at_fallback(&self) -> String;
}

impl NodeSummaryExt for NodeSummary {
    fn created_at_fallback(&self) -> String {
        self.created_at.clone()
    }
}

trait NexusNodeTemporalExt {
    fn created_at_after(&self, ts: &str) -> bool;
}

impl NexusNodeTemporalExt for NexusNode {
    fn created_at_after(&self, ts: &str) -> bool {
        self.frontmatter.created_at.as_str() > ts
    }
}
