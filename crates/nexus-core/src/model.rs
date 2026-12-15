use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema version for canonical Markdown node frontmatter.
pub const NODE_SCHEMA_VERSION: u32 = 1;

/// Canonical relationship types supported in Stage 1 (extensible in later stages).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationType {
    ParentOf,
    ChildOf,
    DependsOn,
    Blocks,
    Enables,
    ContributesTo,
    RelatedTo,
    CausedBy,
    Resolves,
    DerivedFrom,
    ScheduledFor,
    AchievedThrough,
    AlternativeTo,
    References,
    #[serde(untagged)]
    Custom(String),
}

impl RelationType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::ParentOf => "parent_of",
            Self::ChildOf => "child_of",
            Self::DependsOn => "depends_on",
            Self::Blocks => "blocks",
            Self::Enables => "enables",
            Self::ContributesTo => "contributes_to",
            Self::RelatedTo => "related_to",
            Self::CausedBy => "caused_by",
            Self::Resolves => "resolves",
            Self::DerivedFrom => "derived_from",
            Self::ScheduledFor => "scheduled_for",
            Self::AchievedThrough => "achieved_through",
            Self::AlternativeTo => "alternative_to",
            Self::References => "references",
            Self::Custom(s) => s.as_str(),
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "parent_of" => Self::ParentOf,
            "child_of" => Self::ChildOf,
            "depends_on" => Self::DependsOn,
            "blocks" => Self::Blocks,
            "enables" => Self::Enables,
            "contributes_to" => Self::ContributesTo,
            "related_to" => Self::RelatedTo,
            "caused_by" => Self::CausedBy,
            "resolves" => Self::Resolves,
            "derived_from" => Self::DerivedFrom,
            "scheduled_for" => Self::ScheduledFor,
            "achieved_through" => Self::AchievedThrough,
            "alternative_to" => Self::AlternativeTo,
            "references" => Self::References,
            other => Self::Custom(other.to_string()),
        }
    }
}

/// Portable typed edge stored in the source node's YAML frontmatter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation {
    pub to: String,
    #[serde(rename = "type")]
    pub rel_type: RelationType,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Epistemic & temporal classification separating real history from plans and hypotheticals.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporalKind {
    HistoricalFact,
    CurrentState,
    Scheduled,
    Planned,
    Hypothetical,
    Prediction,
    Outcome,
}

impl TemporalKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HistoricalFact => "historical_fact",
            Self::CurrentState => "current_state",
            Self::Scheduled => "scheduled",
            Self::Planned => "planned",
            Self::Hypothetical => "hypothetical",
            Self::Prediction => "prediction",
            Self::Outcome => "outcome",
        }
    }

    pub fn is_immutable_history(&self) -> bool {
        matches!(self, Self::HistoricalFact | Self::Outcome)
    }

    pub fn is_hypothetical_or_speculative(&self) -> bool {
        matches!(self, Self::Hypothetical | Self::Prediction)
    }
}

fn default_branch_id() -> String {
    "main".to_string()
}

/// Canonical temporal attributes stored inside a node's YAML frontmatter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TemporalMeta {
    pub kind: TemporalKind,
    #[serde(default = "default_branch_id")]
    pub branch_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_id: Option<String>,
    #[serde(default)]
    pub ai_generated: bool,
}

/// Unlock evaluation rule for Bounty or Milestone prerequisites (`all` = AND, `any` = OR).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnlockOperator {
    All,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockRule {
    pub operator: UnlockOperator,
}

/// Canonical YAML frontmatter for a NEXUS Markdown node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeFrontmatter {
    pub id: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(rename = "type", default = "default_node_type")]
    pub node_type: String,
    pub title: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life_area: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal: Option<TemporalMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlock_rule: Option<UnlockRule>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, serde_yaml::Value>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_schema_version() -> u32 {
    NODE_SCHEMA_VERSION
}

fn default_node_type() -> String {
    "topic".to_string()
}

fn default_status() -> String {
    "active".to_string()
}

/// Full in-memory representation of a canonical Markdown node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NexusNode {
    pub frontmatter: NodeFrontmatter,
    /// Markdown body content (excluding YAML frontmatter).
    pub body: String,
    /// Relative path from the vault root using forward slashes.
    pub relative_path: String,
    /// SHA-256 hex digest of the raw file bytes on disk.
    pub content_hash: String,
}

/// Lightweight node summary transferred to the UI for graph/mind-map rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeSummary {
    pub id: String,
    pub node_type: String,
    pub title: String,
    pub status: String,
    pub priority: Option<String>,
    pub life_area: Option<String>,
    pub tags: Vec<String>,
    pub relations: Vec<Relation>,
    pub temporal: Option<TemporalMeta>,
    pub unlock_rule: Option<UnlockRule>,
    #[serde(default)]
    pub properties: BTreeMap<String, serde_json::Value>,
    pub body: String,
    pub relative_path: String,
    pub content_hash: String,
    pub created_at: String,
    pub updated_at: String,
}

impl From<&NexusNode> for NodeSummary {
    fn from(node: &NexusNode) -> Self {
        let props = node
            .frontmatter
            .properties
            .iter()
            .filter_map(|(k, v)| serde_json::to_value(v).ok().map(|jv| (k.clone(), jv)))
            .collect();
        Self {
            id: node.frontmatter.id.clone(),
            node_type: node.frontmatter.node_type.clone(),
            title: node.frontmatter.title.clone(),
            status: node.frontmatter.status.clone(),
            priority: node.frontmatter.priority.clone(),
            life_area: node.frontmatter.life_area.clone(),
            tags: node.frontmatter.tags.clone(),
            relations: node.frontmatter.relations.clone(),
            temporal: node.frontmatter.temporal.clone(),
            unlock_rule: node.frontmatter.unlock_rule.clone(),
            properties: props,
            body: node.body.clone(),
            relative_path: node.relative_path.clone(),
            content_hash: node.content_hash.clone(),
            created_at: node.frontmatter.created_at.clone(),
            updated_at: node.frontmatter.updated_at.clone(),
        }
    }
}

/// View-specific metadata stored in `.nexus/views/mindmaps/root.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindMapViewState {
    pub root_id: String,
    #[serde(default)]
    pub collapsed_ids: Vec<String>,
    /// Ordered child IDs per parent node so sibling ordering persists across reopens.
    #[serde(default)]
    pub child_order: BTreeMap<String, Vec<String>>,
    /// Branch color overrides keyed by node ID.
    #[serde(default)]
    pub branch_colors: BTreeMap<String, String>,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub pan_x: f64,
    #[serde(default)]
    pub pan_y: f64,
}

fn default_zoom() -> f64 {
    1.0
}

/// Complete snapshot returned to the frontend when opening or refreshing a vault.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSnapshot {
    pub vault_path: String,
    pub vault_name: String,
    pub root_id: String,
    pub nodes: Vec<NodeSummary>,
    pub view_state: MindMapViewState,
    pub rebuilt_from_markdown: bool,
}

/// Input payload for creating a new child or sibling node.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNodeRequest {
    pub parent_id: Option<String>,
    pub insert_after_id: Option<String>,
    pub title: String,
    pub node_type: Option<String>,
    pub life_area: Option<String>,
    pub priority: Option<String>,
    pub body: Option<String>,
    #[serde(default)]
    pub temporal: Option<TemporalMeta>,
    #[serde(default)]
    pub unlock_rule: Option<UnlockRule>,
}

/// Input payload for updating an existing node's canonical content.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNodeRequest {
    pub id: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub status: Option<String>,
    pub node_type: Option<String>,
    pub priority: Option<String>,
    pub life_area: Option<String>,
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub temporal: Option<TemporalMeta>,
    #[serde(default)]
    pub unlock_rule: Option<UnlockRule>,
    #[serde(default)]
    pub properties: Option<BTreeMap<String, serde_json::Value>>,
    /// Optional expected content hash for optimistic conflict detection against external edits.
    pub expected_hash: Option<String>,
}

/// Indicates whether an edge came from canonical YAML frontmatter or inline Markdown `[[wiki links]]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeOrigin {
    Frontmatter,
    WikiLink,
}

/// Resolved edge between two canonical nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub source_id: String,
    pub target_id: String,
    pub rel_type: String,
    pub required: bool,
    pub note: Option<String>,
    pub origin: EdgeOrigin,
}

/// Full global graph projection sharing the exact canonical nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSnapshot {
    pub root_id: String,
    pub nodes: Vec<NodeSummary>,
    pub edges: Vec<GraphEdge>,
    pub orphan_ids: Vec<String>,
    pub shared_node_ids: Vec<String>,
}

/// Cycle-safe Back-to-Root analysis and neighborhood context for a selected node.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeGraphAnalysis {
    pub node_id: String,
    pub outgoing: Vec<GraphEdge>,
    pub backlinks: Vec<GraphEdge>,
    /// Up to `max_paths` cycle-safe paths ordered from Root -> ... -> `node_id`.
    pub paths_to_root: Vec<Vec<String>>,
    /// Upstream prerequisite node IDs (`depends_on` / `caused_by`).
    pub prerequisite_ids: Vec<String>,
    /// Downstream affected node IDs (`parent_of`, `enables`, `blocks`, reverse `depends_on`).
    pub downstream_ids: Vec<String>,
    /// Parent node IDs referencing this node via `parent_of` (shared when > 1).
    pub parent_ids: Vec<String>,
    pub is_orphan: bool,
}

/// Request payload for adding or removing a canonical typed relationship.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationMutationRequest {
    pub source_id: String,
    pub target_id: String,
    pub rel_type: String,
    pub required: Option<bool>,
    pub note: Option<String>,
}

/// Canonical timeline branch definition stored in `.nexus/config/branches.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineBranch {
    pub id: String,
    pub name: String,
    pub parent_branch_id: Option<String>,
    pub fork_node_id: Option<String>,
    pub reset_line_id: Option<String>,
    pub description: Option<String>,
    pub is_hypothetical: bool,
    pub created_at: String,
}

/// Captured per-node state inside an immutable Reset Line checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointNodeState {
    pub node_id: String,
    pub title: String,
    pub status: String,
    pub temporal_kind: Option<TemporalKind>,
    pub branch_id: String,
    pub due_at: Option<String>,
    pub start_at: Option<String>,
    pub content_hash: String,
}

/// Immutable Reset Line decision checkpoint stored in `.nexus/snapshots/<id>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetCheckpoint {
    pub id: String,
    pub label: String,
    pub branch_id: String,
    pub created_at: String,
    pub notes: Option<String>,
    pub node_states: Vec<CheckpointNodeState>,
}

/// Timeline projection returned to the frontend, derived from canonical nodes & branches.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSnapshot {
    pub root_id: String,
    pub branches: Vec<TimelineBranch>,
    pub checkpoints: Vec<ResetCheckpoint>,
    pub items: Vec<NodeSummary>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDiffEntry {
    pub node_id: String,
    pub title: String,
    pub change_kind: String,
    pub baseline_summary: String,
    pub target_summary: String,
}

/// Comparison between actual (`main`) timeline and a hypothetical branch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchComparison {
    pub base_branch_id: String,
    pub compare_branch_id: String,
    pub immutable_history_count: usize,
    pub base_only_nodes: Vec<NodeSummary>,
    pub compare_only_nodes: Vec<NodeSummary>,
    pub alternative_pairs: Vec<NodeDiffEntry>,
}

/// Intended (Reset Line checkpoint) vs. Actual current state comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointComparison {
    pub checkpoint_id: String,
    pub checkpoint_label: String,
    pub branch_id: String,
    pub diffs: Vec<NodeDiffEntry>,
    pub completed_outcomes: Vec<NodeSummary>,
    pub unchanged_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBranchRequest {
    pub name: String,
    pub parent_branch_id: Option<String>,
    pub fork_node_id: Option<String>,
    pub reset_line_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkNodeRequest {
    pub source_node_id: String,
    pub branch_id: String,
    pub title: Option<String>,
    pub kind: Option<TemporalKind>,
    pub start_at: Option<String>,
    pub due_at: Option<String>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCheckpointRequest {
    pub label: String,
    pub branch_id: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreCheckpointRequest {
    pub checkpoint_id: String,
    pub create_fallback_branch: bool,
    pub fallback_branch_name: Option<String>,
}

/// Canonical user-configurable Node Type entry stored in `.nexus/config/types.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeTypeDefinition {
    pub id: String,
    pub label: String,
    pub color: String,
    pub description: Option<String>,
    pub is_custom: bool,
}

/// Canonical Life Area entry stored in `.nexus/config/life_areas.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifeAreaDefinition {
    pub id: String,
    pub label: String,
    pub color: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BountyPrereqStatus {
    pub node_id: String,
    pub title: String,
    pub node_type: String,
    pub status: String,
    pub life_area: Option<String>,
    pub required: bool,
    pub is_satisfied: bool,
    pub depth: usize,
    pub rel_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BountyTrace {
    pub bounty: NodeSummary,
    pub operator: UnlockOperator,
    pub is_eligible: bool,
    pub mandatory_total: usize,
    pub mandatory_satisfied: usize,
    pub optional_total: usize,
    pub optional_satisfied: usize,
    pub progress_percent: f64,
    pub prerequisites: Vec<BountyPrereqStatus>,
    pub related_life_areas: Vec<String>,
    pub blocked_by_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalProgressItem {
    pub node: NodeSummary,
    pub completed_children: usize,
    pub total_children: usize,
    pub progress_percent: f64,
    pub is_blocked: bool,
    pub blocked_by_titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifeAreaSummary {
    pub area: LifeAreaDefinition,
    pub total_nodes: usize,
    pub active_goals: usize,
    pub completed_nodes: usize,
    pub bounty_count: usize,
}

/// Mission Control dashboard derived purely from canonical vault nodes & edges.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSnapshot {
    pub life_areas: Vec<LifeAreaSummary>,
    pub node_types: Vec<NodeTypeDefinition>,
    pub visions_and_missions: Vec<NodeSummary>,
    pub goal_progress: Vec<GoalProgressItem>,
    pub upcoming_milestones: Vec<NodeSummary>,
    pub blocked_items: Vec<GoalProgressItem>,
    pub bounties: Vec<BountyTrace>,
    pub next_actions: Vec<NodeSummary>,
    pub unresolved_problems: Vec<NodeSummary>,
    pub recently_modified: Vec<NodeSummary>,
}

/// Freeform Canvas item kinds (persisted in `.nexus/views/canvases/default.json`, separate from node prose).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasItemKind {
    Node,
    Sticky,
    Rect,
    Diamond,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasItem {
    pub id: String,
    pub kind: CanvasItemKind,
    /// When `kind == Node`, references the canonical ULID without duplicating node content.
    pub node_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub text: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasConnector {
    pub id: String,
    pub from_item_id: String,
    pub to_item_id: String,
    pub label: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasStroke {
    pub id: String,
    pub color: String,
    pub width: f64,
    pub points: Vec<CanvasPoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasViewState {
    #[serde(default)]
    pub items: Vec<CanvasItem>,
    #[serde(default)]
    pub connectors: Vec<CanvasConnector>,
    #[serde(default)]
    pub strokes: Vec<CanvasStroke>,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub pan_x: f64,
    #[serde(default)]
    pub pan_y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultValidationReport {
    pub total_nodes: usize,
    pub total_edges: usize,
    pub orphan_count: usize,
    pub dangling_relations: Vec<String>,
    pub duplicate_title_groups: Vec<Vec<String>>,
    pub sqlite_rebuilt: bool,
}
