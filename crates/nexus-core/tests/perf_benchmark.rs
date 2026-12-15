use nexus_core::markdown::serialize_markdown_node;
use nexus_core::model::{NodeFrontmatter, Relation, RelationType, NODE_SCHEMA_VERSION};
use nexus_core::{UpdateNodeRequest, VaultService};
use std::fs;
use std::time::Instant;
use tempfile::tempdir;
use ulid::Ulid;

fn seed_markdown_vault(dir: &std::path::Path, count: usize) -> String {
    let nodes_dir = dir.join("nodes");
    fs::create_dir_all(&nodes_dir).unwrap();

    let root_id = Ulid::new().to_string();
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count.saturating_sub(1) {
        ids.push(Ulid::new().to_string());
    }

    let root_rels: Vec<Relation> = ids
        .iter()
        .take(10)
        .map(|cid| Relation {
            to: cid.clone(),
            rel_type: RelationType::ParentOf,
            required: true,
            note: None,
        })
        .collect();

    let root_fm = NodeFrontmatter {
        id: root_id.clone(),
        schema_version: NODE_SCHEMA_VERSION,
        node_type: "root".to_string(),
        title: "NEXUS Root".to_string(),
        status: "active".to_string(),
        priority: None,
        life_area: None,
        tags: vec!["root".to_string()],
        relations: root_rels,
        temporal: None,
        unlock_rule: None,
        properties: Default::default(),
        created_at: "2026-12-15T00:00:00Z".to_string(),
        updated_at: "2026-12-15T00:00:00Z".to_string(),
    };
    let root_md = serialize_markdown_node(&root_fm, "Root node").unwrap();
    fs::write(dir.join("ROOT.md"), root_md).unwrap();

    for (idx, id) in ids.iter().enumerate() {
        let parent = if idx < 10 {
            root_id.clone()
        } else {
            ids[idx % 10].clone()
        };
        let fm = NodeFrontmatter {
            id: id.clone(),
            schema_version: NODE_SCHEMA_VERSION,
            node_type: if idx % 5 == 0 { "goal" } else { "topic" }.to_string(),
            title: format!("Benchmark Node {idx}"),
            status: "active".to_string(),
            priority: None,
            life_area: Some(if idx % 2 == 0 { "career" } else { "learning" }.to_string()),
            tags: vec!["bench".to_string()],
            relations: vec![Relation {
                to: parent,
                rel_type: RelationType::ChildOf,
                required: true,
                note: None,
            }],
            temporal: None,
            unlock_rule: None,
            properties: Default::default(),
            created_at: "2026-12-15T00:00:00Z".to_string(),
            updated_at: "2026-12-15T00:00:00Z".to_string(),
        };
        let body = format!("Benchmark prose for node {idx} referencing [[Benchmark Node 0]].");
        let md = serialize_markdown_node(&fm, &body).unwrap();
        fs::write(nodes_dir.join(format!("node-{idx}-{id}.md")), md).unwrap();
    }

    ids.first().cloned().unwrap_or(root_id)
}

#[test]
fn benchmark_1000_and_5000_node_vaults() {
    for count in [1000usize, 5000usize] {
        let dir = tempdir().unwrap();
        let target_id = seed_markdown_vault(dir.path(), count);

        let t_open = Instant::now();
        let (mut svc, rebuilt) = VaultService::open_or_init(dir.path()).unwrap();
        let open_ms = t_open.elapsed().as_secs_f64() * 1000.0;
        assert!(rebuilt);

        let t_update = Instant::now();
        svc.update_node(UpdateNodeRequest {
            id: target_id.clone(),
            body: Some("Updated single-file incremental benchmark body".to_string()),
            ..Default::default()
        })
        .unwrap();
        let update_ms = t_update.elapsed().as_secs_f64() * 1000.0;

        let t_search = Instant::now();
        let hits = svc.search("incremental", 10).unwrap();
        let search_ms = t_search.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(hits.len(), 1);

        let t_graph = Instant::now();
        let g = svc.graph_snapshot();
        let graph_ms = t_graph.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(g.nodes.len(), count);

        println!(
            "BENCHMARK[{count} nodes]: open_and_rebuild={open_ms:.2}ms | single_update={update_ms:.2}ms | fts5_search={search_ms:.2}ms | graph_snapshot={graph_ms:.2}ms"
        );
    }
}
