use crate::markdown::extract_wiki_links;
use crate::model::{
    EdgeOrigin, GraphEdge, GraphSnapshot, NexusNode, NodeGraphAnalysis, NodeSummary, RelationType,
};
use std::collections::{HashMap, HashSet, VecDeque};

/// Resolves all canonical frontmatter edges and inline Markdown `[[wiki links]]` across a vault.
pub fn resolve_all_edges(nodes: &HashMap<String, NexusNode>) -> Vec<GraphEdge> {
    let mut title_lookup: HashMap<String, String> = HashMap::new();
    let mut stem_lookup: HashMap<String, String> = HashMap::new();

    for (id, node) in nodes {
        title_lookup
            .entry(node.frontmatter.title.trim().to_lowercase())
            .or_insert_with(|| id.clone());
        if let Some(stem) = std::path::Path::new(&node.relative_path)
            .file_stem()
            .and_then(|s| s.to_str())
        {
            stem_lookup
                .entry(stem.trim().to_lowercase())
                .or_insert_with(|| id.clone());
        }
    }

    let mut edges = Vec::new();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();

    // 1. Canonical YAML frontmatter relations.
    let mut sorted_ids: Vec<&String> = nodes.keys().collect();
    sorted_ids.sort();

    for source_id in &sorted_ids {
        let node = &nodes[*source_id];
        for rel in &node.frontmatter.relations {
            if !nodes.contains_key(&rel.to) || &rel.to == *source_id {
                continue;
            }
            let rel_name = rel.rel_type.as_str().to_string();
            let key = ((*source_id).clone(), rel.to.clone(), rel_name.clone());
            if seen.insert(key) {
                edges.push(GraphEdge {
                    source_id: (*source_id).clone(),
                    target_id: rel.to.clone(),
                    rel_type: rel_name,
                    required: rel.required,
                    note: rel.note.clone(),
                    origin: EdgeOrigin::Frontmatter,
                });
            }
        }
    }

    // 2. Inline Obsidian-style `[[wiki links]]` resolved to `references` edges.
    for source_id in &sorted_ids {
        let node = &nodes[*source_id];
        for link in extract_wiki_links(&node.body) {
            let target_id = if let Some(explicit) = &link.explicit_id {
                if nodes.contains_key(explicit) {
                    Some(explicit.clone())
                } else {
                    None
                }
            } else {
                let lower = link.raw_target.to_lowercase();
                title_lookup
                    .get(&lower)
                    .or_else(|| stem_lookup.get(&lower))
                    .cloned()
            };

            if let Some(tid) = target_id {
                if &tid == *source_id {
                    continue;
                }
                let rel_name = RelationType::References.as_str().to_string();
                let key = ((*source_id).clone(), tid.clone(), rel_name.clone());
                if seen.insert(key) {
                    edges.push(GraphEdge {
                        source_id: (*source_id).clone(),
                        target_id: tid,
                        rel_type: rel_name,
                        required: false,
                        note: link.alias,
                        origin: EdgeOrigin::WikiLink,
                    });
                }
            }
        }
    }

    edges
}

/// Computes parent IDs (`parent_of` incoming or `child_of` outgoing) for a node.
pub fn compute_parent_ids(node_id: &str, edges: &[GraphEdge]) -> Vec<String> {
    let mut parents = HashSet::new();
    for edge in edges {
        if edge.target_id == node_id && edge.rel_type == "parent_of" {
            parents.insert(edge.source_id.clone());
        } else if edge.source_id == node_id && edge.rel_type == "child_of" {
            parents.insert(edge.target_id.clone());
        }
    }
    let mut out: Vec<String> = parents.into_iter().collect();
    out.sort();
    out
}

/// Builds the full global graph snapshot sharing canonical nodes.
pub fn build_graph_snapshot(
    root_id: &str,
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
) -> GraphSnapshot {
    let reachable = undirected_reachable_from_root(root_id, nodes, edges);

    let mut orphan_ids: Vec<String> = nodes
        .keys()
        .filter(|id| *id != root_id && !reachable.contains(*id))
        .cloned()
        .collect();
    orphan_ids.sort();

    let mut shared_node_ids = Vec::new();
    for id in nodes.keys() {
        let parents = compute_parent_ids(id, edges);
        if parents.len() > 1 {
            shared_node_ids.push(id.clone());
        }
    }
    shared_node_ids.sort();

    let mut node_summaries: Vec<NodeSummary> = nodes.values().map(NodeSummary::from).collect();
    node_summaries.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));

    GraphSnapshot {
        root_id: root_id.to_string(),
        nodes: node_summaries,
        edges: edges.to_vec(),
        orphan_ids,
        shared_node_ids,
    }
}

/// Performs cycle-safe Back-to-Root analysis, backlink lookup, and dependency tracing for `node_id`.
pub fn analyze_node(
    root_id: &str,
    node_id: &str,
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
) -> NodeGraphAnalysis {
    let outgoing: Vec<GraphEdge> = edges
        .iter()
        .filter(|e| e.source_id == node_id)
        .cloned()
        .collect();

    let backlinks: Vec<GraphEdge> = edges
        .iter()
        .filter(|e| e.target_id == node_id)
        .cloned()
        .collect();

    let parent_ids = compute_parent_ids(node_id, edges);
    let paths_to_root = find_paths_to_root(root_id, node_id, edges, 8, 32);

    // Upstream prerequisites (cycle-safe BFS).
    let prerequisite_ids = bfs_follow(node_id, edges, |curr, edge| {
        if edge.source_id == curr
            && matches!(edge.rel_type.as_str(), "depends_on" | "caused_by")
        {
            Some(edge.target_id.clone())
        } else if edge.target_id == curr
            && matches!(edge.rel_type.as_str(), "blocks" | "enables")
        {
            Some(edge.source_id.clone())
        } else {
            None
        }
    });

    // Downstream effects (cycle-safe BFS).
    let downstream_ids = bfs_follow(node_id, edges, |curr, edge| {
        if edge.source_id == curr
            && matches!(
                edge.rel_type.as_str(),
                "parent_of" | "enables" | "blocks" | "contributes_to"
            )
        {
            Some(edge.target_id.clone())
        } else if edge.target_id == curr
            && matches!(edge.rel_type.as_str(), "depends_on" | "caused_by" | "child_of")
        {
            Some(edge.source_id.clone())
        } else {
            None
        }
    });

    let reachable = undirected_reachable_from_root(root_id, nodes, edges);
    let is_orphan = node_id != root_id && !reachable.contains(node_id);

    NodeGraphAnalysis {
        node_id: node_id.to_string(),
        outgoing,
        backlinks,
        paths_to_root,
        prerequisite_ids,
        downstream_ids,
        parent_ids,
        is_orphan,
    }
}

/// Finds existing nodes with matching or closely similar normalized titles to prevent duplicates.
pub fn find_similar_nodes(
    title: &str,
    nodes: &HashMap<String, NexusNode>,
    exclude_id: Option<&str>,
) -> Vec<NodeSummary> {
    let query_norm = normalize_title(title);
    if query_norm.is_empty() {
        return Vec::new();
    }

    let mut matches: Vec<(u8, NodeSummary)> = Vec::new();
    for node in nodes.values() {
        if exclude_id == Some(node.frontmatter.id.as_str()) {
            continue;
        }
        let cand_norm = normalize_title(&node.frontmatter.title);
        if cand_norm == query_norm {
            matches.push((0, NodeSummary::from(node)));
        } else if cand_norm.contains(&query_norm) || query_norm.contains(&cand_norm) {
            matches.push((1, NodeSummary::from(node)));
        }
    }

    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
    matches.into_iter().take(8).map(|(_, n)| n).collect()
}

fn normalize_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn undirected_reachable_from_root(
    root_id: &str,
    nodes: &HashMap<String, NexusNode>,
    edges: &[GraphEdge],
) -> HashSet<String> {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for edge in edges {
        adj.entry(edge.source_id.as_str())
            .or_default()
            .push(edge.target_id.as_str());
        adj.entry(edge.target_id.as_str())
            .or_default()
            .push(edge.source_id.as_str());
    }

    let mut visited = HashSet::new();
    if !nodes.contains_key(root_id) {
        return visited;
    }
    let mut queue = VecDeque::new();
    visited.insert(root_id.to_string());
    queue.push_back(root_id);

    while let Some(curr) = queue.pop_front() {
        if let Some(neighbors) = adj.get(curr) {
            for next in neighbors {
                if visited.insert((*next).to_string()) {
                    queue.push_back(next);
                }
            }
        }
    }

    visited
}

/// Cycle-safe Back-to-Root pathfinder returning paths ordered `[root_id, ..., target_id]`.
fn find_paths_to_root(
    root_id: &str,
    target_id: &str,
    edges: &[GraphEdge],
    max_paths: usize,
    max_depth: usize,
) -> Vec<Vec<String>> {
    if target_id == root_id {
        return vec![vec![root_id.to_string()]];
    }

    // Build upward adjacency map from node -> set of upward parent/origin nodes.
    let mut up_adj: HashMap<String, Vec<String>> = HashMap::new();
    for edge in edges {
        let up = match edge.rel_type.as_str() {
            "parent_of" | "enables" | "achieved_through" if edge.target_id != edge.source_id => {
                Some((edge.target_id.clone(), edge.source_id.clone()))
            }
            "child_of" | "contributes_to" | "derived_from" if edge.target_id != edge.source_id => {
                Some((edge.source_id.clone(), edge.target_id.clone()))
            }
            _ => None,
        };
        if let Some((from, to)) = up {
            let list = up_adj.entry(from).or_default();
            if !list.contains(&to) {
                list.push(to);
            }
        }
    }

    let mut results = Vec::new();
    let mut path = vec![target_id.to_string()];
    let mut on_path = HashSet::new();
    on_path.insert(target_id.to_string());

    fn dfs(
        curr: &str,
        root_id: &str,
        up_adj: &HashMap<String, Vec<String>>,
        path: &mut Vec<String>,
        on_path: &mut HashSet<String>,
        results: &mut Vec<Vec<String>>,
        max_paths: usize,
        max_depth: usize,
    ) {
        if results.len() >= max_paths {
            return;
        }
        if curr == root_id {
            let mut forward = path.clone();
            forward.reverse();
            results.push(forward);
            return;
        }
        if path.len() >= max_depth {
            return;
        }
        if let Some(parents) = up_adj.get(curr) {
            for parent in parents {
                if on_path.contains(parent) {
                    continue;
                }
                on_path.insert(parent.clone());
                path.push(parent.clone());
                dfs(
                    parent,
                    root_id,
                    up_adj,
                    path,
                    on_path,
                    results,
                    max_paths,
                    max_depth,
                );
                path.pop();
                on_path.remove(parent);
                if results.len() >= max_paths {
                    return;
                }
            }
        }
    }

    dfs(
        target_id,
        root_id,
        &up_adj,
        &mut path,
        &mut on_path,
        &mut results,
        max_paths,
        max_depth,
    );

    results
}

fn bfs_follow<F>(start_id: &str, edges: &[GraphEdge], step: F) -> Vec<String>
where
    F: Fn(&str, &GraphEdge) -> Option<String>,
{
    let mut visited = HashSet::new();
    visited.insert(start_id.to_string());
    let mut queue = VecDeque::new();
    queue.push_back(start_id.to_string());
    let mut out = Vec::new();

    while let Some(curr) = queue.pop_front() {
        for edge in edges {
            if let Some(next) = step(&curr, edge) {
                if visited.insert(next.clone()) {
                    out.push(next.clone());
                    queue.push_back(next);
                }
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NodeFrontmatter, Relation, NODE_SCHEMA_VERSION};

    fn dummy_node(id: &str, title: &str, relations: Vec<Relation>, body: &str) -> NexusNode {
        NexusNode {
            frontmatter: NodeFrontmatter {
                id: id.to_string(),
                schema_version: NODE_SCHEMA_VERSION,
                node_type: if id == "root" { "root" } else { "topic" }.to_string(),
                title: title.to_string(),
                status: "active".to_string(),
                priority: None,
                life_area: None,
                tags: Vec::new(),
                relations,
                temporal: None,
                unlock_rule: None,
                properties: Default::default(),
                created_at: "2026-12-15T00:00:00Z".to_string(),
                updated_at: "2026-12-15T00:00:00Z".to_string(),
            },
            body: body.to_string(),
            relative_path: format!("{id}.md"),
            content_hash: "h".to_string(),
        }
    }

    #[test]
    fn resolves_shared_nodes_wiki_backlinks_and_cycles_safely() {
        let mut nodes = HashMap::new();
        nodes.insert(
            "root".into(),
            dummy_node(
                "root",
                "Root",
                vec![
                    Relation {
                        to: "career".into(),
                        rel_type: RelationType::ParentOf,
                        required: true,
                        note: None,
                    },
                    Relation {
                        to: "finance".into(),
                        rel_type: RelationType::ParentOf,
                        required: true,
                        note: None,
                    },
                ],
                "",
            ),
        );
        nodes.insert(
            "career".into(),
            dummy_node(
                "career",
                "Career",
                vec![Relation {
                    to: "shared".into(),
                    rel_type: RelationType::ParentOf,
                    required: true,
                    note: None,
                }],
                "See [[Shared Goal]] for details.",
            ),
        );
        nodes.insert(
            "finance".into(),
            dummy_node(
                "finance",
                "Finance",
                vec![Relation {
                    to: "shared".into(),
                    rel_type: RelationType::ParentOf,
                    required: true,
                    note: None,
                }],
                "",
            ),
        );
        // Intentional cycle: shared -> career via parent_of!
        nodes.insert(
            "shared".into(),
            dummy_node(
                "shared",
                "Shared Goal",
                vec![Relation {
                    to: "career".into(),
                    rel_type: RelationType::ParentOf,
                    required: false,
                    note: None,
                }],
                "",
            ),
        );
        nodes.insert(
            "orphan".into(),
            dummy_node("orphan", "Isolated Note", vec![], ""),
        );

        let edges = resolve_all_edges(&nodes);
        let snap = build_graph_snapshot("root", &nodes, &edges);
        assert_eq!(snap.orphan_ids, vec!["orphan".to_string()]);
        assert_eq!(
            snap.shared_node_ids,
            vec!["career".to_string(), "shared".to_string()]
        );

        let analysis = analyze_node("root", "shared", &nodes, &edges);
        assert_eq!(analysis.parent_ids, vec!["career".to_string(), "finance".to_string()]);
        assert!(analysis.paths_to_root.contains(&vec![
            "root".to_string(),
            "career".to_string(),
            "shared".to_string()
        ]));
        assert!(analysis.paths_to_root.contains(&vec![
            "root".to_string(),
            "finance".to_string(),
            "shared".to_string()
        ]));
        // Both frontmatter and wiki-link backlinks from `career` are captured.
        assert!(analysis
            .backlinks
            .iter()
            .any(|e| e.source_id == "career" && e.origin == EdgeOrigin::WikiLink));
    }
}
