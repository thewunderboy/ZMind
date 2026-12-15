use crate::ai::{
    self, AiMcpSettings, AiProposal, AiProvider, AiProviderKind, AuditEntry, DisabledAiProvider,
    OfflineHeuristicAiProvider, ProposalKind, ProposalStatus, ScopedContextBundle,
};
use crate::graph;
use crate::index::{IndexError, VaultIndex};
use crate::markdown::{
    node_filename, parse_markdown_node, serialize_markdown_node, sha256_hex, MarkdownError,
};
use crate::model::{
    BountyTrace, BranchComparison, CanvasViewState, CheckpointComparison, CreateBranchRequest,
    CreateCheckpointRequest, CreateNodeRequest, DashboardSnapshot, ForkNodeRequest, GraphSnapshot,
    LifeAreaDefinition, MindMapViewState, NexusNode, NodeFrontmatter, NodeGraphAnalysis,
    NodeSummary, NodeTypeDefinition, Relation, RelationMutationRequest, RelationType,
    ResetCheckpoint, RestoreCheckpointRequest, TemporalKind, TemporalMeta, TimelineBranch,
    TimelineSnapshot, UpdateNodeRequest, VaultSnapshot, VaultValidationReport,
    NODE_SCHEMA_VERSION,
};
use crate::personal_os;
use crate::temporal::{self, MAIN_BRANCH_ID};
use chrono::Utc;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;
use ulid::Ulid;
use walkdir::WalkDir;

const NEXUS_DIR: &str = ".nexus";
const INDEX_DB_NAME: &str = "index.sqlite";
const VIEW_MINDMAP_REL: &str = ".nexus/views/mindmaps/root.json";
const VIEW_CANVAS_REL: &str = ".nexus/views/canvases/default.json";
const EXPORTS_DIR: &str = ".nexus/exports";
const BRANCHES_REL: &str = ".nexus/config/branches.yaml";
const TYPES_REL: &str = ".nexus/config/types.yaml";
const LIFE_AREAS_REL: &str = ".nexus/config/life_areas.yaml";
const AI_MCP_REL: &str = ".nexus/config/ai_mcp.yaml";
const PROPOSALS_DIR: &str = ".nexus/proposals";
const AUDIT_LOG_REL: &str = ".nexus/audit.jsonl";
const SNAPSHOTS_DIR: &str = ".nexus/snapshots";
const NODES_DIR: &str = "nodes";

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("markdown error: {0}")]
    Markdown(#[from] MarkdownError),
    #[error("index error: {0}")]
    Index(#[from] IndexError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("yaml error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("node not found: {0}")]
    NodeNotFound(String),
    #[error("cannot delete root node")]
    CannotDeleteRoot,
    #[error("immutable history protection: {0}")]
    ImmutableHistory(String),
    #[error("timeline branch not found: {0}")]
    BranchNotFound(String),
    #[error("reset checkpoint not found: {0}")]
    CheckpointNotFound(String),
    #[error("external edit conflict on node {id}: expected hash {expected}, found {actual}")]
    Conflict {
        id: String,
        expected: String,
        actual: String,
    },
    #[error("invalid vault path: {0}")]
    InvalidVaultPath(String),
}

pub struct VaultService {
    root_path: PathBuf,
    nodes: HashMap<String, NexusNode>,
    index: VaultIndex,
    view_state: MindMapViewState,
    branches: Vec<TimelineBranch>,
    checkpoints: Vec<ResetCheckpoint>,
    node_types: Vec<NodeTypeDefinition>,
    life_areas: Vec<LifeAreaDefinition>,
    ai_mcp: AiMcpSettings,
}

impl VaultService {
    /// Opens an existing vault or bootstraps a new NEXUS Markdown vault with a Root node.
    ///
    /// Always scans canonical `.md` files and rebuilds `.nexus/index.sqlite` if missing or stale
    /// so deleting SQLite never loses graph or node state.
    pub fn open_or_init(vault_path: &Path) -> Result<(Self, bool), VaultError> {
        if vault_path.as_os_str().is_empty() {
            return Err(VaultError::InvalidVaultPath("empty path".to_string()));
        }
        fs::create_dir_all(vault_path)?;
        fs::create_dir_all(vault_path.join(NEXUS_DIR).join("views").join("mindmaps"))?;
        fs::create_dir_all(vault_path.join(NEXUS_DIR).join("config"))?;
        fs::create_dir_all(vault_path.join(SNAPSHOTS_DIR))?;
        fs::create_dir_all(vault_path.join(PROPOSALS_DIR))?;
        fs::create_dir_all(vault_path.join(NODES_DIR))?;

        let db_path = vault_path.join(NEXUS_DIR).join(INDEX_DB_NAME);
        let index_existed = db_path.exists();
        let mut index = VaultIndex::open(&db_path)?;

        let mut nodes = Self::scan_markdown_files(vault_path)?;
        let mut view_state = Self::load_view_state(vault_path)?;
        let branches = Self::load_or_init_branches(vault_path)?;
        let checkpoints = Self::load_checkpoints(vault_path)?;
        let node_types = Self::load_or_init_node_types(vault_path)?;
        let life_areas = Self::load_or_init_life_areas(vault_path)?;
        let ai_mcp = Self::load_or_init_ai_mcp(vault_path)?;

        // Ensure a canonical Root node exists if the vault is brand new or has no root.
        let root_id = Self::ensure_root_node(vault_path, &mut nodes, &mut view_state)?;
        view_state.root_id = root_id.clone();

        // Rebuild derived index deterministically from canonical Markdown files.
        let node_vec: Vec<NexusNode> = nodes.values().cloned().collect();
        let resolved_edges = graph::resolve_all_edges(&nodes);
        index.rebuild_all(&node_vec, &resolved_edges)?;
        index.set_meta("root_id", &root_id)?;

        Self::save_view_state_to_disk(vault_path, &view_state)?;

        let service = Self {
            root_path: vault_path.to_path_buf(),
            nodes,
            index,
            view_state,
            branches,
            checkpoints,
            node_types,
            life_areas,
            ai_mcp,
        };
        Ok((service, !index_existed))
    }

    pub fn vault_path(&self) -> &Path {
        &self.root_path
    }

    pub fn snapshot(&self, rebuilt_from_markdown: bool) -> VaultSnapshot {
        let vault_name = self
            .root_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("NEXUS Vault")
            .to_string();

        let mut nodes: Vec<NodeSummary> = self.nodes.values().map(NodeSummary::from).collect();
        nodes.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));

        VaultSnapshot {
            vault_path: self.root_path.to_string_lossy().to_string(),
            vault_name,
            root_id: self.view_state.root_id.clone(),
            nodes,
            view_state: self.view_state.clone(),
            rebuilt_from_markdown,
        }
    }

    /// Re-scans the vault from disk (used when FSEvents detects external Markdown changes).
    pub fn reload_from_disk(&mut self) -> Result<VaultSnapshot, VaultError> {
        let mut nodes = Self::scan_markdown_files(&self.root_path)?;
        let mut view_state = Self::load_view_state(&self.root_path)?;
        let branches = Self::load_or_init_branches(&self.root_path)?;
        let checkpoints = Self::load_checkpoints(&self.root_path)?;
        let node_types = Self::load_or_init_node_types(&self.root_path)?;
        let life_areas = Self::load_or_init_life_areas(&self.root_path)?;
        let ai_mcp = Self::load_or_init_ai_mcp(&self.root_path)?;
        let root_id = Self::ensure_root_node(&self.root_path, &mut nodes, &mut view_state)?;
        view_state.root_id = root_id.clone();

        let node_vec: Vec<NexusNode> = nodes.values().cloned().collect();
        let resolved_edges = graph::resolve_all_edges(&nodes);
        self.index.rebuild_all(&node_vec, &resolved_edges)?;
        self.index.set_meta("root_id", &root_id)?;
        Self::save_view_state_to_disk(&self.root_path, &view_state)?;

        self.nodes = nodes;
        self.view_state = view_state;
        self.branches = branches;
        self.checkpoints = checkpoints;
        self.node_types = node_types;
        self.life_areas = life_areas;
        self.ai_mcp = ai_mcp;
        Ok(self.snapshot(true))
    }

    /// Creates a new Markdown node and links it from `parent_id` via `parent_of`.
    pub fn create_node(&mut self, req: CreateNodeRequest) -> Result<NodeSummary, VaultError> {
        let parent_id = req
            .parent_id
            .clone()
            .unwrap_or_else(|| self.view_state.root_id.clone());

        if !self.nodes.contains_key(&parent_id) {
            return Err(VaultError::NodeNotFound(parent_id));
        }

        let id = Ulid::new().to_string();
        let now = Utc::now().to_rfc3339();
        let title = if req.title.trim().is_empty() {
            "New Topic".to_string()
        } else {
            req.title.trim().to_string()
        };

        if let Some(ref t) = req.temporal {
            if t.ai_generated && t.kind == TemporalKind::HistoricalFact {
                return Err(VaultError::ImmutableHistory(
                    "AI-generated items cannot be marked as historical_fact".to_string(),
                ));
            }
        }

        let fm = NodeFrontmatter {
            id: id.clone(),
            schema_version: NODE_SCHEMA_VERSION,
            node_type: req.node_type.unwrap_or_else(|| "topic".to_string()),
            title: title.clone(),
            status: "active".to_string(),
            priority: req.priority,
            life_area: req.life_area,
            tags: Vec::new(),
            relations: vec![Relation {
                to: parent_id.clone(),
                rel_type: RelationType::ChildOf,
                required: true,
                note: None,
            }],
            temporal: req.temporal,
            unlock_rule: req.unlock_rule,
            properties: Default::default(),
            created_at: now.clone(),
            updated_at: now.clone(),
        };

        let body = req.body.unwrap_or_default();
        let rel_path = format!("{}/{}", NODES_DIR, node_filename(&title, &id));
        let new_node = self.write_node_file(&rel_path, fm, body)?;

        // Add authoritative `parent_of` edge on parent node.
        let mut parent = self
            .nodes
            .get(&parent_id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(parent_id.clone()))?;

        if !parent
            .frontmatter
            .relations
            .iter()
            .any(|r| r.to == id && r.rel_type == RelationType::ParentOf)
        {
            parent.frontmatter.relations.push(Relation {
                to: id.clone(),
                rel_type: RelationType::ParentOf,
                required: true,
                note: None,
            });
            parent.frontmatter.updated_at = now;
            let parent_path = parent.relative_path.clone();
            let updated_parent =
                self.write_node_file(&parent_path, parent.frontmatter, parent.body)?;
            self.nodes.insert(parent_id.clone(), updated_parent);
        }

        // Maintain ordered sibling list in view state.
        let order = self
            .view_state
            .child_order
            .entry(parent_id.clone())
            .or_default();
        if let Some(after_id) = req.insert_after_id {
            if let Some(pos) = order.iter().position(|x| x == &after_id) {
                order.insert(pos + 1, id.clone());
            } else {
                order.push(id.clone());
            }
        } else {
            order.push(id.clone());
        }
        Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;

        let summary = NodeSummary::from(&new_node);
        self.nodes.insert(id.clone(), new_node);
        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        if let Some(parent_node) = self.nodes.get(&parent_id) {
            self.index
                .upsert_node_with_edges(parent_node, &resolved_edges)?;
        }
        if let Some(created_node) = self.nodes.get(&id) {
            self.index
                .upsert_node_with_edges(created_node, &resolved_edges)?;
        }
        Ok(summary)
    }

    /// Updates an existing node's canonical frontmatter and/or Markdown body.
    pub fn update_node(&mut self, req: UpdateNodeRequest) -> Result<NodeSummary, VaultError> {
        let mut node = self
            .nodes
            .get(&req.id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(req.id.clone()))?;

        let abs = self.root_path.join(&node.relative_path);
        let disk_bytes = fs::read(&abs)?;
        let actual = sha256_hex(&disk_bytes);

        if actual != node.content_hash {
            return Err(VaultError::Conflict {
                id: req.id,
                expected: node.content_hash,
                actual,
            });
        }

        if let Some(expected) = req.expected_hash {
            if actual != expected {
                return Err(VaultError::Conflict {
                    id: req.id,
                    expected,
                    actual,
                });
            }
        }

        if let Some(title) = req.title {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                node.frontmatter.title = trimmed.to_string();
            }
        }
        if let Some(body) = req.body {
            node.body = body;
        }
        if let Some(status) = req.status {
            node.frontmatter.status = status;
        }
        if let Some(node_type) = req.node_type {
            node.frontmatter.node_type = node_type;
        }
        if let Some(priority) = req.priority {
            node.frontmatter.priority = if priority.trim().is_empty() {
                None
            } else {
                Some(priority)
            };
        }
        if let Some(life_area) = req.life_area {
            node.frontmatter.life_area = if life_area.trim().is_empty() {
                None
            } else {
                Some(life_area)
            };
        }
        if let Some(unlock_rule) = req.unlock_rule {
            node.frontmatter.unlock_rule = Some(unlock_rule);
        }
        if let Some(props) = req.properties {
            let yaml_props = props
                .into_iter()
                .filter_map(|(k, v)| serde_yaml::to_value(v).ok().map(|yv| (k, yv)))
                .collect();
            node.frontmatter.properties = yaml_props;
        }
        if let Some(tags) = req.tags {
            node.frontmatter.tags = tags;
        }
        if let Some(next_temporal) = req.temporal {
            if next_temporal.ai_generated && next_temporal.kind == TemporalKind::HistoricalFact {
                return Err(VaultError::ImmutableHistory(
                    "AI-generated predictions cannot be saved as historical_fact".to_string(),
                ));
            }
            if let Some(existing_t) = &node.frontmatter.temporal {
                if existing_t.kind.is_immutable_history()
                    && (next_temporal.kind.is_hypothetical_or_speculative()
                        || next_temporal.branch_id != existing_t.branch_id)
                {
                    return Err(VaultError::ImmutableHistory(format!(
                        "Node '{}' is {} on branch '{}' and cannot be turned into a hypothetical scenario; fork an alternative instead",
                        node.frontmatter.title,
                        existing_t.kind.as_str(),
                        existing_t.branch_id
                    )));
                }
            }
            node.frontmatter.temporal = Some(next_temporal);
        }
        node.frontmatter.updated_at = Utc::now().to_rfc3339();

        let rel_path = node.relative_path.clone();
        let updated = self.write_node_file(&rel_path, node.frontmatter, node.body)?;
        let summary = NodeSummary::from(&updated);
        self.nodes.insert(req.id.clone(), updated);
        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        if let Some(saved) = self.nodes.get(&req.id) {
            self.index
                .upsert_node_with_edges(saved, &resolved_edges)?;
        }
        Ok(summary)
    }

    /// Deletes a node and its unshared descendants, preserving nodes referenced by surviving parents.
    pub fn delete_subtree(&mut self, target_id: &str) -> Result<Vec<NodeSummary>, VaultError> {
        if target_id == self.view_state.root_id {
            return Err(VaultError::CannotDeleteRoot);
        }
        if !self.nodes.contains_key(target_id) {
            return Err(VaultError::NodeNotFound(target_id.to_string()));
        }

        // Collect candidate subtree via cycle-safe BFS following `parent_of`.
        let mut candidates = Vec::new();
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(target_id.to_string());
        visited.insert(target_id.to_string());

        while let Some(curr_id) = queue.pop_front() {
            if let Some(node) = self.nodes.get(&curr_id) {
                for rel in &node.frontmatter.relations {
                    if rel.rel_type == RelationType::ParentOf && visited.insert(rel.to.clone()) {
                        queue.push_back(rel.to.clone());
                    }
                }
                candidates.push(curr_id);
            }
        }

        // Prune descendants that have another surviving parent outside the candidate set.
        let mut delete_set: HashSet<String> = candidates.iter().cloned().collect();
        loop {
            let mut spared = Vec::new();
            for cid in &delete_set {
                if cid == target_id {
                    continue;
                }
                let has_external_parent = self.nodes.iter().any(|(pid, pnode)| {
                    !delete_set.contains(pid)
                        && pnode
                            .frontmatter
                            .relations
                            .iter()
                            .any(|r| r.rel_type == RelationType::ParentOf && &r.to == cid)
                });
                if has_external_parent {
                    spared.push(cid.clone());
                }
            }
            if spared.is_empty() {
                break;
            }
            for s in spared {
                delete_set.remove(&s);
            }
        }

        let to_delete: Vec<String> = candidates
            .into_iter()
            .filter(|id| delete_set.contains(id))
            .collect();

        // Remove references from surviving nodes.
        let surviving_ids: Vec<String> = self
            .nodes
            .keys()
            .filter(|id| !delete_set.contains(*id))
            .cloned()
            .collect();

        for sid in surviving_ids {
            if let Some(existing) = self.nodes.get(&sid).cloned() {
                let had_edge = existing
                    .frontmatter
                    .relations
                    .iter()
                    .any(|r| delete_set.contains(&r.to));
                if had_edge {
                    let mut updated = existing;
                    updated
                        .frontmatter
                        .relations
                        .retain(|r| !delete_set.contains(&r.to));
                    updated.frontmatter.updated_at = Utc::now().to_rfc3339();
                    let rel_path = updated.relative_path.clone();
                    let written =
                        self.write_node_file(&rel_path, updated.frontmatter, updated.body)?;
                    self.nodes.insert(sid, written);
                }
            }
        }

        // Remove deleted Markdown files and clean view state.
        let mut deleted_summaries = Vec::new();
        for did in &to_delete {
            if let Some(removed) = self.nodes.remove(did) {
                let abs = self.root_path.join(&removed.relative_path);
                if abs.exists() {
                    fs::remove_file(abs)?;
                }
                deleted_summaries.push(NodeSummary::from(&removed));
            }
            self.view_state.child_order.remove(did);
            self.view_state.collapsed_ids.retain(|id| id != did);
            self.view_state.branch_colors.remove(did);
        }

        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        for did in &to_delete {
            self.index.remove_node_with_edges(did, &resolved_edges)?;
        }

        for order in self.view_state.child_order.values_mut() {
            order.retain(|id| !delete_set.contains(id));
        }
        Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;

        Ok(deleted_summaries)
    }

    /// Restores previously deleted nodes (for Undo of delete).
    pub fn restore_nodes(
        &mut self,
        nodes_to_restore: Vec<NodeSummary>,
        parent_id: &str,
    ) -> Result<Vec<NodeSummary>, VaultError> {
        let mut restored = Vec::new();
        let root_node_ids: HashSet<String> = nodes_to_restore.iter().map(|n| n.id.clone()).collect();

        for item in nodes_to_restore {
            let fm = NodeFrontmatter {
                id: item.id.clone(),
                schema_version: NODE_SCHEMA_VERSION,
                node_type: item.node_type,
                title: item.title,
                status: item.status,
                priority: item.priority,
                life_area: item.life_area,
                tags: item.tags,
                relations: item.relations,
                temporal: item.temporal,
                unlock_rule: item.unlock_rule,
                properties: item
                    .properties
                    .into_iter()
                    .filter_map(|(k, v)| serde_yaml::to_value(v).ok().map(|yv| (k, yv)))
                    .collect(),
                created_at: item.created_at,
                updated_at: Utc::now().to_rfc3339(),
            };
            let written = self.write_node_file(&item.relative_path, fm, item.body)?;
            restored.push(NodeSummary::from(&written));
            self.nodes.insert(item.id, written);
        }

        // Re-attach top restored node(s) whose parent is outside the restored set.
        if let Some(mut parent) = self.nodes.get(parent_id).cloned() {
            for item in &restored {
                let has_internal_parent = item.relations.iter().any(|r| {
                    r.rel_type == RelationType::ChildOf && root_node_ids.contains(&r.to)
                });
                if !has_internal_parent
                    && !parent
                        .frontmatter
                        .relations
                        .iter()
                        .any(|r| r.to == item.id && r.rel_type == RelationType::ParentOf)
                {
                    parent.frontmatter.relations.push(Relation {
                        to: item.id.clone(),
                        rel_type: RelationType::ParentOf,
                        required: true,
                        note: None,
                    });
                    self.view_state
                        .child_order
                        .entry(parent_id.to_string())
                        .or_default()
                        .push(item.id.clone());
                }
            }
            parent.frontmatter.updated_at = Utc::now().to_rfc3339();
            let rel_path = parent.relative_path.clone();
            let written_parent =
                self.write_node_file(&rel_path, parent.frontmatter, parent.body)?;
            self.nodes.insert(parent_id.to_string(), written_parent);
        }

        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        let node_vec: Vec<NexusNode> = self.nodes.values().cloned().collect();
        self.index.rebuild_all(&node_vec, &resolved_edges)?;

        Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;
        Ok(restored)
    }

    /// Adds a typed canonical relationship from `source_id` to `target_id` (deduplicated).
    pub fn add_relation(&mut self, req: RelationMutationRequest) -> Result<NodeSummary, VaultError> {
        if !self.nodes.contains_key(&req.target_id) {
            return Err(VaultError::NodeNotFound(req.target_id));
        }
        if req.source_id == req.target_id {
            return Err(VaultError::InvalidVaultPath(
                "Cannot link a node to itself".to_string(),
            ));
        }
        let mut source = self
            .nodes
            .get(&req.source_id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(req.source_id.clone()))?;

        let rel_type = RelationType::from_str_lossy(req.rel_type.trim());
        let already_exists = source
            .frontmatter
            .relations
            .iter()
            .any(|r| r.to == req.target_id && r.rel_type == rel_type);

        if !already_exists {
            source.frontmatter.relations.push(Relation {
                to: req.target_id.clone(),
                rel_type: rel_type.clone(),
                required: req.required.unwrap_or(true),
                note: req.note,
            });
            source.frontmatter.updated_at = Utc::now().to_rfc3339();
            let rel_path = source.relative_path.clone();
            let written = self.write_node_file(&rel_path, source.frontmatter, source.body)?;
            self.nodes.insert(req.source_id.clone(), written);
        }

        if rel_type == RelationType::ParentOf {
            let order = self
                .view_state
                .child_order
                .entry(req.source_id.clone())
                .or_default();
            if !order.contains(&req.target_id) {
                order.push(req.target_id.clone());
                Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;
            }
        }

        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        let updated = self
            .nodes
            .get(&req.source_id)
            .ok_or_else(|| VaultError::NodeNotFound(req.source_id.clone()))?;
        self.index.upsert_node_with_edges(updated, &resolved_edges)?;
        Ok(NodeSummary::from(updated))
    }

    /// Removes a typed canonical relationship from `source_id` to `target_id`.
    pub fn remove_relation(
        &mut self,
        req: RelationMutationRequest,
    ) -> Result<NodeSummary, VaultError> {
        let mut source = self
            .nodes
            .get(&req.source_id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(req.source_id.clone()))?;

        let rel_type = RelationType::from_str_lossy(req.rel_type.trim());
        let orig_len = source.frontmatter.relations.len();
        source
            .frontmatter
            .relations
            .retain(|r| !(r.to == req.target_id && r.rel_type == rel_type));

        if source.frontmatter.relations.len() != orig_len {
            source.frontmatter.updated_at = Utc::now().to_rfc3339();
            let rel_path = source.relative_path.clone();
            let written = self.write_node_file(&rel_path, source.frontmatter, source.body)?;
            self.nodes.insert(req.source_id.clone(), written);
        }

        if rel_type == RelationType::ParentOf {
            if let Some(order) = self.view_state.child_order.get_mut(&req.source_id) {
                order.retain(|id| id != &req.target_id);
                Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;
            }
        }

        let resolved_edges = graph::resolve_all_edges(&self.nodes);
        let updated = self
            .nodes
            .get(&req.source_id)
            .ok_or_else(|| VaultError::NodeNotFound(req.source_id.clone()))?;
        self.index.upsert_node_with_edges(updated, &resolved_edges)?;
        Ok(NodeSummary::from(updated))
    }

    pub fn graph_snapshot(&self) -> GraphSnapshot {
        let edges = graph::resolve_all_edges(&self.nodes);
        graph::build_graph_snapshot(&self.view_state.root_id, &self.nodes, &edges)
    }

    pub fn analyze_node_graph(&self, node_id: &str) -> Result<NodeGraphAnalysis, VaultError> {
        if !self.nodes.contains_key(node_id) {
            return Err(VaultError::NodeNotFound(node_id.to_string()));
        }
        let edges = graph::resolve_all_edges(&self.nodes);
        Ok(graph::analyze_node(
            &self.view_state.root_id,
            node_id,
            &self.nodes,
            &edges,
        ))
    }

    pub fn find_similar_nodes(&self, title: &str, exclude_id: Option<&str>) -> Vec<NodeSummary> {
        graph::find_similar_nodes(title, &self.nodes, exclude_id)
    }

    pub fn timeline_snapshot(&self) -> TimelineSnapshot {
        let edges = graph::resolve_all_edges(&self.nodes);
        temporal::build_timeline_snapshot(
            &self.view_state.root_id,
            &self.nodes,
            &self.branches,
            &self.checkpoints,
            &edges,
        )
    }

    /// Creates a new hypothetical timeline branch anchored at an optional fork node or Reset Line.
    pub fn create_timeline_branch(
        &mut self,
        req: CreateBranchRequest,
    ) -> Result<TimelineBranch, VaultError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(VaultError::InvalidVaultPath(
                "Branch name cannot be empty".to_string(),
            ));
        }
        let parent_branch_id = req
            .parent_branch_id
            .unwrap_or_else(|| MAIN_BRANCH_ID.to_string());
        if !self.branches.iter().any(|b| b.id == parent_branch_id) {
            return Err(VaultError::BranchNotFound(parent_branch_id));
        }
        if let Some(ref fork_id) = req.fork_node_id {
            if !self.nodes.contains_key(fork_id) {
                return Err(VaultError::NodeNotFound(fork_id.clone()));
            }
        }
        if let Some(ref rl_id) = req.reset_line_id {
            if !self.checkpoints.iter().any(|c| &c.id == rl_id) {
                return Err(VaultError::CheckpointNotFound(rl_id.clone()));
            }
        }

        let id = format!("branch-{}", Ulid::new().to_string().to_lowercase());
        let branch = TimelineBranch {
            id,
            name: name.to_string(),
            parent_branch_id: Some(parent_branch_id),
            fork_node_id: req.fork_node_id,
            reset_line_id: req.reset_line_id,
            description: req.description,
            is_hypothetical: true,
            created_at: Utc::now().to_rfc3339(),
        };
        self.branches.push(branch.clone());
        Self::save_branches_to_disk(&self.root_path, &self.branches)?;
        Ok(branch)
    }

    /// Forks a scenario node onto a hypothetical branch linked via `alternative_to`,
    /// leaving the original node and any historical facts untouched.
    pub fn fork_hypothetical_node(
        &mut self,
        req: ForkNodeRequest,
    ) -> Result<NodeSummary, VaultError> {
        if !self.branches.iter().any(|b| b.id == req.branch_id) {
            return Err(VaultError::BranchNotFound(req.branch_id));
        }
        let source = self
            .nodes
            .get(&req.source_node_id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(req.source_node_id.clone()))?;

        let parent_id = source
            .frontmatter
            .relations
            .iter()
            .find(|r| r.rel_type == RelationType::ChildOf)
            .map(|r| r.to.clone())
            .unwrap_or_else(|| self.view_state.root_id.clone());

        let kind = req.kind.unwrap_or(TemporalKind::Hypothetical);
        if kind.is_immutable_history() && req.branch_id != MAIN_BRANCH_ID {
            return Err(VaultError::ImmutableHistory(
                "Hypothetical branches cannot create historical_fact or outcome records"
                    .to_string(),
            ));
        }

        let created = self.create_node(CreateNodeRequest {
            parent_id: Some(parent_id),
            insert_after_id: Some(req.source_node_id.clone()),
            title: req
                .title
                .unwrap_or_else(|| format!("{} (Alt)", source.frontmatter.title)),
            node_type: Some(source.frontmatter.node_type.clone()),
            life_area: source.frontmatter.life_area.clone(),
            priority: source.frontmatter.priority.clone(),
            body: Some(source.body.clone()),
            temporal: Some(TemporalMeta {
                kind,
                branch_id: req.branch_id,
                start_at: req.start_at.or_else(|| {
                    source
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.start_at.clone())
                }),
                end_at: source
                    .frontmatter
                    .temporal
                    .as_ref()
                    .and_then(|t| t.end_at.clone()),
                due_at: req.due_at.or_else(|| {
                    source
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.due_at.clone())
                }),
                confidence: req.confidence,
                checkpoint_id: None,
                ai_generated: false,
            }),
            unlock_rule: source.frontmatter.unlock_rule.clone(),
        })?;

        self.add_relation(RelationMutationRequest {
            source_id: created.id.clone(),
            target_id: req.source_node_id,
            rel_type: "alternative_to".to_string(),
            required: Some(false),
            note: Some("Hypothetical scenario fork".to_string()),
        })?;

        Ok(self
            .nodes
            .get(&created.id)
            .map(NodeSummary::from)
            .unwrap_or(created))
    }

    /// Creates an immutable Reset Line decision checkpoint capturing planned/current states.
    pub fn create_reset_checkpoint(
        &mut self,
        req: CreateCheckpointRequest,
    ) -> Result<ResetCheckpoint, VaultError> {
        let label = req.label.trim();
        if label.is_empty() {
            return Err(VaultError::InvalidVaultPath(
                "Checkpoint label cannot be empty".to_string(),
            ));
        }
        let branch_id = req.branch_id.unwrap_or_else(|| MAIN_BRANCH_ID.to_string());
        if !self.branches.iter().any(|b| b.id == branch_id) {
            return Err(VaultError::BranchNotFound(branch_id));
        }

        let id = Ulid::new().to_string();
        let node_states = temporal::capture_checkpoint_states(&self.nodes, &branch_id);
        let checkpoint = ResetCheckpoint {
            id: id.clone(),
            label: label.to_string(),
            branch_id,
            created_at: Utc::now().to_rfc3339(),
            notes: req.notes,
            node_states,
        };

        let path = self.root_path.join(SNAPSHOTS_DIR).join(format!("{id}.json"));
        let json = serde_json::to_string_pretty(&checkpoint)?;
        atomic_write(&path, json.as_bytes())?;
        self.checkpoints.push(checkpoint.clone());
        Ok(checkpoint)
    }

    /// Restores non-historical planned states to a Reset Line checkpoint, or spawns a fallback
    /// branch from it. Never mutates or erases `historical_fact` or `outcome` records.
    pub fn restore_reset_checkpoint(
        &mut self,
        req: RestoreCheckpointRequest,
    ) -> Result<TimelineSnapshot, VaultError> {
        let checkpoint = self
            .checkpoints
            .iter()
            .find(|c| c.id == req.checkpoint_id)
            .cloned()
            .ok_or_else(|| VaultError::CheckpointNotFound(req.checkpoint_id.clone()))?;

        if req.create_fallback_branch {
            let fallback_name = req
                .fallback_branch_name
                .unwrap_or_else(|| format!("Fallback from {}", checkpoint.label));
            let branch = self.create_timeline_branch(CreateBranchRequest {
                name: fallback_name,
                parent_branch_id: Some(checkpoint.branch_id.clone()),
                fork_node_id: None,
                reset_line_id: Some(checkpoint.id.clone()),
                description: Some(format!(
                    "Recovery fallback branch created from Reset Line '{}'",
                    checkpoint.label
                )),
            })?;

            for snap in &checkpoint.node_states {
                if let Some(existing) = self.nodes.get(&snap.node_id) {
                    if existing.frontmatter.node_type == "root" {
                        continue;
                    }
                    let is_history = existing
                        .frontmatter
                        .temporal
                        .as_ref()
                        .map(|t| t.kind.is_immutable_history())
                        .unwrap_or(false);
                    if is_history {
                        continue;
                    }
                    self.fork_hypothetical_node(ForkNodeRequest {
                        source_node_id: snap.node_id.clone(),
                        branch_id: branch.id.clone(),
                        title: Some(format!("{} (Fallback)", snap.title)),
                        kind: Some(TemporalKind::Planned),
                        start_at: snap.start_at.clone(),
                        due_at: snap.due_at.clone(),
                        confidence: None,
                    })?;
                }
            }
        } else {
            for snap in &checkpoint.node_states {
                let Some(existing) = self.nodes.get(&snap.node_id).cloned() else {
                    continue;
                };
                if existing.frontmatter.node_type == "root" {
                    continue;
                }
                let is_currently_history = existing
                    .frontmatter
                    .temporal
                    .as_ref()
                    .map(|t| t.kind.is_immutable_history())
                    .unwrap_or(false);
                if is_currently_history {
                    // Never silently erase or revert real history!
                    continue;
                }
                let restored_temporal = snap.temporal_kind.clone().map(|k| TemporalMeta {
                    kind: k,
                    branch_id: snap.branch_id.clone(),
                    start_at: snap.start_at.clone(),
                    end_at: existing
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.end_at.clone()),
                    due_at: snap.due_at.clone(),
                    confidence: existing
                        .frontmatter
                        .temporal
                        .as_ref()
                        .and_then(|t| t.confidence),
                    checkpoint_id: Some(checkpoint.id.clone()),
                    ai_generated: false,
                });
                self.update_node(UpdateNodeRequest {
                    id: snap.node_id.clone(),
                    status: Some(snap.status.clone()),
                    temporal: restored_temporal,
                    ..Default::default()
                })?;
            }
        }

        Ok(self.timeline_snapshot())
    }

    pub fn compare_timeline_branches(
        &self,
        base_branch_id: &str,
        compare_branch_id: &str,
    ) -> Result<BranchComparison, VaultError> {
        if !self.branches.iter().any(|b| b.id == base_branch_id) {
            return Err(VaultError::BranchNotFound(base_branch_id.to_string()));
        }
        if !self.branches.iter().any(|b| b.id == compare_branch_id) {
            return Err(VaultError::BranchNotFound(compare_branch_id.to_string()));
        }
        let edges = graph::resolve_all_edges(&self.nodes);
        Ok(temporal::compare_branches(
            &self.nodes,
            &edges,
            base_branch_id,
            compare_branch_id,
        ))
    }

    pub fn compare_reset_checkpoint(
        &self,
        checkpoint_id: &str,
    ) -> Result<CheckpointComparison, VaultError> {
        let checkpoint = self
            .checkpoints
            .iter()
            .find(|c| c.id == checkpoint_id)
            .ok_or_else(|| VaultError::CheckpointNotFound(checkpoint_id.to_string()))?;
        Ok(temporal::compare_checkpoint(&self.nodes, checkpoint))
    }

    pub fn dashboard_snapshot(&self) -> DashboardSnapshot {
        let edges = graph::resolve_all_edges(&self.nodes);
        personal_os::build_dashboard_snapshot(
            &self.nodes,
            &edges,
            &self.life_areas,
            &self.node_types,
        )
    }

    pub fn trace_bounty(&self, bounty_id: &str) -> Result<BountyTrace, VaultError> {
        let edges = graph::resolve_all_edges(&self.nodes);
        personal_os::trace_bounty(bounty_id, &self.nodes, &edges)
            .ok_or_else(|| VaultError::NodeNotFound(bounty_id.to_string()))
    }

    pub fn register_node_type(
        &mut self,
        def: NodeTypeDefinition,
    ) -> Result<Vec<NodeTypeDefinition>, VaultError> {
        let id = def.id.trim().to_lowercase().replace(' ', "_");
        if id.is_empty() {
            return Err(VaultError::InvalidVaultPath(
                "Node type id cannot be empty".to_string(),
            ));
        }
        let clean = NodeTypeDefinition {
            id: id.clone(),
            label: def.label.trim().to_string(),
            color: def.color,
            description: def.description,
            is_custom: true,
        };
        if let Some(existing) = self.node_types.iter_mut().find(|t| t.id == id) {
            *existing = clean;
        } else {
            self.node_types.push(clean);
        }
        Self::save_yaml_file(&self.root_path.join(TYPES_REL), &self.node_types)?;
        Ok(self.node_types.clone())
    }

    pub fn register_life_area(
        &mut self,
        def: LifeAreaDefinition,
    ) -> Result<Vec<LifeAreaDefinition>, VaultError> {
        let id = def.id.trim().to_lowercase().replace(' ', "_");
        if id.is_empty() {
            return Err(VaultError::InvalidVaultPath(
                "Life area id cannot be empty".to_string(),
            ));
        }
        let clean = LifeAreaDefinition {
            id: id.clone(),
            label: def.label.trim().to_string(),
            color: def.color,
            description: def.description,
        };
        if let Some(existing) = self.life_areas.iter_mut().find(|a| a.id == id) {
            *existing = clean;
        } else {
            self.life_areas.push(clean);
        }
        Self::save_yaml_file(&self.root_path.join(LIFE_AREAS_REL), &self.life_areas)?;
        Ok(self.life_areas.clone())
    }

    pub fn ai_mcp_settings(&self) -> &AiMcpSettings {
        &self.ai_mcp
    }

    pub fn save_ai_mcp_settings(
        &mut self,
        settings: AiMcpSettings,
    ) -> Result<AiMcpSettings, VaultError> {
        // Stage 5 enforces read-only server operations regardless of caller input.
        let mut clean = settings;
        clean.mcp.read_only = true;
        Self::save_yaml_file(&self.root_path.join(AI_MCP_REL), &clean)?;
        self.ai_mcp = clean.clone();
        self.append_audit(
            "user",
            "policy:update_ai_mcp_settings",
            vec![],
            true,
            &format!(
                "provider={:?} mcp_enabled={}",
                clean.ai.provider_kind, clean.mcp.enabled
            ),
            0,
        )?;
        Ok(clean)
    }

    pub fn append_audit(
        &self,
        actor: &str,
        action: &str,
        target_ids: Vec<String>,
        allowed: bool,
        reason: &str,
        chars_returned: usize,
    ) -> Result<AuditEntry, VaultError> {
        let entry = AuditEntry {
            id: Ulid::new().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            actor: actor.to_string(),
            action: action.to_string(),
            target_ids,
            allowed,
            reason: reason.to_string(),
            chars_returned,
        };
        let path = self.root_path.join(AUDIT_LOG_REL);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(&entry)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(file, "{line}")?;
        Ok(entry)
    }

    pub fn list_audit_logs(&self, limit: usize) -> Result<Vec<AuditEntry>, VaultError> {
        let path = self.root_path.join(AUDIT_LOG_REL);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(path)?;
        let mut entries: Vec<AuditEntry> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<AuditEntry>(line).ok())
            .collect();
        entries.reverse();
        entries.truncate(limit);
        Ok(entries)
    }

    pub fn raw_nodes_and_edges(
        &self,
    ) -> (&HashMap<String, NexusNode>, Vec<crate::model::GraphEdge>) {
        (&self.nodes, graph::resolve_all_edges(&self.nodes))
    }

    pub fn authorized_node_summaries(&self) -> Vec<NodeSummary> {
        let mut out: Vec<NodeSummary> = self
            .nodes
            .values()
            .filter(|n| ai::is_node_authorized(n, &self.ai_mcp.mcp).is_ok())
            .map(NodeSummary::from)
            .collect();
        out.sort_by(|a, b| a.title.cmp(&b.title));
        out
    }

    pub fn mcp_search_authorized(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<NodeSummary>, String> {
        if !self.ai_mcp.mcp.enabled {
            return Err("MCP server access is disabled".to_string());
        }
        let hits = self.search(query, limit * 2).map_err(|e| e.to_string())?;
        let filtered: Vec<NodeSummary> = hits
            .into_iter()
            .filter(|summary| {
                self.nodes
                    .get(&summary.id)
                    .map(|n| ai::is_node_authorized(n, &self.ai_mcp.mcp).is_ok())
                    .unwrap_or(false)
            })
            .take(limit)
            .collect();
        Ok(filtered)
    }

    pub fn mcp_read_authorized_node(
        &self,
        node_id: &str,
    ) -> Result<ScopedContextBundle, String> {
        let edges = graph::resolve_all_edges(&self.nodes);
        ai::retrieve_scoped_context(node_id, &self.nodes, &edges, &self.ai_mcp.mcp, 0, true)
    }

    pub fn mcp_inspect_timeline(&self, branch_id: &str) -> Vec<NodeSummary> {
        if !self.ai_mcp.mcp.enabled {
            return Vec::new();
        }
        let snap = self.timeline_snapshot();
        snap.items
            .into_iter()
            .filter(|item| {
                let b = item
                    .temporal
                    .as_ref()
                    .map(|t| t.branch_id.as_str())
                    .unwrap_or(MAIN_BRANCH_ID);
                b == branch_id
                    && self
                        .nodes
                        .get(&item.id)
                        .map(|n| ai::is_node_authorized(n, &self.ai_mcp.mcp).is_ok())
                        .unwrap_or(false)
            })
            .take(self.ai_mcp.mcp.max_nodes_per_query)
            .collect()
    }

    pub fn mcp_list_blocked_goals(&self) -> Vec<crate::model::GoalProgressItem> {
        if !self.ai_mcp.mcp.enabled {
            return Vec::new();
        }
        let dash = self.dashboard_snapshot();
        dash.blocked_items
            .into_iter()
            .filter(|item| {
                self.nodes
                    .get(&item.node.id)
                    .map(|n| ai::is_node_authorized(n, &self.ai_mcp.mcp).is_ok())
                    .unwrap_or(false)
            })
            .take(self.ai_mcp.mcp.max_nodes_per_query)
            .collect()
    }

    pub fn retrieve_context_for_node(
        &self,
        node_id: &str,
        depth: usize,
        enforce_policy: bool,
    ) -> Result<ScopedContextBundle, VaultError> {
        let edges = graph::resolve_all_edges(&self.nodes);
        let mut policy = self.ai_mcp.mcp.clone();
        policy.max_context_chars = self.ai_mcp.ai.context_budget_chars.max(256);
        ai::retrieve_scoped_context(
            node_id,
            &self.nodes,
            &edges,
            &policy,
            depth,
            enforce_policy,
        )
        .map_err(VaultError::InvalidVaultPath)
    }

    /// Generates previewable AI draft proposals using the configured provider without mutating canonical `.md` files.
    pub fn generate_ai_suggestions(
        &mut self,
        focus_node_id: &str,
    ) -> Result<Vec<AiProposal>, VaultError> {
        let focus = self
            .nodes
            .get(focus_node_id)
            .cloned()
            .ok_or_else(|| VaultError::NodeNotFound(focus_node_id.to_string()))?;
        let context = self.retrieve_context_for_node(focus_node_id, 1, false)?;
        let analysis = self.analyze_node_graph(focus_node_id)?;

        let provider: Box<dyn AiProvider> = match self.ai_mcp.ai.provider_kind {
            AiProviderKind::Disabled => Box::new(DisabledAiProvider),
            AiProviderKind::OfflineHeuristic | AiProviderKind::OpenAiCompatible => {
                Box::new(OfflineHeuristicAiProvider)
            }
        };

        let generated = provider
            .propose_for_node(
                &self.view_state.root_id,
                &focus,
                &context,
                &self.nodes,
                &analysis,
            )
            .map_err(VaultError::InvalidVaultPath)?;

        let mut saved = Vec::new();
        for prop in generated {
            saved.push(self.stage_proposal(prop)?);
        }

        self.append_audit(
            &format!("ai:{}", provider.id()),
            "ai:generate_suggestions",
            vec![focus_node_id.to_string()],
            true,
            &format!("Staged {} draft proposal(s)", saved.len()),
            context.total_chars,
        )?;

        Ok(saved)
    }

    pub fn stage_proposal(&self, proposal: AiProposal) -> Result<AiProposal, VaultError> {
        let dir = self.root_path.join(PROPOSALS_DIR);
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.json", proposal.id));
        let json = serde_json::to_string_pretty(&proposal)?;
        atomic_write(&path, json.as_bytes())?;
        Ok(proposal)
    }

    pub fn list_proposals(&self) -> Result<Vec<AiProposal>, VaultError> {
        let dir = self.root_path.join(PROPOSALS_DIR);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                let raw = fs::read_to_string(&path)?;
                if let Ok(prop) = serde_json::from_str::<AiProposal>(&raw) {
                    out.push(prop);
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(out)
    }

    pub fn approve_proposal(&mut self, proposal_id: &str) -> Result<AiProposal, VaultError> {
        let path = self
            .root_path
            .join(PROPOSALS_DIR)
            .join(format!("{proposal_id}.json"));
        if !path.exists() {
            return Err(VaultError::NodeNotFound(format!(
                "Proposal not found: {proposal_id}"
            )));
        }
        let raw = fs::read_to_string(&path)?;
        let mut proposal: AiProposal = serde_json::from_str(&raw)?;
        if proposal.status != ProposalStatus::Pending {
            return Ok(proposal);
        }

        match proposal.kind {
            ProposalKind::CreateNode => {
                if let Some(req) = proposal.create_node.clone() {
                    self.create_node(req)?;
                }
            }
            ProposalKind::AddRelation => {
                if let Some(req) = proposal.add_relation.clone() {
                    self.add_relation(req)?;
                }
            }
            ProposalKind::UpdateNode => {
                if let Some(req) = proposal.update_node.clone() {
                    self.update_node(req)?;
                }
            }
        }

        proposal.status = ProposalStatus::Approved;
        let json = serde_json::to_string_pretty(&proposal)?;
        atomic_write(&path, json.as_bytes())?;
        self.append_audit(
            "user",
            "proposal:approve",
            proposal.source_node_ids.clone(),
            true,
            &proposal.rationale,
            0,
        )?;
        Ok(proposal)
    }

    pub fn reject_proposal(&mut self, proposal_id: &str) -> Result<AiProposal, VaultError> {
        let path = self
            .root_path
            .join(PROPOSALS_DIR)
            .join(format!("{proposal_id}.json"));
        if !path.exists() {
            return Err(VaultError::NodeNotFound(format!(
                "Proposal not found: {proposal_id}"
            )));
        }
        let raw = fs::read_to_string(&path)?;
        let mut proposal: AiProposal = serde_json::from_str(&raw)?;
        proposal.status = ProposalStatus::Rejected;
        let json = serde_json::to_string_pretty(&proposal)?;
        atomic_write(&path, json.as_bytes())?;
        self.append_audit(
            "user",
            "proposal:reject",
            proposal.source_node_ids.clone(),
            true,
            &proposal.rationale,
            0,
        )?;
        Ok(proposal)
    }

    pub fn load_canvas_state(&self) -> Result<CanvasViewState, VaultError> {
        let path = self.root_path.join(VIEW_CANVAS_REL);
        if !path.exists() {
            return Ok(CanvasViewState::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save_canvas_state(&self, canvas: &CanvasViewState) -> Result<(), VaultError> {
        let path = self.root_path.join(VIEW_CANVAS_REL);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(canvas)?;
        atomic_write(&path, json.as_bytes())?;
        Ok(())
    }

    /// Validates canonical Markdown files, detects dangling edge targets & duplicate titles,
    /// and rebuilds the derived SQLite index deterministically.
    pub fn validate_vault(&mut self) -> Result<VaultValidationReport, VaultError> {
        self.reload_from_disk()?;
        let graph = self.graph_snapshot();
        let mut dangling = Vec::new();
        let mut by_title: HashMap<String, Vec<String>> = HashMap::new();

        for node in self.nodes.values() {
            let norm = node.frontmatter.title.trim().to_lowercase();
            by_title
                .entry(norm)
                .or_default()
                .push(node.frontmatter.title.clone());
            for rel in &node.frontmatter.relations {
                if !self.nodes.contains_key(&rel.to) {
                    dangling.push(format!(
                        "{} ({}) -> missing target {}",
                        node.frontmatter.title,
                        rel.rel_type.as_str(),
                        rel.to
                    ));
                }
            }
        }

        let duplicate_title_groups: Vec<Vec<String>> = by_title
            .into_values()
            .filter(|group| group.len() > 1)
            .collect();

        Ok(VaultValidationReport {
            total_nodes: self.nodes.len(),
            total_edges: graph.edges.len(),
            orphan_count: graph.orphan_ids.len(),
            dangling_relations: dangling,
            duplicate_title_groups,
            sqlite_rebuilt: true,
        })
    }

    /// Exports a portable JSON backup of canonical nodes, registries, branches, checkpoints, and views.
    pub fn export_vault_json(&self) -> Result<String, VaultError> {
        let dir = self.root_path.join(EXPORTS_DIR);
        fs::create_dir_all(&dir)?;
        let ts = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let out_path = dir.join(format!("nexus-export-{ts}.json"));
        let payload = serde_json::json!({
            "exportedAt": Utc::now().to_rfc3339(),
            "vault": self.snapshot(false),
            "graph": self.graph_snapshot(),
            "timeline": self.timeline_snapshot(),
            "dashboard": self.dashboard_snapshot(),
            "canvas": self.load_canvas_state()?,
        });
        let json = serde_json::to_string_pretty(&payload)?;
        atomic_write(&out_path, json.as_bytes())?;
        Ok(out_path.to_string_lossy().to_string())
    }

    pub fn save_view_state(&mut self, view_state: MindMapViewState) -> Result<(), VaultError> {
        self.view_state = view_state;
        Self::save_view_state_to_disk(&self.root_path, &self.view_state)?;
        Ok(())
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<NodeSummary>, VaultError> {
        Ok(self.index.search(query, limit)?)
    }

    pub fn list_indexed_nodes(&self) -> Result<Vec<NodeSummary>, VaultError> {
        Ok(self.index.list_nodes()?)
    }

    fn write_node_file(
        &self,
        relative_path: &str,
        frontmatter: NodeFrontmatter,
        body: String,
    ) -> Result<NexusNode, VaultError> {
        let abs = self.root_path.join(relative_path);
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = serialize_markdown_node(&frontmatter, &body)?;
        let bytes = serialized.as_bytes();
        atomic_write(&abs, bytes)?;

        Ok(NexusNode {
            frontmatter,
            body,
            relative_path: relative_path.to_string(),
            content_hash: sha256_hex(bytes),
        })
    }

    fn scan_markdown_files(vault_path: &Path) -> Result<HashMap<String, NexusNode>, VaultError> {
        let mut nodes = HashMap::new();

        for entry in WalkDir::new(vault_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                name != NEXUS_DIR && name != ".git" && name != ".obsidian"
            })
        {
            let entry = entry.map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, e.to_string())
            })?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }

            let raw_bytes = fs::read(path)?;
            let raw_text = String::from_utf8_lossy(&raw_bytes).to_string();
            let fallback_title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled");

            let (fm, body, needs_backfill) = parse_markdown_node(&raw_text, fallback_title)?;
            let rel = path
                .strip_prefix(vault_path)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");

            let (final_bytes_hash, final_fm, final_body) = if needs_backfill {
                let serialized = serialize_markdown_node(&fm, &body)?;
                atomic_write(path, serialized.as_bytes())?;
                (sha256_hex(serialized.as_bytes()), fm, body)
            } else {
                (sha256_hex(&raw_bytes), fm, body)
            };

            nodes.insert(
                final_fm.id.clone(),
                NexusNode {
                    frontmatter: final_fm,
                    body: final_body,
                    relative_path: rel,
                    content_hash: final_bytes_hash,
                },
            );
        }

        Ok(nodes)
    }

    fn ensure_root_node(
        vault_path: &Path,
        nodes: &mut HashMap<String, NexusNode>,
        view_state: &mut MindMapViewState,
    ) -> Result<String, VaultError> {
        if !view_state.root_id.is_empty() && nodes.contains_key(&view_state.root_id) {
            return Ok(view_state.root_id.clone());
        }

        if let Some(existing_root) = nodes
            .values()
            .find(|n| n.frontmatter.node_type == "root")
            .map(|n| n.frontmatter.id.clone())
        {
            return Ok(existing_root);
        }

        let id = Ulid::new().to_string();
        let now = Utc::now().to_rfc3339();
        let fm = NodeFrontmatter {
            id: id.clone(),
            schema_version: NODE_SCHEMA_VERSION,
            node_type: "root".to_string(),
            title: "NEXUS Root".to_string(),
            status: "active".to_string(),
            priority: None,
            life_area: None,
            tags: vec!["root".to_string()],
            relations: Vec::new(),
            temporal: None,
            unlock_rule: None,
            properties: Default::default(),
            created_at: now.clone(),
            updated_at: now,
        };
        let body = "Central BACK TO ROOT anchor for your personal operating system.".to_string();
        let rel_path = "ROOT.md".to_string();
        let serialized = serialize_markdown_node(&fm, &body)?;
        let abs = vault_path.join(&rel_path);
        atomic_write(&abs, serialized.as_bytes())?;

        nodes.insert(
            id.clone(),
            NexusNode {
                frontmatter: fm,
                body,
                relative_path: rel_path,
                content_hash: sha256_hex(serialized.as_bytes()),
            },
        );
        Ok(id)
    }

    fn load_view_state(vault_path: &Path) -> Result<MindMapViewState, VaultError> {
        let path = vault_path.join(VIEW_MINDMAP_REL);
        if !path.exists() {
            return Ok(MindMapViewState::default());
        }
        let raw = fs::read_to_string(path)?;
        let parsed: MindMapViewState = serde_json::from_str(&raw)?;
        Ok(parsed)
    }

    fn save_view_state_to_disk(
        vault_path: &Path,
        view_state: &MindMapViewState,
    ) -> Result<(), VaultError> {
        let path = vault_path.join(VIEW_MINDMAP_REL);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(view_state)?;
        atomic_write(&path, json.as_bytes())?;
        Ok(())
    }

    fn load_or_init_branches(vault_path: &Path) -> Result<Vec<TimelineBranch>, VaultError> {
        let path = vault_path.join(BRANCHES_REL);
        if !path.exists() {
            let main_branch = temporal::default_main_branch(&Utc::now().to_rfc3339());
            let branches = vec![main_branch];
            Self::save_branches_to_disk(vault_path, &branches)?;
            return Ok(branches);
        }
        let raw = fs::read_to_string(&path)?;
        let mut branches: Vec<TimelineBranch> = serde_yaml::from_str(&raw)?;
        if !branches.iter().any(|b| b.id == MAIN_BRANCH_ID) {
            branches.insert(0, temporal::default_main_branch(&Utc::now().to_rfc3339()));
        }
        Ok(branches)
    }

    fn save_branches_to_disk(
        vault_path: &Path,
        branches: &[TimelineBranch],
    ) -> Result<(), VaultError> {
        let path = vault_path.join(BRANCHES_REL);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let yaml = serde_yaml::to_string(branches)?;
        atomic_write(&path, yaml.as_bytes())?;
        Ok(())
    }

    fn load_checkpoints(vault_path: &Path) -> Result<Vec<ResetCheckpoint>, VaultError> {
        let dir = vault_path.join(SNAPSHOTS_DIR);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut checkpoints = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                let raw = fs::read_to_string(&path)?;
                if let Ok(cp) = serde_json::from_str::<ResetCheckpoint>(&raw) {
                    checkpoints.push(cp);
                }
            }
        }
        checkpoints.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(checkpoints)
    }

    fn load_or_init_node_types(vault_path: &Path) -> Result<Vec<NodeTypeDefinition>, VaultError> {
        let path = vault_path.join(TYPES_REL);
        if !path.exists() {
            let defaults = personal_os::default_node_types();
            Self::save_yaml_file(&path, &defaults)?;
            return Ok(defaults);
        }
        let raw = fs::read_to_string(&path)?;
        Ok(serde_yaml::from_str(&raw)?)
    }

    fn load_or_init_life_areas(vault_path: &Path) -> Result<Vec<LifeAreaDefinition>, VaultError> {
        let path = vault_path.join(LIFE_AREAS_REL);
        if !path.exists() {
            let defaults = personal_os::default_life_areas();
            Self::save_yaml_file(&path, &defaults)?;
            return Ok(defaults);
        }
        let raw = fs::read_to_string(&path)?;
        Ok(serde_yaml::from_str(&raw)?)
    }

    fn load_or_init_ai_mcp(vault_path: &Path) -> Result<AiMcpSettings, VaultError> {
        let path = vault_path.join(AI_MCP_REL);
        if !path.exists() {
            let defaults = AiMcpSettings::default();
            Self::save_yaml_file(&path, &defaults)?;
            return Ok(defaults);
        }
        let raw = fs::read_to_string(&path)?;
        Ok(serde_yaml::from_str(&raw)?)
    }

    fn save_yaml_file<T: serde::Serialize + ?Sized>(
        path: &Path,
        value: &T,
    ) -> Result<(), VaultError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let yaml = serde_yaml::to_string(value)?;
        atomic_write(path, yaml.as_bytes())?;
        Ok(())
    }
}

/// Writes bytes atomically via a temporary sibling file, `sync_all`, and `rename`.
pub fn atomic_write(target: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("nexus");
    let tmp_path = parent.join(format!(".{}.{}.tmp", file_name, Ulid::new()));

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    fs::rename(&tmp_path, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn creates_branching_map_and_recovers_after_sqlite_deletion() {
        let dir = tempdir().expect("tempdir");
        let vault_path = dir.path();

        let (mut svc, rebuilt) = VaultService::open_or_init(vault_path).expect("init vault");
        assert!(rebuilt);
        let root_id = svc.snapshot(rebuilt).root_id;

        let child_a = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Career & Craft".to_string(),
                body: Some("Platform engineering roadmap".to_string()),
                ..Default::default()
            })
            .expect("create child A");

        let grandchild = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(child_a.id.clone()),
                title: "Cloud Certification".to_string(),
                ..Default::default()
            })
            .expect("create grandchild");

        let latest_child_a_hash = svc
            .snapshot(false)
            .nodes
            .into_iter()
            .find(|n| n.id == child_a.id)
            .expect("child A present")
            .content_hash;

        svc.update_node(UpdateNodeRequest {
            id: child_a.id.clone(),
            title: Some("Career & Infrastructure".to_string()),
            body: Some("Updated canonical prose".to_string()),
            tags: Some(vec!["career".to_string()]),
            expected_hash: Some(latest_child_a_hash),
            ..Default::default()
        })
        .expect("update child A");

        // Close and delete SQLite completely to prove Markdown files are canonical.
        drop(svc);
        let db_file = vault_path.join(NEXUS_DIR).join(INDEX_DB_NAME);
        assert!(db_file.exists());
        fs::remove_file(&db_file).expect("delete sqlite cache");

        // Reopen vault and assert full recovery from ordinary Markdown files.
        let (reopened, was_rebuilt) = VaultService::open_or_init(vault_path).expect("reopen");
        assert!(was_rebuilt);
        let snap = reopened.snapshot(was_rebuilt);
        assert_eq!(snap.root_id, root_id);
        assert_eq!(snap.nodes.len(), 3);

        let recovered_a = snap
            .nodes
            .iter()
            .find(|n| n.id == child_a.id)
            .expect("child A recovered");
        assert_eq!(recovered_a.title, "Career & Infrastructure");
        assert_eq!(recovered_a.body.trim(), "Updated canonical prose");
        assert!(recovered_a
            .relations
            .iter()
            .any(|r| r.to == grandchild.id && r.rel_type == RelationType::ParentOf));

        let search_hits = reopened.search("Infrastructure", 10).expect("fts search");
        assert_eq!(search_hits.len(), 1);
        assert_eq!(search_hits[0].id, child_a.id);
    }

    #[test]
    fn detects_external_edit_conflict() {
        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        let node = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id),
                title: "External Test".to_string(),
                body: Some("Initial".to_string()),
                ..Default::default()
            })
            .expect("create");

        // Simulate external Obsidian edit on disk.
        let abs = dir.path().join(&node.relative_path);
        let modified = fs::read_to_string(&abs)
            .expect("read")
            .replace("Initial", "Edited externally in Obsidian");
        fs::write(&abs, modified).expect("external write");

        let err = svc
            .update_node(UpdateNodeRequest {
                id: node.id.clone(),
                body: Some("Conflicting UI edit".to_string()),
                expected_hash: Some(node.content_hash.clone()),
                ..Default::default()
            })
            .expect_err("must detect conflict");

        assert!(matches!(err, VaultError::Conflict { .. }));
    }

    #[test]
    fn delete_and_restore_subtree_preserves_stable_ids() {
        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        let branch = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Branch".to_string(),
                ..Default::default()
            })
            .expect("branch");
        let leaf = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(branch.id.clone()),
                title: "Leaf".to_string(),
                ..Default::default()
            })
            .expect("leaf");

        let deleted = svc.delete_subtree(&branch.id).expect("delete subtree");
        assert_eq!(deleted.len(), 2);
        assert!(!dir.path().join(&branch.relative_path).exists());
        assert!(!dir.path().join(&leaf.relative_path).exists());

        let restored = svc
            .restore_nodes(deleted, &root_id)
            .expect("restore subtree");
        assert_eq!(restored.len(), 2);
        assert!(dir.path().join(&branch.relative_path).exists());
        assert!(dir.path().join(&leaf.relative_path).exists());
    }

    #[test]
    fn shared_node_persists_across_branches_and_survives_single_branch_delete() {
        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        let career = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Remote Career".to_string(),
                body: Some("Enables [[Shared Savings]] and [[Flexibility]].".to_string()),
                ..Default::default()
            })
            .expect("career");

        let finance = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Finance".to_string(),
                ..Default::default()
            })
            .expect("finance");

        let shared = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(finance.id.clone()),
                title: "Shared Savings".to_string(),
                body: Some("Single canonical Markdown file".to_string()),
                ..Default::default()
            })
            .expect("shared");

        // Link `shared` under `career` as a second parent (`parent_of`) and typed `enables`.
        svc.add_relation(RelationMutationRequest {
            source_id: career.id.clone(),
            target_id: shared.id.clone(),
            rel_type: "parent_of".to_string(),
            required: Some(true),
            note: None,
        })
        .expect("share under career");

        svc.add_relation(RelationMutationRequest {
            source_id: career.id.clone(),
            target_id: shared.id.clone(),
            rel_type: "enables".to_string(),
            required: Some(true),
            note: Some("Lower commute expenses".to_string()),
        })
        .expect("enables edge");

        // Duplicate detection must surface "Shared Savings".
        let dupes = svc.find_similar_nodes("shared savings", None);
        assert_eq!(dupes.len(), 1);
        assert_eq!(dupes[0].id, shared.id);

        // Graph snapshot must identify `shared` as a shared node with 2 parent branches.
        let g = svc.graph_snapshot();
        assert!(g.shared_node_ids.contains(&shared.id));
        assert_eq!(g.nodes.iter().filter(|n| n.id == shared.id).count(), 1);

        // SQLite backlinks include both typed relations and inline wiki-link.
        let backlinks = svc.index.backlinks_for(&shared.id).expect("backlinks");
        assert!(backlinks.iter().any(|e| e.source_id == career.id && e.rel_type == "enables"));
        assert!(backlinks.iter().any(|e| e.source_id == career.id && e.rel_type == "references"));

        // Deleting `career` must spare `shared` because `finance` still parents it!
        let deleted = svc.delete_subtree(&career.id).expect("delete career");
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0].id, career.id);
        assert!(dir.path().join(&shared.relative_path).exists());

        // Rebuild SQLite from scratch and confirm `shared` remains under `finance`.
        drop(svc);
        fs::remove_file(dir.path().join(NEXUS_DIR).join(INDEX_DB_NAME)).expect("remove sqlite");
        let (reopened, _) = VaultService::open_or_init(dir.path()).expect("reopen");
        let analysis = reopened.analyze_node_graph(&shared.id).expect("analyze");
        assert_eq!(analysis.parent_ids, vec![finance.id.clone()]);
        assert_eq!(
            analysis.paths_to_root,
            vec![vec![root_id, finance.id, shared.id]]
        );
    }

    #[test]
    fn temporal_branching_and_reset_line_preserve_historical_facts() {
        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        // 1. Historical fact on main timeline.
        let history = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Completed Linux Foundation".to_string(),
                node_type: Some("event".to_string()),
                temporal: Some(TemporalMeta {
                    kind: TemporalKind::HistoricalFact,
                    branch_id: MAIN_BRANCH_ID.to_string(),
                    start_at: Some("2025-06-01".to_string()),
                    end_at: Some("2025-12-01".to_string()),
                    due_at: None,
                    confidence: None,
                    checkpoint_id: None,
                    ai_generated: false,
                }),
                ..Default::default()
            })
            .expect("history");

        // 2. Planned milestone on main timeline.
        let milestone = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Cloud Certification".to_string(),
                node_type: Some("milestone".to_string()),
                temporal: Some(TemporalMeta {
                    kind: TemporalKind::Planned,
                    branch_id: MAIN_BRANCH_ID.to_string(),
                    start_at: Some("2027-01-15".to_string()),
                    end_at: None,
                    due_at: Some("2027-03-31".to_string()),
                    confidence: None,
                    checkpoint_id: None,
                    ai_generated: false,
                }),
                ..Default::default()
            })
            .expect("milestone");

        // Guard: AI-generated predictions cannot masquerade as historical_fact.
        let ai_err = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Fabricated Past".to_string(),
                temporal: Some(TemporalMeta {
                    kind: TemporalKind::HistoricalFact,
                    branch_id: MAIN_BRANCH_ID.to_string(),
                    start_at: None,
                    end_at: None,
                    due_at: None,
                    confidence: Some(0.8),
                    checkpoint_id: None,
                    ai_generated: true,
                }),
                ..Default::default()
            })
            .expect_err("AI prediction cannot be historical_fact");
        assert!(matches!(ai_err, VaultError::ImmutableHistory(_)));

        // Guard: Existing historical_fact cannot be overwritten into hypothetical.
        let mutate_err = svc
            .update_node(UpdateNodeRequest {
                id: history.id.clone(),
                temporal: Some(TemporalMeta {
                    kind: TemporalKind::Hypothetical,
                    branch_id: MAIN_BRANCH_ID.to_string(),
                    start_at: None,
                    end_at: None,
                    due_at: None,
                    confidence: None,
                    checkpoint_id: None,
                    ai_generated: false,
                }),
                ..Default::default()
            })
            .expect_err("cannot turn history into hypothetical");
        assert!(matches!(mutate_err, VaultError::ImmutableHistory(_)));

        // 3. Create Reset Line checkpoint before changing plans or branching.
        let checkpoint = svc
            .create_reset_checkpoint(CreateCheckpointRequest {
                label: "Q1 Decision Reset Line".to_string(),
                branch_id: Some(MAIN_BRANCH_ID.to_string()),
                notes: Some("Baseline before choosing fast-track vs steady-track".to_string()),
            })
            .expect("checkpoint");

        // 4. Create a hypothetical future branch and fork the milestone onto it.
        let alt_branch = svc
            .create_timeline_branch(CreateBranchRequest {
                name: "Fast-Track Scenario".to_string(),
                parent_branch_id: Some(MAIN_BRANCH_ID.to_string()),
                fork_node_id: Some(milestone.id.clone()),
                reset_line_id: Some(checkpoint.id.clone()),
                description: Some("Accelerate cert to February".to_string()),
            })
            .expect("alt branch");

        let forked = svc
            .fork_hypothetical_node(ForkNodeRequest {
                source_node_id: milestone.id.clone(),
                branch_id: alt_branch.id.clone(),
                title: Some("Cloud Certification (Accelerated)".to_string()),
                kind: Some(TemporalKind::Hypothetical),
                start_at: Some("2027-01-05".to_string()),
                due_at: Some("2027-02-15".to_string()),
                confidence: Some(0.75),
            })
            .expect("fork");

        // Compare Actual vs Hypothetical branch.
        let cmp = svc
            .compare_timeline_branches(MAIN_BRANCH_ID, &alt_branch.id)
            .expect("compare branches");
        assert_eq!(cmp.immutable_history_count, 1);
        assert_eq!(cmp.compare_only_nodes.len(), 1);
        assert_eq!(cmp.compare_only_nodes[0].id, forked.id);
        assert_eq!(cmp.alternative_pairs.len(), 1);

        // Mutate planned milestone status on main, then compare Intended vs Actual.
        svc.update_node(UpdateNodeRequest {
            id: milestone.id.clone(),
            status: Some("blocked".to_string()),
            ..Default::default()
        })
        .expect("block milestone");

        let cp_cmp = svc
            .compare_reset_checkpoint(&checkpoint.id)
            .expect("compare checkpoint");
        assert_eq!(cp_cmp.diffs.len(), 1);
        assert_eq!(cp_cmp.diffs[0].node_id, milestone.id);

        // Restore Reset Line (in-place on planned nodes): milestone reverts to active, history untouched!
        svc.restore_reset_checkpoint(RestoreCheckpointRequest {
            checkpoint_id: checkpoint.id.clone(),
            create_fallback_branch: false,
            fallback_branch_name: None,
        })
        .expect("restore reset line");

        let restored_snap = svc.timeline_snapshot();
        let restored_milestone = restored_snap
            .items
            .iter()
            .find(|n| n.id == milestone.id)
            .expect("milestone present");
        assert_eq!(restored_milestone.status, "active");
        assert!(restored_snap
            .items
            .iter()
            .any(|n| n.id == history.id && n.temporal.as_ref().unwrap().kind == TemporalKind::HistoricalFact));
    }

    #[test]
    fn bounty_traces_mandatory_and_optional_prereqs_across_life_areas() {
        use crate::model::{UnlockOperator, UnlockRule};

        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        // Custom node type registration persists to `.nexus/config/types.yaml`.
        let types = svc
            .register_node_type(NodeTypeDefinition {
                id: "pursuit_quest".to_string(),
                label: "Pursuit Quest".to_string(),
                color: "#22d3ee".to_string(),
                description: Some("Custom user-defined domain type".to_string()),
                is_custom: true,
            })
            .expect("register custom type");
        assert!(types.iter().any(|t| t.id == "pursuit_quest" && t.is_custom));
        assert!(types.iter().any(|t| t.id == "bounty" && t.label == "Bounty"));

        // Section 5.1 Bounty example across Career + Finance + Lifestyle.
        let employment = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Secure Employment".to_string(),
                node_type: Some("milestone".to_string()),
                life_area: Some("career".to_string()),
                ..Default::default()
            })
            .expect("employment");

        let emergency_fund = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Build Emergency Fund".to_string(),
                node_type: Some("goal".to_string()),
                life_area: Some("finance".to_string()),
                ..Default::default()
            })
            .expect("emergency fund");

        let discount_check = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Evaluate Discounts".to_string(),
                node_type: Some("task".to_string()),
                life_area: Some("finance".to_string()),
                ..Default::default()
            })
            .expect("discounts");

        let smartphone_bounty = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Purchase Premium Smartphone".to_string(),
                node_type: Some("bounty".to_string()),
                life_area: Some("lifestyle".to_string()),
                unlock_rule: Some(UnlockRule {
                    operator: UnlockOperator::All,
                }),
                ..Default::default()
            })
            .expect("bounty");

        // Emergency fund depends on employment (chain).
        svc.add_relation(RelationMutationRequest {
            source_id: emergency_fund.id.clone(),
            target_id: employment.id.clone(),
            rel_type: "depends_on".to_string(),
            required: Some(true),
            note: None,
        })
        .expect("fund depends on employment");

        // Bounty requires emergency fund (mandatory) and discounts (optional).
        svc.add_relation(RelationMutationRequest {
            source_id: smartphone_bounty.id.clone(),
            target_id: emergency_fund.id.clone(),
            rel_type: "depends_on".to_string(),
            required: Some(true),
            note: None,
        })
        .expect("bounty depends on fund");
        svc.add_relation(RelationMutationRequest {
            source_id: smartphone_bounty.id.clone(),
            target_id: discount_check.id.clone(),
            rel_type: "depends_on".to_string(),
            required: Some(false),
            note: Some("Optional bonus".to_string()),
        })
        .expect("bounty optional discount");

        let trace_before = svc
            .trace_bounty(&smartphone_bounty.id)
            .expect("trace before");
        assert!(!trace_before.is_eligible);
        assert_eq!(trace_before.mandatory_total, 2);
        assert_eq!(trace_before.mandatory_satisfied, 0);
        assert_eq!(trace_before.optional_total, 1);
        assert_eq!(
            trace_before.related_life_areas,
            vec![
                "career".to_string(),
                "finance".to_string(),
                "lifestyle".to_string()
            ]
        );

        // Complete mandatory prerequisites; leave optional discount incomplete.
        svc.update_node(UpdateNodeRequest {
            id: employment.id.clone(),
            status: Some("completed".to_string()),
            ..Default::default()
        })
        .expect("complete employment");
        svc.update_node(UpdateNodeRequest {
            id: emergency_fund.id.clone(),
            status: Some("completed".to_string()),
            ..Default::default()
        })
        .expect("complete fund");

        let trace_after = svc
            .trace_bounty(&smartphone_bounty.id)
            .expect("trace after");
        assert!(trace_after.is_eligible);
        assert_eq!(trace_after.mandatory_satisfied, 2);
        assert_eq!(trace_after.optional_satisfied, 0);

        let dash = svc.dashboard_snapshot();
        assert_eq!(dash.bounties.len(), 1);
        assert!(dash.bounties[0].is_eligible);
        assert!(dash.node_types.iter().any(|t| t.id == "pursuit_quest"));
    }

    #[test]
    fn mcp_enforces_least_privilege_scope_and_ai_proposals_require_approval() {
        use crate::mcp::{handle_mcp_request, JsonRpcRequest};

        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        let career_goal = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Cloud Certification".to_string(),
                node_type: Some("goal".to_string()),
                life_area: Some("career".to_string()),
                body: Some("Study Linux & AWS architecture.".to_string()),
                ..Default::default()
            })
            .expect("career goal");

        let finance_note = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Private Savings Balance".to_string(),
                node_type: Some("resource".to_string()),
                life_area: Some("finance".to_string()),
                body: Some("Confidential bank details".to_string()),
                ..Default::default()
            })
            .expect("finance note");

        // 1. Default policy: MCP disabled -> read_node denied and audited.
        let denied_init = handle_mcp_request(
            &mut svc,
            "test_client",
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(serde_json::json!(1)),
                method: "tools/call".into(),
                params: serde_json::json!({
                    "name": "read_node",
                    "arguments": { "node_id": career_goal.id }
                }),
            },
        )
        .expect("response");
        let text = denied_init.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("ACCESS_DENIED"));

        // 2. Enable MCP with `career` allowlisted; `finance` remains denied.
        let mut settings = svc.ai_mcp_settings().clone();
        settings.mcp.enabled = true;
        settings.mcp.allowed_life_areas = vec!["career".to_string()];
        settings.ai.provider_kind = AiProviderKind::OfflineHeuristic;
        svc.save_ai_mcp_settings(settings).expect("save settings");

        // Authorized career read succeeds.
        let ok_resp = handle_mcp_request(
            &mut svc,
            "test_client",
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(serde_json::json!(2)),
                method: "tools/call".into(),
                params: serde_json::json!({
                    "name": "read_node",
                    "arguments": { "node_id": career_goal.id }
                }),
            },
        )
        .expect("ok resp");
        let ok_res = ok_resp.result.unwrap();
        assert_eq!(ok_res["isError"], false);
        assert!(ok_res["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Cloud Certification"));

        // Restricted finance read is blocked.
        let blocked_resp = handle_mcp_request(
            &mut svc,
            "test_client",
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(serde_json::json!(3)),
                method: "tools/call".into(),
                params: serde_json::json!({
                    "name": "read_node",
                    "arguments": { "node_id": finance_note.id }
                }),
            },
        )
        .expect("blocked resp");
        let blocked_res = blocked_resp.result.unwrap();
        assert_eq!(blocked_res["isError"], true);
        assert!(blocked_res["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("ACCESS_DENIED"));

        // 3. Offline AI generates draft proposal without mutating canonical nodes until approved.
        let count_before = svc.snapshot(false).nodes.len();
        let proposals = svc
            .generate_ai_suggestions(&career_goal.id)
            .expect("generate suggestions");
        assert!(!proposals.is_empty());
        assert_eq!(svc.snapshot(false).nodes.len(), count_before);

        svc.approve_proposal(&proposals[0].id)
            .expect("approve proposal");
        assert_eq!(svc.snapshot(false).nodes.len(), count_before + 1);

        let logs = svc.list_audit_logs(20).expect("audit logs");
        assert!(logs.iter().any(|l| !l.allowed && l.action == "tool:read_node"));
        assert!(logs.iter().any(|l| l.allowed && l.action == "proposal:approve"));
    }

    #[test]
    fn canvas_state_custom_properties_validate_and_export_work() {
        use crate::model::{CanvasItem, CanvasItemKind};
        use std::collections::BTreeMap;

        let dir = tempdir().expect("tempdir");
        let (mut svc, _) = VaultService::open_or_init(dir.path()).expect("init");
        let root_id = svc.snapshot(false).root_id;

        let item = svc
            .create_node(CreateNodeRequest {
                parent_id: Some(root_id.clone()),
                title: "Hardware Investigation".to_string(),
                node_type: Some("problem".to_string()),
                ..Default::default()
            })
            .expect("create");

        let mut props = BTreeMap::new();
        props.insert("budget_usd".to_string(), serde_json::json!(1400));
        props.insert("verified".to_string(), serde_json::json!(true));

        let updated = svc
            .update_node(UpdateNodeRequest {
                id: item.id.clone(),
                properties: Some(props),
                ..Default::default()
            })
            .expect("update properties");
        assert_eq!(updated.properties["budget_usd"], serde_json::json!(1400));

        let mut canvas = svc.load_canvas_state().expect("load canvas");
        canvas.items.push(CanvasItem {
            id: "item-1".to_string(),
            kind: CanvasItemKind::Node,
            node_id: Some(item.id.clone()),
            x: 120.0,
            y: 240.0,
            width: 220.0,
            height: 90.0,
            text: None,
            color: None,
        });
        svc.save_canvas_state(&canvas).expect("save canvas");

        let report = svc.validate_vault().expect("validate");
        assert_eq!(report.total_nodes, 2);
        assert!(report.dangling_relations.is_empty());

        let export_path = svc.export_vault_json().expect("export");
        assert!(Path::new(&export_path).exists());

        // Reload from disk and verify custom properties and canvas persisted.
        drop(svc);
        let (reopened, _) = VaultService::open_or_init(dir.path()).expect("reopen");
        let reopened_canvas = reopened.load_canvas_state().expect("reload canvas");
        assert_eq!(reopened_canvas.items.len(), 1);
        let reopened_node = reopened
            .snapshot(false)
            .nodes
            .into_iter()
            .find(|n| n.id == item.id)
            .expect("node");
        assert_eq!(reopened_node.properties["verified"], serde_json::json!(true));
    }
}
