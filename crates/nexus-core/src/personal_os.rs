use crate::model::{
    BountyPrereqStatus, BountyTrace, DashboardSnapshot, GoalProgressItem, GraphEdge,
    LifeAreaDefinition, LifeAreaSummary, NexusNode, NodeSummary, NodeTypeDefinition,
    UnlockOperator,
};
use std::collections::{HashMap, HashSet, VecDeque};

pub fn default_node_types() -> Vec<NodeTypeDefinition> {
    let entries = [
        ("root", "Root", "#f59e0b", "Central BACK TO ROOT anchor"),
        ("vision", "Vision", "#fbbf24", "Long-horizon guiding aspiration"),
        ("mission", "Mission", "#38bdf8", "Sustained strategic commitment"),
        ("pursuit", "Pursuit", "#a78bfa", "Focused multi-domain endeavor"),
        ("goal", "Goal", "#34d399", "Measurable target outcome"),
        ("milestone", "Milestone", "#2dd4bf", "Key checkpoint along a path"),
        ("project", "Project", "#60a5fa", "Coordinated effort with deliverables"),
        ("task", "Task", "#94a3b8", "Concrete next action"),
        ("bounty", "Bounty", "#f472b6", "Reward or acquisition unlocked by meeting prerequisites"),
        ("decision", "Decision", "#fb923c", "Branching choice or Reset Line anchor"),
        ("hardship", "Hardship", "#fb7185", "Obstacle or challenge to overcome"),
        ("problem", "Problem", "#f43f5e", "Issue requiring root-cause investigation"),
        ("root_cause", "Root Cause", "#e11d48", "Underlying systemic driver"),
        ("habit", "Habit", "#4ade80", "Recurring practice"),
        ("routine", "Routine", "#22c55e", "Structured recurring sequence"),
        ("event", "Event", "#eab308", "Point-in-time occurrence"),
        ("resource", "Resource", "#22d3ee", "Reference material, tool, or asset"),
        ("topic", "Topic", "#64748b", "General knowledge node"),
    ];
    entries
        .into_iter()
        .map(|(id, label, color, desc)| NodeTypeDefinition {
            id: id.to_string(),
            label: label.to_string(),
            color: color.to_string(),
            description: Some(desc.to_string()),
            is_custom: false,
        })
        .collect()
}

pub fn default_life_areas() -> Vec<LifeAreaDefinition> {
    let entries = [
        ("career", "Career & Profession", "#38bdf8", "Craft, engineering growth, and vocation"),
        ("finance", "Finance", "#34d399", "Income, emergency fund, savings, and investments"),
        ("health", "Health & Self-Care", "#4ade80", "Physical, mental, and restorative wellbeing"),
        ("relationships", "Relationships & Family", "#f472b6", "Family, friends, and community"),
        ("learning", "Learning & Research", "#a78bfa", "Study, certifications, and deep research"),
        ("creativity", "Creativity & Passion", "#fbbf24", "Creative projects, art, and exploration"),
        ("business", "Business & Entrepreneurship", "#fb923c", "Ventures, products, and strategy"),
        ("lifestyle", "Lifestyle", "#22d3ee", "Environment, travel, and daily quality of life"),
        ("personal_development", "Personal Development", "#60a5fa", "Habits, principles, and self-mastery"),
    ];
    entries
        .into_iter()
        .map(|(id, label, color, desc)| LifeAreaDefinition {
            id: id.to_string(),
            label: label.to_string(),
            color: color.to_string(),
            description: Some(desc.to_string()),
        })
        .collect()
}

pub fn is_satisfied_status(status: &str) -> bool {
    matches!(
        status.trim().to_lowercase().as_str(),
        "completed" | "unlocked" | "achieved" | "resolved"
    )
}

/// Evaluates a Bounty's prerequisite chain (AND/OR + optional dependencies) and traces
/// every connected prerequisite and life area without looping on cycles.
pub fn trace_bounty(
    bounty_id: &str,
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
) -> Option<BountyTrace> {
    let bounty_node = nodes.get(bounty_id)?;
    let bounty_summary = NodeSummary::from(bounty_node);
    let operator = bounty_node
        .frontmatter
        .unlock_rule
        .as_ref()
        .map(|r| r.operator.clone())
        .unwrap_or(UnlockOperator::All);

    // Cycle-safe BFS through prerequisite edges (`depends_on`, `caused_by`, incoming `enables`/`blocks`).
    let mut visited: HashSet<String> = HashSet::from([bounty_id.to_string()]);
    let mut queue: VecDeque<(String, bool, usize)> = VecDeque::new();
    queue.push_back((bounty_id.to_string(), true, 0));

    let mut prereqs: Vec<BountyPrereqStatus> = Vec::new();
    let mut direct_prereqs: Vec<BountyPrereqStatus> = Vec::new();
    let mut related_areas: HashSet<String> = HashSet::new();
    if let Some(area) = &bounty_node.frontmatter.life_area {
        if !area.trim().is_empty() {
            related_areas.insert(area.clone());
        }
    }

    while let Some((curr_id, curr_req, depth)) = queue.pop_front() {
        for edge in edges {
            let next_info = if edge.source_id == curr_id
                && matches!(edge.rel_type.as_str(), "depends_on" | "caused_by")
            {
                Some((edge.target_id.clone(), edge.required, edge.rel_type.clone()))
            } else if edge.target_id == curr_id
                && matches!(edge.rel_type.as_str(), "enables" | "blocks")
            {
                Some((edge.source_id.clone(), edge.required, edge.rel_type.clone()))
            } else {
                None
            };

            if let Some((next_id, edge_req, rel_type)) = next_info {
                let effective_required = curr_req && edge_req;
                if visited.insert(next_id.clone()) {
                    if let Some(target_node) = nodes.get(&next_id) {
                        if let Some(area) = &target_node.frontmatter.life_area {
                            if !area.trim().is_empty() {
                                related_areas.insert(area.clone());
                            }
                        }
                        let item = BountyPrereqStatus {
                            node_id: next_id.clone(),
                            title: target_node.frontmatter.title.clone(),
                            node_type: target_node.frontmatter.node_type.clone(),
                            status: target_node.frontmatter.status.clone(),
                            life_area: target_node.frontmatter.life_area.clone(),
                            required: effective_required,
                            is_satisfied: is_satisfied_status(&target_node.frontmatter.status),
                            depth: depth + 1,
                            rel_type,
                        };
                        if depth == 0 {
                            direct_prereqs.push(item.clone());
                        }
                        prereqs.push(item);
                        queue.push_back((next_id, effective_required, depth + 1));
                    }
                }
            }
        }
    }

    let mandatory: Vec<&BountyPrereqStatus> =
        prereqs.iter().filter(|p| p.required).collect();
    let optional: Vec<&BountyPrereqStatus> =
        prereqs.iter().filter(|p| !p.required).collect();

    let mandatory_total = mandatory.len();
    let mandatory_satisfied = mandatory.iter().filter(|p| p.is_satisfied).count();
    let optional_total = optional.len();
    let optional_satisfied = optional.iter().filter(|p| p.is_satisfied).count();

    let is_eligible = match operator {
        UnlockOperator::All => {
            if mandatory_total > 0 {
                mandatory_satisfied == mandatory_total
            } else if optional_total > 0 {
                optional_satisfied > 0
            } else {
                true
            }
        }
        UnlockOperator::Any => {
            if prereqs.is_empty() {
                true
            } else {
                prereqs.iter().any(|p| p.is_satisfied)
            }
        }
    };

    let progress_percent = match operator {
        UnlockOperator::All => {
            if mandatory_total > 0 {
                (mandatory_satisfied as f64 / mandatory_total as f64) * 100.0
            } else if optional_total > 0 {
                (optional_satisfied as f64 / optional_total as f64) * 100.0
            } else if is_satisfied_status(&bounty_node.frontmatter.status) {
                100.0
            } else {
                0.0
            }
        }
        UnlockOperator::Any => {
            if is_eligible {
                100.0
            } else {
                0.0
            }
        }
    };

    let blocked_by_ids: Vec<String> = match operator {
        UnlockOperator::All => mandatory
            .iter()
            .filter(|p| !p.is_satisfied)
            .map(|p| p.node_id.clone())
            .collect(),
        UnlockOperator::Any => {
            if is_eligible {
                Vec::new()
            } else {
                prereqs.iter().map(|p| p.node_id.clone()).collect()
            }
        }
    };

    let mut areas_vec: Vec<String> = related_areas.into_iter().collect();
    areas_vec.sort();

    Some(BountyTrace {
        bounty: bounty_summary,
        operator,
        is_eligible,
        mandatory_total,
        mandatory_satisfied,
        optional_total,
        optional_satisfied,
        progress_percent,
        prerequisites: prereqs,
        related_life_areas: areas_vec,
        blocked_by_ids,
    })
}

/// Derives the complete Mission Control Dashboard from canonical nodes, edges, and registries.
pub fn build_dashboard_snapshot(
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
    life_areas: &[LifeAreaDefinition],
    node_types: &[NodeTypeDefinition],
) -> DashboardSnapshot {
    let area_summaries: Vec<LifeAreaSummary> = life_areas
        .iter()
        .map(|area| {
            let matching: Vec<&NexusNode> = nodes
                .values()
                .filter(|n| n.frontmatter.life_area.as_deref() == Some(area.id.as_str()))
                .collect();
            let total_nodes = matching.len();
            let active_goals = matching
                .iter()
                .filter(|n| {
                    matches!(
                        n.frontmatter.node_type.as_str(),
                        "goal" | "mission" | "pursuit"
                    ) && !is_satisfied_status(&n.frontmatter.status)
                })
                .count();
            let completed_nodes = matching
                .iter()
                .filter(|n| is_satisfied_status(&n.frontmatter.status))
                .count();
            let bounty_count = matching
                .iter()
                .filter(|n| n.frontmatter.node_type == "bounty")
                .count();

            LifeAreaSummary {
                area: area.clone(),
                total_nodes,
                active_goals,
                completed_nodes,
                bounty_count,
            }
        })
        .collect();

    let mut visions_and_missions: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| {
            matches!(
                n.frontmatter.node_type.as_str(),
                "vision" | "mission" | "pursuit"
            )
        })
        .map(NodeSummary::from)
        .collect();
    visions_and_missions.sort_by(|a, b| a.title.cmp(&b.title));

    let compute_progress_item = |node: &NexusNode| -> GoalProgressItem {
        let mut related_ids: HashSet<String> = HashSet::new();
        let mut blocker_titles: Vec<String> = Vec::new();

        for edge in edges {
            if edge.source_id == node.frontmatter.id && edge.rel_type == "parent_of" {
                related_ids.insert(edge.target_id.clone());
            } else if edge.target_id == node.frontmatter.id
                && matches!(edge.rel_type.as_str(), "contributes_to" | "achieved_through")
            {
                related_ids.insert(edge.source_id.clone());
            }

            if edge.source_id == node.frontmatter.id
                && edge.rel_type == "depends_on"
                && edge.required
            {
                if let Some(dep) = nodes.get(&edge.target_id) {
                    if !is_satisfied_status(&dep.frontmatter.status) {
                        blocker_titles.push(dep.frontmatter.title.clone());
                    }
                }
            } else if edge.target_id == node.frontmatter.id
                && edge.rel_type == "blocks"
                && edge.required
            {
                if let Some(blocker) = nodes.get(&edge.source_id) {
                    if !is_satisfied_status(&blocker.frontmatter.status) {
                        blocker_titles.push(blocker.frontmatter.title.clone());
                    }
                }
            }
        }

        let total_children = related_ids.len();
        let completed_children = related_ids
            .iter()
            .filter(|id| {
                nodes
                    .get(*id)
                    .map(|n| is_satisfied_status(&n.frontmatter.status))
                    .unwrap_or(false)
            })
            .count();

        let progress_percent = if is_satisfied_status(&node.frontmatter.status) {
            100.0
        } else if total_children > 0 {
            (completed_children as f64 / total_children as f64) * 100.0
        } else {
            0.0
        };

        let is_blocked =
            node.frontmatter.status == "blocked" || !blocker_titles.is_empty();

        GoalProgressItem {
            node: NodeSummary::from(node),
            completed_children,
            total_children,
            progress_percent,
            is_blocked,
            blocked_by_titles: blocker_titles,
        }
    };

    let mut goal_progress: Vec<GoalProgressItem> = nodes
        .values()
        .filter(|n| {
            matches!(
                n.frontmatter.node_type.as_str(),
                "goal" | "mission" | "project" | "pursuit"
            )
        })
        .map(compute_progress_item)
        .collect();
    goal_progress.sort_by(|a, b| a.node.title.cmp(&b.node.title));

    let mut blocked_items: Vec<GoalProgressItem> = nodes
        .values()
        .filter(|n| n.frontmatter.node_type != "root")
        .map(compute_progress_item)
        .filter(|item| item.is_blocked && !is_satisfied_status(&item.node.status))
        .collect();
    blocked_items.sort_by(|a, b| a.node.title.cmp(&b.node.title));

    let mut upcoming_milestones: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| {
            n.frontmatter.node_type == "milestone"
                && !is_satisfied_status(&n.frontmatter.status)
        })
        .map(NodeSummary::from)
        .collect();
    upcoming_milestones.sort_by(|a, b| {
        let da = a.temporal.as_ref().and_then(|t| t.due_at.as_deref()).unwrap_or("9999");
        let db = b.temporal.as_ref().and_then(|t| t.due_at.as_deref()).unwrap_or("9999");
        da.cmp(db).then_with(|| a.title.cmp(&b.title))
    });

    let mut bounties: Vec<BountyTrace> = nodes
        .values()
        .filter(|n| n.frontmatter.node_type == "bounty")
        .filter_map(|n| trace_bounty(&n.frontmatter.id, nodes, edges))
        .collect();
    bounties.sort_by(|a, b| a.bounty.title.cmp(&b.bounty.title));

    let mut next_actions: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| {
            matches!(n.frontmatter.node_type.as_str(), "task" | "habit" | "routine")
                && n.frontmatter.status == "active"
        })
        .map(NodeSummary::from)
        .collect();
    next_actions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    next_actions.truncate(15);

    let mut unresolved_problems: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| {
            matches!(
                n.frontmatter.node_type.as_str(),
                "problem" | "hardship" | "root_cause"
            ) && !is_satisfied_status(&n.frontmatter.status)
        })
        .map(NodeSummary::from)
        .collect();
    unresolved_problems.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    let mut recently_modified: Vec<NodeSummary> = nodes
        .values()
        .filter(|n| n.frontmatter.node_type != "root")
        .map(NodeSummary::from)
        .collect();
    recently_modified.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    recently_modified.truncate(10);

    DashboardSnapshot {
        life_areas: area_summaries,
        node_types: node_types.to_vec(),
        visions_and_missions,
        goal_progress,
        upcoming_milestones,
        blocked_items,
        bounties,
        next_actions,
        unresolved_problems,
        recently_modified,
    }
}
