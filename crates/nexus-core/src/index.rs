use crate::model::{
    EdgeOrigin, GraphEdge, NexusNode, NodeSummary, TemporalKind, TemporalMeta,
};
use rusqlite::{params, Connection};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct VaultIndex {
    conn: Connection,
}

impl VaultIndex {
    /// Opens (or creates) `.nexus/index.sqlite` and ensures the derived schema exists.
    pub fn open(db_path: &Path) -> Result<Self, IndexError> {
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS nodes (
                id TEXT PRIMARY KEY,
                node_type TEXT NOT NULL,
                title TEXT NOT NULL,
                status TEXT NOT NULL,
                priority TEXT,
                life_area TEXT,
                body TEXT NOT NULL,
                relative_path TEXT NOT NULL UNIQUE,
                content_hash TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                tags_json TEXT NOT NULL,
                relations_json TEXT NOT NULL,
                temporal_kind TEXT,
                branch_id TEXT,
                start_at TEXT,
                end_at TEXT,
                due_at TEXT
            );

            CREATE TABLE IF NOT EXISTS edges (
                source_id TEXT NOT NULL,
                target_id TEXT NOT NULL,
                rel_type TEXT NOT NULL,
                required INTEGER NOT NULL,
                note TEXT,
                origin TEXT NOT NULL DEFAULT 'frontmatter',
                PRIMARY KEY (source_id, target_id, rel_type)
            );

            CREATE INDEX IF NOT EXISTS idx_edges_target ON edges(target_id);
            CREATE INDEX IF NOT EXISTS idx_nodes_path ON nodes(relative_path);

            CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(
                id UNINDEXED,
                title,
                body,
                tags
            );
            ",
        )?;

        // Upgrade derived Stage 1 `edges` table seamlessly if `origin` column is absent.
        let has_origin: bool = {
            let mut stmt = conn.prepare("PRAGMA table_info(edges)")?;
            let cols = stmt.query_map([], |row| row.get::<_, String>(1))?;
            let found = cols.filter_map(Result::ok).any(|name| name == "origin");
            found
        };
        if !has_origin {
            conn.execute(
                "ALTER TABLE edges ADD COLUMN origin TEXT NOT NULL DEFAULT 'frontmatter'",
                [],
            )?;
        }

        // Upgrade derived Stage 1/2 `nodes` table if temporal columns are absent.
        let existing_node_cols: Vec<String> = {
            let mut stmt = conn.prepare("PRAGMA table_info(nodes)")?;
            let cols = stmt.query_map([], |row| row.get::<_, String>(1))?;
            let collected: Vec<String> = cols.filter_map(Result::ok).collect();
            collected
        };
        for col in ["temporal_kind", "branch_id", "start_at", "end_at", "due_at"] {
            if !existing_node_cols.iter().any(|c| c == col) {
                conn.execute(&format!("ALTER TABLE nodes ADD COLUMN {col} TEXT"), [])?;
            }
        }

        Ok(Self { conn })
    }

    /// Rebuilds the entire derived SQLite index from canonical Markdown nodes and resolved edges.
    pub fn rebuild_all(
        &mut self,
        nodes: &[NexusNode],
        resolved_edges: &[GraphEdge],
    ) -> Result<(), IndexError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM edges", [])?;
        tx.execute("DELETE FROM nodes", [])?;
        tx.execute("DELETE FROM nodes_fts", [])?;

        for node in nodes {
            Self::insert_node_row_tx(&tx, node)?;
        }
        for edge in resolved_edges {
            Self::insert_edge_row_tx(&tx, edge)?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Inserts or updates a single node and replaces all resolved edges in the derived index.
    pub fn upsert_node_with_edges(
        &mut self,
        node: &NexusNode,
        resolved_edges: &[GraphEdge],
    ) -> Result<(), IndexError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM nodes_fts WHERE id = ?1", params![node.frontmatter.id])?;
        tx.execute("DELETE FROM nodes WHERE id = ?1", params![node.frontmatter.id])?;
        Self::insert_node_row_tx(&tx, node)?;

        tx.execute("DELETE FROM edges", [])?;
        for edge in resolved_edges {
            Self::insert_edge_row_tx(&tx, edge)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes a node and refreshes resolved edges from canonical state.
    pub fn remove_node_with_edges(
        &mut self,
        node_id: &str,
        resolved_edges: &[GraphEdge],
    ) -> Result<(), IndexError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM nodes_fts WHERE id = ?1", params![node_id])?;
        tx.execute("DELETE FROM nodes WHERE id = ?1", params![node_id])?;
        tx.execute("DELETE FROM edges", [])?;
        for edge in resolved_edges {
            Self::insert_edge_row_tx(&tx, edge)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Lists all indexed nodes ordered by creation timestamp.
    pub fn list_nodes(&self) -> Result<Vec<NodeSummary>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, node_type, title, status, priority, life_area, body,
                    relative_path, content_hash, created_at, updated_at, tags_json, relations_json,
                    temporal_kind, branch_id, start_at, end_at, due_at
             FROM nodes
             ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], Self::row_to_node_summary)?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Full-text searches indexed nodes using FTS5 with safe query sanitization.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<NodeSummary>, IndexError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(|t| {
                let clean: String = t
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                if clean.is_empty() {
                    String::new()
                } else {
                    format!("\"{}\"*", clean.replace('"', ""))
                }
            })
            .filter(|t| !t.is_empty())
            .collect();

        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let match_expr = tokens.join(" AND ");
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.node_type, n.title, n.status, n.priority, n.life_area, n.body,
                    n.relative_path, n.content_hash, n.created_at, n.updated_at, n.tags_json, n.relations_json,
                    n.temporal_kind, n.branch_id, n.start_at, n.end_at, n.due_at
             FROM nodes_fts f
             JOIN nodes n ON n.id = f.id
             WHERE nodes_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2",
        )?;

        let rows = stmt.query_map(params![match_expr, limit as i64], Self::row_to_node_summary)?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn row_to_node_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<NodeSummary> {
        let tags_json: String = row.get(11)?;
        let relations_json: String = row.get(12)?;
        let temporal_kind: Option<String> = row.get(13)?;
        let branch_id: Option<String> = row.get(14)?;
        let start_at: Option<String> = row.get(15)?;
        let end_at: Option<String> = row.get(16)?;
        let due_at: Option<String> = row.get(17)?;

        let temporal = temporal_kind.and_then(|kind_str| {
            let kind = match kind_str.as_str() {
                "historical_fact" => TemporalKind::HistoricalFact,
                "current_state" => TemporalKind::CurrentState,
                "scheduled" => TemporalKind::Scheduled,
                "planned" => TemporalKind::Planned,
                "hypothetical" => TemporalKind::Hypothetical,
                "prediction" => TemporalKind::Prediction,
                "outcome" => TemporalKind::Outcome,
                _ => return None,
            };
            Some(TemporalMeta {
                kind,
                branch_id: branch_id.unwrap_or_else(|| "main".to_string()),
                start_at,
                end_at,
                due_at,
                confidence: None,
                checkpoint_id: None,
                ai_generated: false,
            })
        });

        Ok(NodeSummary {
            id: row.get(0)?,
            node_type: row.get(1)?,
            title: row.get(2)?,
            status: row.get(3)?,
            priority: row.get(4)?,
            life_area: row.get(5)?,
            body: row.get(6)?,
            relative_path: row.get(7)?,
            content_hash: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
            tags: serde_json::from_str(&tags_json).unwrap_or_default(),
            relations: serde_json::from_str(&relations_json).unwrap_or_default(),
            temporal,
            unlock_rule: None,
            properties: Default::default(),
        })
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, IndexError> {
        let mut stmt = self.conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<(), IndexError> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Queries parent-child edges directly from the derived `edges` table.
    pub fn children_of(&self, parent_id: &str) -> Result<Vec<String>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT target_id FROM edges WHERE source_id = ?1 AND rel_type = 'parent_of'",
        )?;
        let rows = stmt.query_map(params![parent_id], |row| row.get(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Queries incoming backlink edges for `target_id` directly from SQLite.
    pub fn backlinks_for(&self, target_id: &str) -> Result<Vec<GraphEdge>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id, target_id, rel_type, required, note, origin
             FROM edges WHERE target_id = ?1",
        )?;
        let rows = stmt.query_map(params![target_id], |row| {
            let origin_str: String = row.get(5)?;
            let origin = if origin_str == "wiki_link" {
                EdgeOrigin::WikiLink
            } else {
                EdgeOrigin::Frontmatter
            };
            Ok(GraphEdge {
                source_id: row.get(0)?,
                target_id: row.get(1)?,
                rel_type: row.get(2)?,
                required: row.get::<_, i64>(3)? != 0,
                note: row.get(4)?,
                origin,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn insert_node_row_tx(
        tx: &rusqlite::Transaction<'_>,
        node: &NexusNode,
    ) -> Result<(), IndexError> {
        let fm = &node.frontmatter;
        let tags_json = serde_json::to_string(&fm.tags)?;
        let relations_json = serde_json::to_string(&fm.relations)?;
        let temporal_kind = fm.temporal.as_ref().map(|t| t.kind.as_str());
        let branch_id = fm.temporal.as_ref().map(|t| t.branch_id.as_str());
        let start_at = fm.temporal.as_ref().and_then(|t| t.start_at.as_deref());
        let end_at = fm.temporal.as_ref().and_then(|t| t.end_at.as_deref());
        let due_at = fm.temporal.as_ref().and_then(|t| t.due_at.as_deref());

        tx.execute(
            "INSERT INTO nodes (
                id, node_type, title, status, priority, life_area, body,
                relative_path, content_hash, created_at, updated_at, tags_json, relations_json,
                temporal_kind, branch_id, start_at, end_at, due_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                fm.id,
                fm.node_type,
                fm.title,
                fm.status,
                fm.priority,
                fm.life_area,
                node.body,
                node.relative_path,
                node.content_hash,
                fm.created_at,
                fm.updated_at,
                tags_json,
                relations_json,
                temporal_kind,
                branch_id,
                start_at,
                end_at,
                due_at,
            ],
        )?;

        let tags_text = fm.tags.join(" ");
        tx.execute(
            "INSERT INTO nodes_fts (id, title, body, tags) VALUES (?1, ?2, ?3, ?4)",
            params![fm.id, fm.title, node.body, tags_text],
        )?;

        Ok(())
    }

    fn insert_edge_row_tx(
        tx: &rusqlite::Transaction<'_>,
        edge: &GraphEdge,
    ) -> Result<(), IndexError> {
        let origin_str = match edge.origin {
            EdgeOrigin::Frontmatter => "frontmatter",
            EdgeOrigin::WikiLink => "wiki_link",
        };
        tx.execute(
            "INSERT OR IGNORE INTO edges (source_id, target_id, rel_type, required, note, origin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                edge.source_id,
                edge.target_id,
                edge.rel_type,
                if edge.required { 1 } else { 0 },
                edge.note,
                origin_str,
            ],
        )?;
        Ok(())
    }
}
