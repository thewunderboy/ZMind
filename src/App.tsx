import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { listen } from '@tauri-apps/api/event';
import {
  Clock,
  Fish,
  FolderOpen,
  GitFork,
  LayoutDashboard,
  Link2,
  Network,
  PanelRight,
  PenTool,
  Plus,
  RotateCcw,
  RotateCw,
  Search,
  ShieldCheck,
  Spline,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import * as api from './api/tauri';
import { AiMcpView } from './components/AiMcpView';
import { CanvasView } from './components/CanvasView';
import { DashboardView } from './components/DashboardView';
import { KnowledgeGraphView } from './components/KnowledgeGraphView';
import { LinkNodeModal } from './components/LinkNodeModal';
import { MindMapCanvas } from './components/MindMapCanvas';
import { NodeInspector } from './components/NodeInspector';
import { TimelineView } from './components/TimelineView';
import { VaultWelcome } from './components/VaultWelcome';
import { computeMindMapLayout, type MindMapLayoutMode } from './state/mindmapStore';
import type {
  DashboardSnapshot,
  GraphSnapshot,
  MindMapViewState,
  NodeGraphAnalysis,
  NodeSummary,
  TemporalMeta,
  TimelineSnapshot,
  UndoEntry,
  UnlockRule,
  VaultSnapshot,
} from './types/nexus';

const RECENT_VAULTS_KEY = 'nexus.recentVaults';
const LAST_VAULT_KEY = 'nexus.lastVault';

function readRecentVaults(): string[] {
  try {
    const raw = localStorage.getItem(RECENT_VAULTS_KEY);
    return raw ? (JSON.parse(raw) as string[]) : [];
  } catch {
    return [];
  }
}

function recordRecentVault(path: string): string[] {
  const next = [path, ...readRecentVaults().filter((p) => p !== path)].slice(0, 6);
  localStorage.setItem(RECENT_VAULTS_KEY, JSON.stringify(next));
  localStorage.setItem(LAST_VAULT_KEY, path);
  return next;
}

export function App() {
  const [snapshot, setSnapshot] = useState<VaultSnapshot | null>(null);
  const [graphSnapshot, setGraphSnapshot] = useState<GraphSnapshot | null>(null);
  const [timelineSnapshot, setTimelineSnapshot] = useState<TimelineSnapshot | null>(null);
  const [dashboardSnapshot, setDashboardSnapshot] = useState<DashboardSnapshot | null>(null);
  const [nodeAnalysis, setNodeAnalysis] = useState<NodeGraphAnalysis | null>(null);

  const [viewMode, setViewMode] = useState<
    'mindmap' | 'graph' | 'timeline' | 'canvas' | 'dashboard' | 'ai_mcp'
  >('mindmap');
  const [layoutMode, setLayoutMode] = useState<MindMapLayoutMode>('balanced');
  const [notice, setNotice] = useState<string | null>(null);
  const [showCrossLinks, setShowCrossLinks] = useState(true);
  const [linkModalSourceId, setLinkModalSourceId] = useState<string | null>(null);

  const [suggestedPath, setSuggestedPath] = useState('');
  const [recentVaults, setRecentVaults] = useState<string[]>(() => readRecentVaults());
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [inspectorOpen, setInspectorOpen] = useState(true);

  const [searchQuery, setSearchQuery] = useState('');
  const [searchHits, setSearchHits] = useState<NodeSummary[]>([]);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const [undoStack, setUndoStack] = useState<UndoEntry[]>([]);
  const [redoStack, setRedoStack] = useState<UndoEntry[]>([]);

  const syncGraphData = useCallback(async (focusNodeId?: string | null) => {
    try {
      const [g, t, d] = await Promise.all([
        api.getGraphSnapshot(),
        api.getTimelineSnapshot(),
        api.getDashboardSnapshot(),
      ]);
      setGraphSnapshot(g);
      setTimelineSnapshot(t);
      setDashboardSnapshot(d);
      if (focusNodeId) {
        const analysis = await api.analyzeNodeGraph(focusNodeId);
        setNodeAnalysis(analysis);
      }
    } catch {
      // Ignore transient graph fetch errors during vault transitions.
    }
  }, []);

  const handleOpenVault = useCallback(
    async (vaultPath: string) => {
      setLoading(true);
      setError(null);
      try {
        const snap = await api.openVault(vaultPath);
        setSnapshot(snap);
        setSelectedId(snap.rootId);
        setEditingId(null);
        setUndoStack([]);
        setRedoStack([]);
        setRecentVaults(recordRecentVault(snap.vaultPath));
        await syncGraphData(snap.rootId);
      } catch (err) {
        setError(String(err));
      } finally {
        setLoading(false);
      }
    },
    [syncGraphData],
  );

  useEffect(() => {
    api
      .getDefaultVaultPath()
      .then((path) => setSuggestedPath(path))
      .catch(() => {});

    const last = localStorage.getItem(LAST_VAULT_KEY);
    if (last) {
      handleOpenVault(last);
    }
  }, [handleOpenVault]);

  useEffect(() => {
    if (!snapshot || !selectedId) {
      setNodeAnalysis(null);
      return;
    }
    api
      .analyzeNodeGraph(selectedId)
      .then(setNodeAnalysis)
      .catch(() => setNodeAnalysis(null));
  }, [snapshot, selectedId]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<VaultSnapshot>('vault://reloaded', (event) => {
      setSnapshot(event.payload);
      syncGraphData(selectedId);
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [selectedId, syncGraphData]);

  useEffect(() => {
    if (!snapshot || !searchQuery.trim()) {
      setSearchHits([]);
      return;
    }
    const timer = setTimeout(() => {
      api
        .searchNodes(searchQuery, 12)
        .then(setSearchHits)
        .catch(() => setSearchHits([]));
    }, 100);
    return () => clearTimeout(timer);
  }, [searchQuery, snapshot]);

  const handleBrowseFolder = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Select or Create NEXUS Vault Folder',
    });
    if (typeof selected === 'string') {
      await handleOpenVault(selected);
    }
  }, [handleOpenVault]);

  const layout = useMemo(() => {
    if (!snapshot) return null;
    return computeMindMapLayout(
      snapshot.nodes,
      snapshot.viewState,
      graphSnapshot?.edges ?? [],
      layoutMode,
    );
  }, [snapshot, graphSnapshot, layoutMode]);

  const selectedNode = useMemo(() => {
    if (!snapshot || !selectedId) return null;
    return snapshot.nodes.find((n) => n.id === selectedId) ?? null;
  }, [snapshot, selectedId]);

  const linkModalSource = useMemo(() => {
    if (!snapshot || !linkModalSourceId) return null;
    return snapshot.nodes.find((n) => n.id === linkModalSourceId) ?? null;
  }, [snapshot, linkModalSourceId]);

  const refreshFromBackend = useCallback(
    async (focusId?: string) => {
      const fresh = await api.reloadVault();
      setSnapshot(fresh);
      const nextFocus = focusId ?? selectedId ?? fresh.rootId;
      if (focusId) setSelectedId(focusId);
      await syncGraphData(nextFocus);
    },
    [selectedId, syncGraphData],
  );

  // Listen for native macOS menu bar events (`Cmd+1..6`, `Cmd+O`, Validate, Export).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<string>('menu://action', async (event) => {
      switch (event.payload) {
        case 'file_open_vault':
          await handleBrowseFolder();
          break;
        case 'file_validate_vault': {
          const rep = await api.validateVault();
          await refreshFromBackend();
          setNotice(
            `Vault validated: ${rep.totalNodes} nodes, ${rep.totalEdges} edges, ${rep.orphanCount} orphans, ${rep.danglingRelations.length} dangling.`,
          );
          break;
        }
        case 'file_export_vault': {
          const exported = await api.exportVaultJson();
          setNotice(`Exported portable JSON backup to ${exported}`);
          break;
        }
        case 'view_mindmap':
          setViewMode('mindmap');
          break;
        case 'view_graph':
          setViewMode('graph');
          break;
        case 'view_timeline':
          setViewMode('timeline');
          break;
        case 'view_canvas':
          setViewMode('canvas');
          break;
        case 'view_dashboard':
          setViewMode('dashboard');
          break;
        case 'view_ai_mcp':
          setViewMode('ai_mcp');
          break;
      }
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [handleBrowseFolder, refreshFromBackend]);

  const handleCreateChild = async (parentId: string) => {
    if (!snapshot) return;
    const created = await api.createNode({
      parentId,
      title: 'New Topic',
    });
    setUndoStack((prev) => [...prev, { kind: 'create', createdId: created.id, parentId }]);
    setRedoStack([]);
    await refreshFromBackend(created.id);
    setEditingId(created.id);
  };

  const handleCreateSibling = async (nodeId: string) => {
    if (!snapshot || !layout) return;
    const parentId = layout.parentMap.get(nodeId) ?? snapshot.rootId;
    const created = await api.createNode({
      parentId,
      insertAfterId: nodeId,
      title: 'New Topic',
    });
    setUndoStack((prev) => [...prev, { kind: 'create', createdId: created.id, parentId }]);
    setRedoStack([]);
    await refreshFromBackend(created.id);
    setEditingId(created.id);
  };

  const handleCommitEdit = async (id: string, nextTitle: string) => {
    setEditingId(null);
    if (!snapshot) return;
    const existing = snapshot.nodes.find((n) => n.id === id);
    const trimmed = nextTitle.trim();
    if (!existing || !trimmed || trimmed === existing.title) return;

    const before = {
      title: existing.title,
      body: existing.body,
      status: existing.status,
      tags: existing.tags,
    };
    const after = { ...before, title: trimmed };

    await api.updateNode({
      id,
      title: trimmed,
      expectedHash: existing.contentHash,
    });
    setUndoStack((prev) => [...prev, { kind: 'update', nodeId: id, before, after }]);
    setRedoStack([]);
    await refreshFromBackend(id);
  };

  const handleInspectorSave = async (
    id: string,
    updates: {
      title: string;
      body: string;
      status: string;
      nodeType: string;
      priority: string;
      lifeArea: string;
      tags: string[];
      temporal?: TemporalMeta | null;
      unlockRule?: UnlockRule | null;
      properties?: Record<string, unknown>;
    },
  ) => {
    if (!snapshot) return;
    const existing = snapshot.nodes.find((n) => n.id === id);
    if (!existing) return;

    const before = {
      title: existing.title,
      body: existing.body,
      status: existing.status,
      tags: existing.tags,
    };

    try {
      await api.updateNode({
        id,
        title: updates.title,
        body: updates.body,
        status: updates.status,
        nodeType: updates.nodeType,
        priority: updates.priority,
        lifeArea: updates.lifeArea,
        tags: updates.tags,
        temporal: updates.temporal,
        unlockRule: updates.unlockRule,
        properties: updates.properties,
        expectedHash: existing.contentHash,
      });
      setUndoStack((prev) => [
        ...prev,
        { kind: 'update', nodeId: id, before, after: updates },
      ]);
      setRedoStack([]);
      await refreshFromBackend(id);
    } catch (err) {
      setError(String(err));
    }
  };

  const handleForkHypothetical = async (sourceNodeId: string, branchId: string) => {
    try {
      const forked = await api.forkHypotheticalNode({
        sourceNodeId,
        branchId,
      });
      await refreshFromBackend(forked.id);
    } catch (err) {
      setError(String(err));
    }
  };

  const handleAddRelation = async (targetId: string, relType: string, note?: string) => {
    if (!linkModalSourceId) return;
    await api.addRelation({
      sourceId: linkModalSourceId,
      targetId,
      relType,
      required: true,
      note,
    });
    await refreshFromBackend(linkModalSourceId);
  };

  const handleRemoveRelation = async (
    sourceId: string,
    targetId: string,
    relType: string,
  ) => {
    await api.removeRelation({ sourceId, targetId, relType });
    await refreshFromBackend(selectedId ?? sourceId);
  };

  const handleDeleteNode = async (id: string) => {
    if (!snapshot || !layout || id === snapshot.rootId) return;
    const parentId = layout.parentMap.get(id) ?? snapshot.rootId;
    const deleted = await api.deleteSubtree(id);
    if (deleted.length > 0) {
      setUndoStack((prev) => [
        ...prev,
        { kind: 'delete', parentId, deletedNodes: deleted },
      ]);
      setRedoStack([]);
    }
    await refreshFromBackend(parentId);
  };

  const handleToggleCollapse = async (id: string) => {
    if (!snapshot) return;
    const exists = snapshot.viewState.collapsedIds.includes(id);
    const nextCollapsed = exists
      ? snapshot.viewState.collapsedIds.filter((c) => c !== id)
      : [...snapshot.viewState.collapsedIds, id];
    const nextView: MindMapViewState = {
      ...snapshot.viewState,
      collapsedIds: nextCollapsed,
    };
    setSnapshot({ ...snapshot, viewState: nextView });
    await api.saveViewState(nextView);
  };

  const handleViewportChange = async (zoom: number, panX: number, panY: number) => {
    if (!snapshot) return;
    const nextView: MindMapViewState = {
      ...snapshot.viewState,
      zoom,
      panX,
      panY,
    };
    setSnapshot({ ...snapshot, viewState: nextView });
    await api.saveViewState(nextView);
  };

  const handleUndo = async () => {
    if (!snapshot || undoStack.length === 0) return;
    const entry = undoStack[undoStack.length - 1];
    setUndoStack((prev) => prev.slice(0, -1));

    if (entry.kind === 'create') {
      const deleted = await api.deleteSubtree(entry.createdId);
      setRedoStack((prev) => [
        ...prev,
        { kind: 'delete', parentId: entry.parentId, deletedNodes: deleted },
      ]);
      await refreshFromBackend(entry.parentId);
    } else if (entry.kind === 'delete') {
      await api.restoreNodes(entry.deletedNodes, entry.parentId);
      const restoredRoot = entry.deletedNodes[entry.deletedNodes.length - 1]?.id;
      setRedoStack((prev) => [
        ...prev,
        {
          kind: 'create',
          createdId: restoredRoot ?? entry.parentId,
          parentId: entry.parentId,
        },
      ]);
      await refreshFromBackend(restoredRoot);
    } else if (entry.kind === 'update') {
      await api.updateNode({
        id: entry.nodeId,
        title: entry.before.title,
        body: entry.before.body,
        status: entry.before.status,
        tags: entry.before.tags,
      });
      setRedoStack((prev) => [...prev, entry]);
      await refreshFromBackend(entry.nodeId);
    }
  };

  const handleRedo = async () => {
    if (!snapshot || redoStack.length === 0) return;
    const entry = redoStack[redoStack.length - 1];
    setRedoStack((prev) => prev.slice(0, -1));

    if (entry.kind === 'delete') {
      await api.restoreNodes(entry.deletedNodes, entry.parentId);
      const topId = entry.deletedNodes[entry.deletedNodes.length - 1]?.id;
      setUndoStack((prev) => [
        ...prev,
        { kind: 'create', createdId: topId ?? entry.parentId, parentId: entry.parentId },
      ]);
      await refreshFromBackend(topId);
    } else if (entry.kind === 'create') {
      const deleted = await api.deleteSubtree(entry.createdId);
      setUndoStack((prev) => [
        ...prev,
        { kind: 'delete', parentId: entry.parentId, deletedNodes: deleted },
      ]);
      await refreshFromBackend(entry.parentId);
    } else if (entry.kind === 'update') {
      await api.updateNode({
        id: entry.nodeId,
        title: entry.after.title,
        body: entry.after.body,
        status: entry.after.status,
        tags: entry.after.tags,
      });
      setUndoStack((prev) => [...prev, entry]);
      await refreshFromBackend(entry.nodeId);
    }
  };

  if (!snapshot || !layout) {
    return (
      <VaultWelcome
        suggestedPath={suggestedPath}
        recentVaults={recentVaults}
        loading={loading}
        error={error}
        onOpenPath={handleOpenVault}
        onBrowseFolder={handleBrowseFolder}
      />
    );
  }

  return (
    <div className="flex h-full w-full flex-col bg-slate-950 text-slate-100">
      <header className="flex h-12 shrink-0 items-center justify-between border-b border-slate-800/90 bg-slate-900/90 px-4 backdrop-blur-md">
        <div className="flex items-center gap-3">
          <span className="text-sm font-semibold tracking-tight text-slate-100">
            NEXUS <span className="text-amber-400">·</span> {snapshot.vaultName}
          </span>

          {/* Synchronized View Switcher */}
          <div className="flex items-center rounded-lg border border-slate-800 bg-slate-950 p-0.5 text-xs">
            <button
              type="button"
              onClick={() => setViewMode('mindmap')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'mindmap'
                  ? 'bg-amber-500/20 text-amber-300'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <GitFork className="h-3.5 w-3.5" />
              Mind Map
            </button>
            <button
              type="button"
              onClick={() => setViewMode('graph')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'graph'
                  ? 'bg-sky-500/20 text-sky-300'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <Network className="h-3.5 w-3.5" />
              Graph
            </button>
            <button
              type="button"
              onClick={() => setViewMode('timeline')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'timeline'
                  ? 'bg-cyan-500/20 text-cyan-300'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <Clock className="h-3.5 w-3.5" />
              Timeline
            </button>
            <button
              type="button"
              onClick={() => setViewMode('canvas')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'canvas'
                  ? 'bg-amber-500/20 text-amber-200'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <PenTool className="h-3.5 w-3.5" />
              Canvas
            </button>
            <button
              type="button"
              onClick={() => setViewMode('dashboard')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'dashboard'
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <LayoutDashboard className="h-3.5 w-3.5" />
              Dashboard
            </button>
            <button
              type="button"
              onClick={() => setViewMode('ai_mcp')}
              className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition ${
                viewMode === 'ai_mcp'
                  ? 'bg-violet-500/20 text-violet-300'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              AI &amp; MCP
            </button>
          </div>

          <button
            type="button"
            onClick={handleBrowseFolder}
            className="flex items-center gap-1 rounded-md px-2 py-1 text-xs text-slate-400 hover:bg-slate-800 hover:text-slate-200"
            title="Switch Vault"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            Switch
          </button>
        </div>

        {/* FTS5 Search Bar */}
        <div className="relative w-64">
          <Search className="pointer-events-none absolute top-2 left-2.5 h-3.5 w-3.5 text-slate-500" />
          <input
            ref={searchInputRef}
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                setSearchQuery('');
                (e.target as HTMLInputElement).blur();
              } else if (e.key === 'Enter' && searchHits.length > 0) {
                setSelectedId(searchHits[0].id);
                setSearchQuery('');
              }
            }}
            placeholder="Search nodes (⌘K)…"
            className="w-full rounded-lg border border-slate-700/80 bg-slate-950 py-1 pr-3 pl-8 text-xs text-slate-200 outline-none focus:border-amber-400"
          />
          {searchHits.length > 0 && (
            <div className="absolute top-9 right-0 left-0 z-50 rounded-xl border border-slate-700 bg-slate-900 p-1 shadow-2xl">
              {searchHits.map((hit) => (
                <button
                  key={hit.id}
                  type="button"
                  onClick={() => {
                    setSelectedId(hit.id);
                    setSearchQuery('');
                  }}
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs hover:bg-slate-800"
                >
                  <span className="truncate text-slate-200">{hit.title}</span>
                  <span className="ml-2 shrink-0 text-[10px] text-slate-500">
                    {hit.nodeType}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => handleCreateChild(selectedId ?? snapshot.rootId)}
            className="flex items-center gap-1 rounded-lg bg-amber-500/15 px-2.5 py-1 text-xs font-medium text-amber-300 ring-1 ring-amber-400/30 hover:bg-amber-500/25"
            title="Add Child Topic (Tab)"
          >
            <Plus className="h-3.5 w-3.5" /> Child
          </button>
          <button
            type="button"
            onClick={() => setLinkModalSourceId(selectedId ?? snapshot.rootId)}
            className="flex items-center gap-1 rounded-lg bg-sky-500/15 px-2.5 py-1 text-xs font-medium text-sky-300 ring-1 ring-sky-400/30 hover:bg-sky-500/25"
            title="Link Existing Node (L)"
          >
            <Link2 className="h-3.5 w-3.5" /> Link
          </button>

          {viewMode === 'mindmap' && (
            <>
              <button
                type="button"
                onClick={() =>
                  setLayoutMode((m) => (m === 'balanced' ? 'fishbone' : 'balanced'))
                }
                className={`flex items-center gap-1 rounded-lg px-2 py-1 text-xs transition ${
                  layoutMode === 'fishbone'
                    ? 'bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/40'
                    : 'text-slate-400 hover:bg-slate-800'
                }`}
                title="Toggle Ishikawa Fishbone Layout"
              >
                <Fish className="h-3.5 w-3.5" />
                {layoutMode === 'fishbone' ? 'Fishbone' : 'Tree'}
              </button>
              <button
                type="button"
                onClick={() => setShowCrossLinks((v) => !v)}
                className={`rounded-lg p-1.5 transition ${
                  showCrossLinks
                    ? 'bg-slate-800 text-sky-300'
                    : 'text-slate-400 hover:bg-slate-800'
                }`}
                title="Toggle Cross-Links Overlay"
              >
                <Spline className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                disabled={undoStack.length === 0}
                onClick={handleUndo}
                className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200 disabled:opacity-30"
                title="Undo (⌘Z)"
              >
                <RotateCcw className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                disabled={redoStack.length === 0}
                onClick={handleRedo}
                className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200 disabled:opacity-30"
                title="Redo (⌘⇧Z)"
              >
                <RotateCw className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() =>
                  handleViewportChange(
                    Math.max(0.35, snapshot.viewState.zoom / 1.15),
                    snapshot.viewState.panX,
                    snapshot.viewState.panY,
                  )
                }
                className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
                title="Zoom Out (⌘-)"
              >
                <ZoomOut className="h-3.5 w-3.5" />
              </button>
              <span className="w-10 text-center text-[11px] text-slate-400">
                {Math.round(snapshot.viewState.zoom * 100)}%
              </span>
              <button
                type="button"
                onClick={() =>
                  handleViewportChange(
                    Math.min(2.4, snapshot.viewState.zoom * 1.15),
                    snapshot.viewState.panX,
                    snapshot.viewState.panY,
                  )
                }
                className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
                title="Zoom In (⌘+)"
              >
                <ZoomIn className="h-3.5 w-3.5" />
              </button>
            </>
          )}

          <button
            type="button"
            onClick={() => setInspectorOpen((v) => !v)}
            className={`ml-1 rounded-lg p-1.5 transition ${
              inspectorOpen
                ? 'bg-slate-800 text-amber-400'
                : 'text-slate-400 hover:bg-slate-800 hover:text-slate-200'
            }`}
            title="Toggle Inspector"
          >
            <PanelRight className="h-4 w-4" />
          </button>
        </div>
      </header>

      {notice && (
        <div className="flex items-center justify-between border-b border-emerald-500/30 bg-emerald-950/60 px-4 py-1.5 text-xs text-emerald-200">
          <span>{notice}</span>
          <button type="button" onClick={() => setNotice(null)} className="underline">
            Dismiss
          </button>
        </div>
      )}

      {error && (
        <div className="flex items-center justify-between border-b border-rose-500/40 bg-rose-950/70 px-4 py-1.5 text-xs text-rose-200">
          <span>{error}</span>
          <button type="button" onClick={() => setError(null)} className="underline">
            Dismiss
          </button>
        </div>
      )}

      <main className="flex min-h-0 flex-1">
        {viewMode === 'ai_mcp' ? (
          <AiMcpView
            vaultPath={snapshot.vaultPath}
            selectedNode={selectedNode}
            lifeAreas={(dashboardSnapshot?.lifeAreas ?? []).map((la) => la.area)}
            onRefresh={refreshFromBackend}
          />
        ) : viewMode === 'canvas' ? (
          <CanvasView
            vaultPath={snapshot.vaultPath}
            allNodes={snapshot.nodes}
            graphEdges={graphSnapshot?.edges ?? []}
            selectedId={selectedId}
            onSelectNode={(id) => setSelectedId(id)}
          />
        ) : viewMode === 'dashboard' && dashboardSnapshot ? (
          <DashboardView
            dashboard={dashboardSnapshot}
            selectedId={selectedId}
            onSelect={(id) => setSelectedId(id)}
            onJumpToMindMap={(id) => {
              setSelectedId(id);
              setViewMode('mindmap');
            }}
            onRefresh={refreshFromBackend}
          />
        ) : viewMode === 'timeline' && timelineSnapshot ? (
          <TimelineView
            timeline={timelineSnapshot}
            selectedId={selectedId}
            onSelect={(id) => setSelectedId(id)}
            onRefresh={refreshFromBackend}
          />
        ) : viewMode === 'graph' && graphSnapshot ? (
          <KnowledgeGraphView
            graph={graphSnapshot}
            selectedId={selectedId}
            onSelect={(id) => setSelectedId(id)}
            onJumpToMindMap={(id) => {
              setSelectedId(id);
              setViewMode('mindmap');
            }}
          />
        ) : (
          <MindMapCanvas
            layout={layout}
            rootId={snapshot.rootId}
            selectedId={selectedId}
            editingId={editingId}
            showCrossLinks={showCrossLinks}
            zoom={snapshot.viewState.zoom}
            panX={snapshot.viewState.panX}
            panY={snapshot.viewState.panY}
            onSelect={(id) => setSelectedId(id)}
            onStartEdit={(id) => setEditingId(id)}
            onCommitEdit={handleCommitEdit}
            onCancelEdit={() => setEditingId(null)}
            onCreateChild={handleCreateChild}
            onCreateSibling={handleCreateSibling}
            onDeleteNode={handleDeleteNode}
            onToggleCollapse={handleToggleCollapse}
            onOpenLinkModal={(id) => setLinkModalSourceId(id)}
            onViewportChange={handleViewportChange}
            onUndo={handleUndo}
            onRedo={handleRedo}
            onFocusSearch={() => searchInputRef.current?.focus()}
          />
        )}

        {inspectorOpen && (
          <NodeInspector
            node={selectedNode}
            allNodes={snapshot.nodes}
            analysis={nodeAnalysis}
            branches={timelineSnapshot?.branches ?? []}
            nodeTypes={dashboardSnapshot?.nodeTypes ?? []}
            lifeAreas={(dashboardSnapshot?.lifeAreas ?? []).map((la) => la.area)}
            onSave={handleInspectorSave}
            onForkHypothetical={handleForkHypothetical}
            onSelectNode={(id) => setSelectedId(id)}
            onOpenLinkModal={(id) => setLinkModalSourceId(id)}
            onRemoveRelation={handleRemoveRelation}
            onClose={() => setInspectorOpen(false)}
          />
        )}
      </main>

      {linkModalSource && (
        <LinkNodeModal
          sourceNode={linkModalSource}
          allNodes={snapshot.nodes}
          onLink={handleAddRelation}
          onClose={() => setLinkModalSourceId(null)}
        />
      )}
    </div>
  );
}

export default App;
