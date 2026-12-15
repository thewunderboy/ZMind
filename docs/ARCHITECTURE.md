# NEXUS Personal Operating System — Architecture & Stage 0 Specification

> **Project**: ZMind / NEXUS (`BACK TO ROOT` Framework)  
> **Target Platform**: Apple Silicon macOS (Baseline verified: macOS 27.3 `arm64`, Apple M5 Pro, 48 GiB unified memory)  
> **Status**: Stage 0 Architecture Proposal (Awaiting Approval)

---

## 1. Core Architectural Principles

1. **One Source of Truth**: Ordinary, human-readable Markdown files with YAML frontmatter in a user-owned vault are canonical.
2. **Derived Index Only**: `.nexus/index.sqlite` is strictly a rebuildable cache for search, graph queries, and UI state. Deleting it causes zero knowledge loss.
3. **Stable Identity**: Every node has an immutable ULID (`id`). Titles and file paths can change freely without breaking links or relationships.
4. **Shared Nodes, Many Views**: Mind Map, Knowledge Graph, Timeline, Canvas, and Dashboard project the same underlying node and edge records. Visual coordinates live in `.nexus/views/*.json`, separate from node prose.
5. **Temporal Integrity**: Historical facts are immutable against hypothetical simulations and AI predictions.
6. **AI & MCP Optionality**: Full offline utility with zero AI keys, no background LLM, and least-privilege, read-first MCP access.

---

## 2. Environment Audit & Workspace Assessment

| Component | Observed Status | Notes |
|---|---|---|
| OS & Arch | macOS 27.3 (`26C62`), `arm64` | Apple M5 Pro, 48 GiB RAM |
| Xcode / SDK | Xcode 27.2 (`27B52`), Swift 6.4.2 | `MacOSX27.2.sdk` available via `xcrun --sdk macosx` |
| Node.js / npm | Node `v26.14.0`, npm `11.21.3` | Available in `/opt/homebrew/bin` |
| SQLite / Git | SQLite `3.54.0`, Git `2.54.0` | System binaries available |
| Rust Toolchain | **Not installed** | `rustc`, `cargo`, `rustup` missing; requires install approval before Stage 1 |
| Workspace | `/Users/nelson-jk/Downloads/ZMind` | Empty directory; not yet initialized with Git |

---

## 3. Technology Decision Record (TDR-001)

**Selected Stack**: **Tauri 2 + Rust (`nexus-core`) + React / TypeScript (`WKWebView`) + SQLite (`rusqlite`)**

| Criterion | Tauri 2 + Rust + React/TS (Chosen) | Pure Native SwiftUI / AppKit |
|---|---|---|
| Interactive Visuals | High-FPS HTML5 Canvas/SVG pan-zoom, custom mind maps, branching timelines, freeform canvas | High engineering cost for custom graph/mind-map/canvas inline editing |
| Core Engine | Memory-safe Rust (`nexus-core`) for vault I/O, cycle-safe graph traversal, FSEvents watching, `rmcp` MCP server | Would require Swift + UniFFI or reimplementing MCP/graph primitives |
| macOS Footprint | Uses system `WKWebView` (no bundled Chromium/Node runtime) | Lowest baseline memory footprint |
| Native Integration | Native menus, file dialogs, notifications, Keychain, appearance via Tauri 2 plugins & capability scopes | Best-in-class native HIG integration |

**Decision Boundary**: Keep **100% of domain logic, vault persistence, graph traversal, and MCP hosting in pure Rust (`crates/nexus-core`)**, decoupled from Tauri IPC and React UI.

---

## 4. Canonical Data Model & Vault Layout

```text
<VaultRoot>/
├── .nexus/                          # NEXUS metadata & derived cache
│   ├── index.sqlite                 # DERIVED: FTS5 + graph/temporal index (rebuildable)
│   ├── config/
│   │   ├── types.yaml               # CANONICAL: Custom Node & Relation Type Registry
│   │   └── life_areas.yaml          # CANONICAL: Life Areas taxonomy
│   ├── views/
│   │   ├── mindmaps/<id>.json       # CANONICAL VIEW: Layout, x/y, collapsed state, colors
│   │   ├── timelines/<id>.json      # CANONICAL VIEW: Timeline viewport & branch lanes
│   │   └── canvases/<id>.json       # CANONICAL VIEW: Freeform shapes & node placements
│   ├── snapshots/                   # CANONICAL: Reset Line decision checkpoints
│   └── proposals/                   # STAGING: Unapproved AI/MCP drafts
├── attachments/                     # User binary assets
└── **/*.md                          # CANONICAL: User-organized Markdown nodes
```

### 4.1 Node Markdown Schema (`*.md`)

```yaml
---
id: 01JFA8X2K9M4P7Q1R3S5T6V8W0
schema_version: 1
type: bounty                         # Resolved via Type Registry (never renamed)
title: Purchase Premium Smartphone
status: blocked                      # active | planned | blocked | eligible | completed | archived
priority: medium
life_area: finance
tags: [milestone-reward, hardware]
temporal:
  kind: planned                      # historical_fact | current_state | scheduled | planned | hypothetical | prediction | outcome
  branch_id: main                    # "main" or hypothetical branch ID
  due_at: 2027-06-01T00:00:00Z
unlock_rule:
  operator: all                      # all (AND) | any (OR) | custom expression
  required_relations: [depends_on]
relations:                           # Portable typed edges owned by source node
  - to: 01JFA8X0000000000000000001
    type: depends_on
    required: true
  - to: 01JFA8X0000000000000000002
    type: depends_on
    required: false                  # Optional prerequisite
properties:
  target_budget_usd: 1400
created_at: 2026-12-15T11:10:00Z
updated_at: 2026-12-15T11:10:00Z
---
# Purchase Premium Smartphone

Unlocked after satisfying [[Emergency Fund Milestone]] and [[Stable Income]].
```

### 4.2 Canonical vs. Derived Synchronization Rules

1. **Atomic Writes**: Write to `.tmp` in target directory -> `fsync` -> atomic `rename`.
2. **Conflict Detection**: Compare current file SHA-256 against `sync_state.content_hash` in SQLite before writing; if modified externally (e.g., in Obsidian), surface a conflict prompt rather than overwriting.
3. **Incremental Reindexing**: `notify` FSEvents watcher debounces file changes (~100 ms), re-parses only modified `.md` files, updates SQLite in a single transaction, and emits reactive events to open views.

### 4.3 Obsidian Interoperability

- **Portable**: All `.md` files, folders, tags, YAML properties, attachments, and `[[Wiki Links]]` work directly in Obsidian.
- **NEXUS-Specific**: Typed `relations` frontmatter resolution, AND/OR Bounty unlock evaluation, XMind/Fishbone layouts, branching timelines, Reset Line diffs, and AI/MCP audit workflows.

---

## 5. BACK TO ROOT & Visual Synchronization

```mermaid
flowchart LR
    Vault["Markdown Vault (.md + .nexus/config + .nexus/views)"] <-->|"Atomic I/O + FSEvents"| Core["nexus-core (Rust Engine)"]
    Core <-->|"Incremental Index / Query"| DB[(".nexus/index.sqlite (Derived)")]
    Core -->|"Tauri Events / IPC"| Views
    subgraph Views["Synchronized Visual Projections"]
        MM["Mind Map (XMind-style)"]
        KG["Knowledge Graph"]
        TL["Branching Timeline"]
        CV["Freeform Canvas"]
        DBV["Mission Control Dashboard"]
    end
```

- **Cycle-Safe Back-to-Root Traversal**: Rust BFS/DFS using `HashSet<NodeId>` visited tracking computes upstream ancestry to Root, prerequisite satisfaction chains, downstream impact cones, and shared-node convergences without infinite recursion.
- **Temporal & Reset Line Separation**: `historical_fact` items are immutable by simulation or AI tools. Hypothetical scenarios live on non-`main` `branch_id` overlays. Reset Lines store immutable checkpoint manifests under `.nexus/snapshots/` for comparing intended vs. actual outcomes or rolling back plans without erasing real history.

---

## 6. AI & MCP Integration Plan

- **MCP Specification Alignment**: Built with `rmcp` (official Rust MCP SDK) targeting current MCP standards (`stdio` primary local transport; optional loopback `Streamable HTTP` later).
- **Least-Privilege Security Model**:
  - **Stage 5a (Read-Only)**: Exposes bounded tools (`search_nodes`, `read_node`, `query_neighborhood`, `inspect_timeline`, `list_blocked_goals`) respecting explicit vault scope allowlists/denylists (sensitive life areas excluded by default). Never exposes the full vault.
  - **Stage 5b (Proposal-Only Writes)**: External clients or local AI adapters may call `propose_draft_node` / `propose_relation`, writing only to `.nexus/proposals/` for explicit user review and approval.
- **Provider Abstraction**: `AiProvider` trait supports local endpoints, cloud APIs (keys stored in macOS Keychain), or `Disabled`.
- **Context Efficiency**: Graph-neighborhood + FTS5 retrieval under strict token budgets; no embeddings/vector DB until empirically justified.

---

## 7. Performance Budgets & Security Controls

### Target Performance Budgets (To Be Benchmarked in Stages 1–6)
- Cold launch to interactive Mind Map (1,000 nodes): `< 500 ms`
- Idle memory footprint (no AI active): `< 150 MB` RSS
- Idle CPU usage: `< 0.5%` (event-driven FSEvents; zero polling)
- Single-file incremental reindex: `< 10 ms`
- Full index rebuild (5,000 nodes): `< 1.5 s`
- Mind map interaction frame budget: `< 16 ms` (60+ fps)

### Security Controls
- Tauri 2 per-window capability permissions; least-privilege filesystem scoping to selected vault.
- Path traversal prevention (all node lookups resolve via validated ULIDs mapped in SQLite).
- Sanitized Markdown rendering + strict `WKWebView` CSP.
- macOS Keychain for optional AI credentials; persistent MCP/AI audit log.

---

## 8. Staged Roadmap & Stage 1 Vertical Slice

| Stage | Scope | Key Acceptance Criterion |
|---|---|---|
| **Stage 0** | Discovery, Environment Audit, Architecture | Architecture documented & approved (**Current**) |
| **Stage 1** | App shell, vault picker, Markdown CRUD, ULIDs, parent-child edges, keyboard-first Mind Map (`Tab`/`Enter`), atomic save, reopen/restore | Create branching mind map -> close app -> reopen -> recover identical tree from local `.md` files |
| **Stage 2** | Cross-links, backlinks, typed edges, shared-node references, Knowledge Graph view, cycle-safe Back-to-Root | Same node appears in multiple branches with zero content duplication; edits sync across views |
| **Stage 3** | Temporal properties, chronological Timeline, actual vs. hypothetical branches, Decision Checkpoints, Reset Line | Compare actual timeline vs. hypothetical future branch without mutating historical facts |
| **Stage 4** | Life areas, Type Registry, Vision/Missions/Goals/Bounties, AND/OR prerequisite rules, Mission Control Dashboard | Trace a Bounty back through required/optional prerequisites and across life areas |
| **Stage 5** | `AiProvider` trait, read-only `rmcp` MCP server, context retrieval, draft/approval queue, audit log | Authorized MCP client retrieves scoped node context without unrestricted vault access |
| **Stage 6** | Freeform Canvas, Fishbone layout, timeline simulation, native macOS Quick Look/polish, benchmarks | Verified performance budgets and polished workflows |
