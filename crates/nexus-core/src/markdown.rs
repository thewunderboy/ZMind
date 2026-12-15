use crate::model::{NodeFrontmatter, NODE_SCHEMA_VERSION};
use chrono::Utc;
use sha2::{Digest, Sha256};
use thiserror::Error;
use ulid::Ulid;

#[derive(Debug, Error)]
pub enum MarkdownError {
    #[error("failed to parse YAML frontmatter: {0}")]
    Yaml(#[from] serde_yaml::Error),
}

/// Computes the lowercase hex SHA-256 digest of raw file bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Parses a Markdown document with optional YAML frontmatter (`--- ... ---`).
///
/// If an external tool (such as Obsidian) created a plain `.md` file without
/// NEXUS frontmatter, this generates a deterministic fallback `NodeFrontmatter`
/// using the filename or first `# Heading` and returns `needs_id_backfill = true`.
pub fn parse_markdown_node(
    raw: &str,
    fallback_title: &str,
) -> Result<(NodeFrontmatter, String, bool), MarkdownError> {
    let normalized = raw.replace("\r\n", "\n");

    if let Some((yaml_str, body)) = split_frontmatter(&normalized) {
        let mut fm: NodeFrontmatter = serde_yaml::from_str(yaml_str)?;
        let mut needs_backfill = false;
        if fm.id.trim().is_empty() {
            fm.id = Ulid::new().to_string();
            needs_backfill = true;
        }
        if fm.title.trim().is_empty() {
            fm.title = extract_h1_title(body).unwrap_or_else(|| fallback_title.to_string());
        }
        return Ok((fm, body.to_string(), needs_backfill));
    }

    let now = Utc::now().to_rfc3339();
    let title = extract_h1_title(&normalized).unwrap_or_else(|| fallback_title.to_string());
    let fm = NodeFrontmatter {
        id: Ulid::new().to_string(),
        schema_version: NODE_SCHEMA_VERSION,
        node_type: "topic".to_string(),
        title,
        status: "active".to_string(),
        priority: None,
        life_area: None,
        tags: Vec::new(),
        relations: Vec::new(),
        temporal: None,
        unlock_rule: None,
        properties: Default::default(),
        created_at: now.clone(),
        updated_at: now,
    };
    Ok((fm, normalized, true))
}

/// Serializes canonical YAML frontmatter and Markdown body into an ordinary `.md` string.
pub fn serialize_markdown_node(
    frontmatter: &NodeFrontmatter,
    body: &str,
) -> Result<String, MarkdownError> {
    let yaml = serde_yaml::to_string(frontmatter)?;
    let trimmed_yaml = yaml.trim_start_matches("---\n").trim_end();
    let clean_body = body.trim_start_matches('\n');

    if clean_body.is_empty() {
        Ok(format!("---\n{}\n---\n", trimmed_yaml))
    } else {
        Ok(format!("---\n{}\n---\n\n{}\n", trimmed_yaml, clean_body.trim_end()))
    }
}

/// Produces a filesystem-safe slug for readable `.md` filenames while keeping
/// the stable ULID suffix as the authoritative collision-free identifier.
pub fn node_filename(title: &str, id: &str) -> String {
    let slug: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let compact: String = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let prefix = if compact.is_empty() {
        "node".to_string()
    } else {
        compact.chars().take(48).collect()
    };
    let short_id: String = id.chars().rev().take(8).collect::<String>().chars().rev().collect();
    format!("{}-{}.md", prefix, short_id)
}

fn split_frontmatter(input: &str) -> Option<(&str, &str)> {
    let after_open = input.strip_prefix("---\n")?;
    if let Some(end_idx) = after_open.find("\n---\n") {
        let yaml = &after_open[..end_idx];
        let rest = &after_open[end_idx + 5..];
        return Some((yaml, rest));
    }
    if let Some(yaml) = after_open.strip_suffix("\n---") {
        return Some((yaml, ""));
    }
    None
}

fn extract_h1_title(body: &str) -> Option<String> {
    body.lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("# ").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
}

/// Parsed `[[target]]`, `[[target|alias]]`, or `[[id:ULID|alias]]` reference in Markdown prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiLinkRef {
    pub raw_target: String,
    pub explicit_id: Option<String>,
    pub alias: Option<String>,
}

/// Extracts Obsidian-style `[[wiki links]]` from Markdown body while ignoring fenced/inline code.
pub fn extract_wiki_links(body: &str) -> Vec<WikiLinkRef> {
    let mut results = Vec::new();
    let mut in_fenced_code = false;

    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fenced_code = !in_fenced_code;
            continue;
        }
        if in_fenced_code {
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut in_inline_code = false;

        while i < chars.len() {
            if chars[i] == '`' {
                in_inline_code = !in_inline_code;
                i += 1;
                continue;
            }
            if !in_inline_code && i + 1 < chars.len() && chars[i] == '[' && chars[i + 1] == '[' {
                let start = i + 2;
                let mut end = start;
                while end + 1 < chars.len() && !(chars[end] == ']' && chars[end + 1] == ']') {
                    end += 1;
                }
                if end + 1 < chars.len() && chars[end] == ']' && chars[end + 1] == ']' {
                    let inner: String = chars[start..end].iter().collect();
                    let trimmed_inner = inner.trim();
                    if !trimmed_inner.is_empty() {
                        let (target_part, alias_part) = match trimmed_inner.split_once('|') {
                            Some((t, a)) => (t.trim(), Some(a.trim().to_string())),
                            None => (trimmed_inner, None),
                        };
                        // Strip optional heading/block anchor `Target#Section`.
                        let clean_target = target_part.split('#').next().unwrap_or(target_part).trim();
                        if !clean_target.is_empty() {
                            let explicit_id = clean_target
                                .strip_prefix("id:")
                                .map(|id| id.trim().to_string())
                                .filter(|id| !id.is_empty());
                            results.push(WikiLinkRef {
                                raw_target: clean_target.to_string(),
                                explicit_id,
                                alias: alias_part.filter(|a| !a.is_empty()),
                            });
                        }
                    }
                    i = end + 2;
                    continue;
                }
            }
            i += 1;
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_markdown_and_backfills_ulid() {
        let raw = "# External Obsidian Note\r\n\r\nSome content with [[Link]].";
        let (fm, body, needs_backfill) = parse_markdown_node(raw, "fallback").expect("parse");
        assert!(needs_backfill);
        assert!(!fm.id.is_empty());
        assert_eq!(fm.title, "External Obsidian Note");
        assert!(body.contains("[[Link]]"));

        let serialized = serialize_markdown_node(&fm, &body).expect("serialize");
        let (fm2, body2, needs_backfill2) =
            parse_markdown_node(&serialized, "fallback").expect("reparse");
        assert!(!needs_backfill2);
        assert_eq!(fm2.id, fm.id);
        assert_eq!(fm2.title, fm.title);
        assert_eq!(body2.trim(), body.trim());
    }

    #[test]
    fn generates_safe_slug_with_stable_id_suffix() {
        let name = node_filename("Career & Remote Platform Engineering!", "01JFA8X2K9M4P7Q1R3S5T6V8W0");
        assert_eq!(name, "career-remote-platform-engineering-S5T6V8W0.md");
    }

    #[test]
    fn extracts_wiki_links_and_ignores_code_blocks() {
        let body = "\
See [[Emergency Fund]] and [[id:01ABC123|Target Note]] plus [[Goal#Milestone]].\n\
Inline `[[Ignored Inline]]` should skip.\n\
```markdown\n\
[[Ignored Fenced]]\n\
```\n\
Final [[Cloud Cert]].";
        let links = extract_wiki_links(body);
        assert_eq!(links.len(), 4);
        assert_eq!(links[0].raw_target, "Emergency Fund");
        assert_eq!(links[0].explicit_id, None);
        assert_eq!(links[1].explicit_id.as_deref(), Some("01ABC123"));
        assert_eq!(links[1].alias.as_deref(), Some("Target Note"));
        assert_eq!(links[2].raw_target, "Goal");
        assert_eq!(links[3].raw_target, "Cloud Cert");
    }
}
