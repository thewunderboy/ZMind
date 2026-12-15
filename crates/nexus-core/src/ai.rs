use crate::graph;
use crate::model::{
    CreateNodeRequest, GraphEdge, NexusNode, NodeGraphAnalysis, RelationMutationRequest,
    TemporalKind, TemporalMeta, UpdateNodeRequest,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use ulid::Ulid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    Disabled,
    OfflineHeuristic,
    OpenAiCompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub provider_kind: AiProviderKind,
    pub endpoint_url: Option<String>,
    pub model: Option<String>,
    pub keychain_account: Option<String>,
    pub context_budget_chars: usize,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider_kind: AiProviderKind::Disabled,
            endpoint_url: Some("http://127.0.0.1:11434/v1/chat/completions".to_string()),
            model: Some("llama3.2".to_string()),
            keychain_account: Some("default".to_string()),
            context_budget_chars: 8000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalMcpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub require_confirmation: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPolicyConfig {
    /// Disabled by default until explicitly enabled by the user.
    pub enabled: bool,
    /// Stage 5 enforces read-only server operations.
    pub read_only: bool,
    /// Explicit Life Area allowlist (empty = deny all area-scoped nodes unless in `allowedNodeIds`).
    pub allowed_life_areas: Vec<String>,
    /// Hard-denied Life Areas (evaluated before allowlists).
    pub denied_life_areas: Vec<String>,
    /// Hard-denied tags (e.g., private/secret).
    pub denied_tags: Vec<String>,
    /// Explicit per-node allowlist for targeted sharing.
    pub allowed_node_ids: Vec<String>,
    /// Whether nodes without a `life_area` may be exposed when MCP is enabled.
    pub allow_unassigned_topics: bool,
    pub max_nodes_per_query: usize,
    pub max_context_chars: usize,
    #[serde(default)]
    pub external_mcp_servers: Vec<ExternalMcpServerConfig>,
}

impl Default for McpPolicyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            read_only: true,
            allowed_life_areas: Vec::new(),
            denied_life_areas: vec!["finance".to_string(), "health".to_string()],
            denied_tags: vec![
                "private".to_string(),
                "secret".to_string(),
                "restricted".to_string(),
            ],
            allowed_node_ids: Vec::new(),
            allow_unassigned_topics: false,
            max_nodes_per_query: 12,
            max_context_chars: 8000,
            external_mcp_servers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMcpSettings {
    pub ai: AiConfig,
    pub mcp: McpPolicyConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub timestamp: String,
    pub actor: String,
    pub action: String,
    pub target_ids: Vec<String>,
    pub allowed: bool,
    pub reason: String,
    pub chars_returned: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalKind {
    CreateNode,
    AddRelation,
    UpdateNode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProposal {
    pub id: String,
    pub created_at: String,
    pub provider: String,
    pub rationale: String,
    pub kind: ProposalKind,
    pub status: ProposalStatus,
    pub source_node_ids: Vec<String>,
    pub create_node: Option<CreateNodeRequest>,
    pub add_relation: Option<RelationMutationRequest>,
    pub update_node: Option<UpdateNodeRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedContextItem {
    pub id: String,
    pub title: String,
    pub node_type: String,
    pub status: String,
    pub life_area: Option<String>,
    pub tags: Vec<String>,
    pub excerpt: String,
    pub hop_distance: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedContextBundle {
    pub seed_id: String,
    pub items: Vec<ScopedContextItem>,
    pub edges: Vec<GraphEdge>,
    pub total_chars: usize,
    pub truncated: bool,
    pub denied_neighbor_count: usize,
}

/// Evaluates least-privilege authorization for a single canonical node.
pub fn is_node_authorized(node: &NexusNode, policy: &McpPolicyConfig) -> Result<(), String> {
    if !policy.enabled {
        return Err("MCP server access is disabled in vault policy".to_string());
    }
    for tag in &node.frontmatter.tags {
        let lower = tag.trim().to_lowercase();
        if policy
            .denied_tags
            .iter()
            .any(|d| d.trim().to_lowercase() == lower)
        {
            return Err(format!("Node '{}' carries denied tag '{}'", node.frontmatter.title, tag));
        }
    }
    if let Some(area) = &node.frontmatter.life_area {
        let lower = area.trim().to_lowercase();
        if policy
            .denied_life_areas
            .iter()
            .any(|d| d.trim().to_lowercase() == lower)
        {
            return Err(format!("Life area '{}' is restricted by policy", area));
        }
        if policy.allowed_node_ids.contains(&node.frontmatter.id)
            || policy
                .allowed_life_areas
                .iter()
                .any(|a| a.trim().to_lowercase() == lower)
        {
            return Ok(());
        }
        return Err(format!("Life area '{}' is not in allowed_life_areas", area));
    }

    if policy.allowed_node_ids.contains(&node.frontmatter.id) || policy.allow_unassigned_topics {
        Ok(())
    } else {
        Err("Unassigned topics require explicit allow_unassigned_topics or node allowlist".to_string())
    }
}

/// Retrieves a bounded k-hop graph neighborhood within `max_nodes` and `max_chars` budgets.
pub fn retrieve_scoped_context(
    seed_id: &str,
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
    policy: &McpPolicyConfig,
    max_depth: usize,
    enforce_policy: bool,
) -> Result<ScopedContextBundle, String> {
    let seed = nodes
        .get(seed_id)
        .ok_or_else(|| format!("Node not found: {seed_id}"))?;
    if enforce_policy {
        is_node_authorized(seed, policy)?;
    }

    let max_nodes = policy.max_nodes_per_query.max(1);
    let max_chars = policy.max_context_chars.max(256);

    let mut visited = HashSet::from([seed_id.to_string()]);
    let mut queue = VecDeque::new();
    queue.push_back((seed_id.to_string(), 0usize));

    let mut items = Vec::new();
    let mut total_chars = 0usize;
    let mut truncated = false;
    let mut denied_neighbor_count = 0usize;
    let mut included_ids = HashSet::new();

    while let Some((curr_id, depth)) = queue.pop_front() {
        if items.len() >= max_nodes {
            truncated = true;
            break;
        }
        let Some(node) = nodes.get(&curr_id) else {
            continue;
        };
        if enforce_policy && is_node_authorized(node, policy).is_err() {
            denied_neighbor_count += 1;
            continue;
        }

        let remaining = max_chars.saturating_sub(total_chars);
        if remaining < 64 && !items.is_empty() {
            truncated = true;
            break;
        }

        let excerpt_cap = remaining.min(900);
        let excerpt: String = node.body.chars().take(excerpt_cap).collect();
        if excerpt.len() < node.body.len() {
            truncated = true;
        }
        let item_chars = node.frontmatter.title.len() + excerpt.len() + 48;
        total_chars += item_chars;
        included_ids.insert(curr_id.clone());

        items.push(ScopedContextItem {
            id: node.frontmatter.id.clone(),
            title: node.frontmatter.title.clone(),
            node_type: node.frontmatter.node_type.clone(),
            status: node.frontmatter.status.clone(),
            life_area: node.frontmatter.life_area.clone(),
            tags: node.frontmatter.tags.clone(),
            excerpt,
            hop_distance: depth,
        });

        if depth < max_depth {
            for edge in edges {
                let neighbor = if edge.source_id == curr_id {
                    Some(&edge.target_id)
                } else if edge.target_id == curr_id {
                    Some(&edge.source_id)
                } else {
                    None
                };
                if let Some(nid) = neighbor {
                    if visited.insert(nid.clone()) {
                        queue.push_back((nid.clone(), depth + 1));
                    }
                }
            }
        }
    }

    let scoped_edges: Vec<GraphEdge> = edges
        .iter()
        .filter(|e| included_ids.contains(&e.source_id) && included_ids.contains(&e.target_id))
        .cloned()
        .collect();

    Ok(ScopedContextBundle {
        seed_id: seed_id.to_string(),
        items,
        edges: scoped_edges,
        total_chars,
        truncated,
        denied_neighbor_count,
    })
}

/// Provider-independent AI suggestion trait. Implementations must ONLY produce draft proposals.
pub trait AiProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn propose_for_node(
        &self,
        root_id: &str,
        focus: &NexusNode,
        context: &ScopedContextBundle,
        all_nodes: &HashMap<String, NexusNode>,
        analysis: &NodeGraphAnalysis,
    ) -> Result<Vec<AiProposal>, String>;
}

pub struct DisabledAiProvider;

impl AiProvider for DisabledAiProvider {
    fn id(&self) -> &'static str {
        "disabled"
    }

    fn propose_for_node(
        &self,
        _root_id: &str,
        _focus: &NexusNode,
        _context: &ScopedContextBundle,
        _all_nodes: &HashMap<String, NexusNode>,
        _analysis: &NodeGraphAnalysis,
    ) -> Result<Vec<AiProposal>, String> {
        Err("AI suggestions are currently disabled. Enable Offline Heuristic or configure a provider.".to_string())
    }
}

/// Offline structural & personal-OS suggestion engine requiring zero network or LLM runtime.
pub struct OfflineHeuristicAiProvider;

impl AiProvider for OfflineHeuristicAiProvider {
    fn id(&self) -> &'static str {
        "offline_heuristic"
    }

    fn propose_for_node(
        &self,
        root_id: &str,
        focus: &NexusNode,
        context: &ScopedContextBundle,
        all_nodes: &HashMap<String, NexusNode>,
        analysis: &NodeGraphAnalysis,
    ) -> Result<Vec<AiProposal>, String> {
        let mut proposals = Vec::new();
        let now = Utc::now().to_rfc3339();
        let focus_id = focus.frontmatter.id.clone();

        // 1. If node is an orphan, propose connecting it under Root.
        if analysis.is_orphan && focus_id != root_id {
            proposals.push(AiProposal {
                id: Ulid::new().to_string(),
                created_at: now.clone(),
                provider: self.id().to_string(),
                rationale: format!(
                    "Node '{}' is currently an orphan disconnected from Root. Link under Root to restore Back-to-Root traceability.",
                    focus.frontmatter.title
                ),
                kind: ProposalKind::AddRelation,
                status: ProposalStatus::Pending,
                source_node_ids: vec![root_id.to_string(), focus_id.clone()],
                create_node: None,
                add_relation: Some(RelationMutationRequest {
                    source_id: root_id.to_string(),
                    target_id: focus_id.clone(),
                    rel_type: "parent_of".to_string(),
                    required: Some(true),
                    note: Some("Suggested by offline Back-to-Root analyzer".to_string()),
                }),
                update_node: None,
            });
        }

        // 2. If node body mentions titles of other existing nodes without formal `related_to`/`depends_on` edges, suggest linking.
        let body_lower = focus.body.to_lowercase();
        for other in all_nodes.values() {
            let oid = &other.frontmatter.id;
            if oid == &focus_id || oid == root_id {
                continue;
            }
            let title_lower = other.frontmatter.title.trim().to_lowercase();
            if title_lower.len() >= 4
                && body_lower.contains(&title_lower)
                && !analysis.outgoing.iter().any(|e| &e.target_id == oid)
            {
                proposals.push(AiProposal {
                    id: Ulid::new().to_string(),
                    created_at: now.clone(),
                    provider: self.id().to_string(),
                    rationale: format!(
                        "Note body mentions '{}' ({}); propose adding an explicit `related_to` graph edge.",
                        other.frontmatter.title, other.frontmatter.node_type
                    ),
                    kind: ProposalKind::AddRelation,
                    status: ProposalStatus::Pending,
                    source_node_ids: vec![focus_id.clone(), oid.clone()],
                    create_node: None,
                    add_relation: Some(RelationMutationRequest {
                        source_id: focus_id.clone(),
                        target_id: oid.clone(),
                        rel_type: "related_to".to_string(),
                        required: Some(false),
                        note: Some("Mentioned in note body".to_string()),
                    }),
                    update_node: None,
                });
                if proposals.len() >= 3 {
                    break;
                }
            }
        }

        // 3. If node is a Goal, Bounty, or Problem with no child tasks yet, propose a concrete next-action task (marked ai_generated=true).
        if matches!(
            focus.frontmatter.node_type.as_str(),
            "goal" | "bounty" | "problem" | "hardship"
        ) && !focus
            .frontmatter
            .relations
            .iter()
            .any(|r| r.rel_type.as_str() == "parent_of")
        {
            let action_title = if matches!(focus.frontmatter.node_type.as_str(), "problem" | "hardship")
            {
                format!("Investigate root cause of {}", focus.frontmatter.title)
            } else {
                format!("Define first milestone for {}", focus.frontmatter.title)
            };

            proposals.push(AiProposal {
                id: Ulid::new().to_string(),
                created_at: now,
                provider: self.id().to_string(),
                rationale: format!(
                    "{} '{}' has no child action items yet (context budget used: {} chars).",
                    focus.frontmatter.node_type, focus.frontmatter.title, context.total_chars
                ),
                kind: ProposalKind::CreateNode,
                status: ProposalStatus::Pending,
                source_node_ids: vec![focus_id.clone()],
                create_node: Some(CreateNodeRequest {
                    parent_id: Some(focus_id),
                    title: action_title,
                    node_type: Some("task".to_string()),
                    life_area: focus.frontmatter.life_area.clone(),
                    body: Some("Draft action item generated offline for user review.".to_string()),
                    temporal: Some(TemporalMeta {
                        kind: TemporalKind::Prediction,
                        branch_id: "main".to_string(),
                        start_at: None,
                        end_at: None,
                        due_at: None,
                        confidence: Some(0.7),
                        checkpoint_id: None,
                        ai_generated: true,
                    }),
                    ..Default::default()
                }),
                add_relation: None,
                update_node: None,
            });
        }

        let _ = graph::compute_parent_ids(&focus.frontmatter.id, &context.edges);
        Ok(proposals)
    }
}
