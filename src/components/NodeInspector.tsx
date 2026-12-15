import React, { useEffect, useMemo, useState } from 'react';
import {
  ArrowRight,
  Clock,
  Compass,
  FileCode2,
  GitBranch,
  Link2,
  Lock,
  Plus,
  Sparkles,
  Tag,
  Trash2,
  AlertTriangle,
  X,
} from 'lucide-react';
import * as api from '../api/tauri';
import type {
  LifeAreaDefinition,
  NodeGraphAnalysis,
  NodeSummary,
  NodeTypeDefinition,
  TemporalKind,
  TemporalMeta,
  TimelineBranch,
  UnlockOperator,
  UnlockRule,
} from '../types/nexus';

interface NodeInspectorProps {
  node: NodeSummary | null;
  allNodes: NodeSummary[];
  analysis: NodeGraphAnalysis | null;
  branches: TimelineBranch[];
  nodeTypes: NodeTypeDefinition[];
  lifeAreas: LifeAreaDefinition[];
  onSave: (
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
  ) => Promise<void>;
  onForkHypothetical: (sourceNodeId: string, branchId: string) => Promise<void>;
  onSelectNode: (id: string) => void;
  onOpenLinkModal: (sourceId: string) => void;
  onRemoveRelation: (sourceId: string, targetId: string, relType: string) => Promise<void>;
  onClose: () => void;
}

export const NodeInspector: React.FC<NodeInspectorProps> = ({
  node,
  allNodes,
  analysis,
  branches,
  nodeTypes,
  lifeAreas,
  onSave,
  onForkHypothetical,
  onSelectNode,
  onOpenLinkModal,
  onRemoveRelation,
  onClose,
}) => {
  const [title, setTitle] = useState('');
  const [body, setBody] = useState('');
  const [status, setStatus] = useState('active');
  const [nodeType, setNodeType] = useState('topic');
  const [priority, setPriority] = useState('');
  const [lifeArea, setLifeArea] = useState('');
  const [unlockOperator, setUnlockOperator] = useState<UnlockOperator>('all');
  const [tagsInput, setTagsInput] = useState('');
  const [propPairs, setPropPairs] = useState<{ key: string; value: string }[]>([]);
  const [newPropKey, setNewPropKey] = useState('');
  const [newPropVal, setNewPropVal] = useState('');
  const [temporalEnabled, setTemporalEnabled] = useState(false);
  const [temporalKind, setTemporalKind] = useState<TemporalKind>('planned');
  const [branchId, setBranchId] = useState('main');
  const [startAt, setStartAt] = useState('');
  const [dueAt, setDueAt] = useState('');
  const [forkTargetBranch, setForkTargetBranch] = useState('');
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [similarNodes, setSimilarNodes] = useState<NodeSummary[]>([]);

  const nodeTitleMap = useMemo(
    () => new Map(allNodes.map((n) => [n.id, n.title])),
    [allNodes],
  );

  const hypotheticalBranches = useMemo(
    () => branches.filter((b) => b.isHypothetical),
    [branches],
  );

  useEffect(() => {
    if (!node) return;
    setTitle(node.title);
    setBody(node.body);
    setStatus(node.status);
    setNodeType(node.nodeType || 'topic');
    setPriority(node.priority || '');
    setLifeArea(node.lifeArea || '');
    setUnlockOperator(node.unlockRule?.operator ?? 'all');
    setTagsInput(node.tags.join(', '));
    setPropPairs(
      Object.entries(node.properties ?? {}).map(([key, val]) => ({
        key,
        value: typeof val === 'string' ? val : JSON.stringify(val),
      })),
    );
    if (node.temporal) {
      setTemporalEnabled(true);
      setTemporalKind(node.temporal.kind);
      setBranchId(node.temporal.branch_id || 'main');
      setStartAt((node.temporal.start_at ?? '').slice(0, 10));
      setDueAt((node.temporal.due_at ?? '').slice(0, 10));
    } else {
      setTemporalEnabled(false);
      setTemporalKind('planned');
      setBranchId('main');
      setStartAt('');
      setDueAt('');
    }
    setDirty(false);
    setSimilarNodes([]);
  }, [node?.id, node?.contentHash]);

  useEffect(() => {
    if (hypotheticalBranches.length > 0 && !forkTargetBranch) {
      setForkTargetBranch(hypotheticalBranches[0].id);
    }
  }, [hypotheticalBranches, forkTargetBranch]);

  // Live duplicate-prevention check when user edits a node title.
  useEffect(() => {
    if (!node || !dirty || !title.trim()) {
      setSimilarNodes([]);
      return;
    }
    const timer = setTimeout(() => {
      api
        .findSimilarNodes(title, node.id)
        .then(setSimilarNodes)
        .catch(() => setSimilarNodes([]));
    }, 150);
    return () => clearTimeout(timer);
  }, [title, dirty, node?.id]);

  if (!node) {
    return (
      <aside className="flex h-full w-80 shrink-0 flex-col items-center justify-center border-l border-slate-800/90 bg-slate-900/80 p-6 text-center text-xs text-slate-500">
        Select a node to inspect its canonical Markdown file, Back-to-Root paths, and backlinks.
      </aside>
    );
  }

  const handleSave = async () => {
    setSaving(true);
    try {
      const parsedTags = tagsInput
        .split(',')
        .map((t) => t.trim())
        .filter(Boolean);
      const temporalPayload: TemporalMeta | undefined = temporalEnabled
        ? {
            kind: temporalKind,
            branch_id: branchId || 'main',
            start_at: startAt.trim() || null,
            due_at: dueAt.trim() || null,
            ai_generated: node.temporal?.ai_generated ?? false,
          }
        : undefined;
      const propertiesObj: Record<string, unknown> = {};
      for (const pair of propPairs) {
        const k = pair.key.trim();
        if (!k) continue;
        const rawV = pair.value.trim();
        if (rawV === 'true') propertiesObj[k] = true;
        else if (rawV === 'false') propertiesObj[k] = false;
        else if (rawV !== '' && !Number.isNaN(Number(rawV))) propertiesObj[k] = Number(rawV);
        else propertiesObj[k] = rawV;
      }
      await onSave(node.id, {
        title,
        body,
        status,
        nodeType,
        priority,
        lifeArea,
        tags: parsedTags,
        temporal: temporalPayload,
        unlockRule: nodeType === 'bounty' ? { operator: unlockOperator } : undefined,
        properties: propertiesObj,
      });
      setDirty(false);
    } finally {
      setSaving(false);
    }
  };

  const isLockedHistory =
    node.temporal?.kind === 'historical_fact' || node.temporal?.kind === 'outcome';

  return (
    <aside className="flex h-full w-96 shrink-0 flex-col border-l border-slate-800/90 bg-slate-900/95 backdrop-blur-md">
      <div className="flex items-center justify-between border-b border-slate-800 px-4 py-3">
        <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
          <FileCode2 className="h-4 w-4 text-amber-400" />
          Node &amp; Graph Inspector
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
          title="Hide Inspector"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="flex-1 space-y-4 overflow-y-auto p-4 text-xs">
        {/* Back to Root Paths */}
        {analysis && (
          <div className="space-y-1.5 rounded-xl border border-amber-500/20 bg-amber-500/5 p-3">
            <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-amber-300">
              <span className="flex items-center gap-1.5">
                <Compass className="h-3.5 w-3.5" /> Back to Root
              </span>
              {analysis.parentIds.length > 1 && (
                <span className="rounded bg-cyan-500/20 px-1.5 py-0.5 text-[10px] text-cyan-300">
                  Shared ×{analysis.parentIds.length}
                </span>
              )}
            </div>

            {analysis.isOrphan ? (
              <div className="text-[11px] text-rose-300">
                Orphan node — no path back to Root yet.
              </div>
            ) : analysis.pathsToRoot.length === 0 ? (
              <div className="text-[11px] text-slate-400">
                Connected via reference link (no direct structural path to Root).
              </div>
            ) : (
              <div className="space-y-1">
                {analysis.pathsToRoot.map((path, idx) => (
                  <div key={idx} className="flex flex-wrap items-center gap-1 text-[11px]">
                    {path.map((pid, pIdx) => (
                      <React.Fragment key={`${pid}-${pIdx}`}>
                        {pIdx > 0 && <ArrowRight className="h-2.5 w-2.5 text-slate-500" />}
                        <button
                          type="button"
                          onClick={() => onSelectNode(pid)}
                          className={`rounded px-1.5 py-0.5 transition ${
                            pid === node.id
                              ? 'bg-amber-500/20 font-semibold text-amber-200'
                              : 'bg-slate-900/90 text-slate-300 hover:bg-slate-800 hover:text-amber-300'
                          }`}
                        >
                          {nodeTitleMap.get(pid) ?? pid}
                        </button>
                      </React.Fragment>
                    ))}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        <div>
          <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
            Title
          </label>
          <input
            type="text"
            value={title}
            onChange={(e) => {
              setTitle(e.target.value);
              setDirty(true);
            }}
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm font-medium text-slate-100 outline-none focus:border-amber-400"
          />
          {similarNodes.length > 0 && (
            <div className="mt-1.5 rounded-lg border border-amber-500/35 bg-amber-950/40 p-2 text-[11px] text-amber-200">
              <div className="mb-1 flex items-center gap-1 font-medium">
                <AlertTriangle className="h-3 w-3 text-amber-400" />
                Similar existing node(s) — consider linking instead of duplicating:
              </div>
              <div className="flex flex-wrap gap-1">
                {similarNodes.map((sim) => (
                  <button
                    key={sim.id}
                    type="button"
                    onClick={() => onSelectNode(sim.id)}
                    className="rounded bg-slate-900 px-1.5 py-0.5 text-sky-300 hover:bg-slate-800"
                  >
                    {sim.title}
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>

        <div className="grid grid-cols-2 gap-2">
          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Type
            </label>
            <select
              value={nodeType}
              disabled={node.nodeType === 'root'}
              onChange={(e) => {
                setNodeType(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-amber-400 disabled:opacity-60"
            >
              {nodeTypes.map((nt) => (
                <option key={nt.id} value={nt.id}>
                  {nt.label}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Status
            </label>
            <select
              value={status}
              onChange={(e) => {
                setStatus(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-amber-400"
            >
              <option value="active">active</option>
              <option value="planned">planned</option>
              <option value="blocked">blocked</option>
              <option value="completed">completed</option>
              <option value="unlocked">unlocked</option>
              <option value="archived">archived</option>
            </select>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2">
          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Life Area
            </label>
            <select
              value={lifeArea}
              onChange={(e) => {
                setLifeArea(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-amber-400"
            >
              <option value="">Unassigned</option>
              {lifeAreas.map((la) => (
                <option key={la.id} value={la.id}>
                  {la.label}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Priority
            </label>
            <select
              value={priority}
              onChange={(e) => {
                setPriority(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-amber-400"
            >
              <option value="">None</option>
              <option value="low">low</option>
              <option value="medium">medium</option>
              <option value="high">high</option>
              <option value="critical">critical</option>
            </select>
          </div>
        </div>

        {nodeType === 'bounty' && (
          <div className="rounded-lg border border-pink-500/30 bg-pink-950/20 p-2.5">
            <label className="mb-1 block text-[11px] font-semibold uppercase tracking-wider text-pink-300">
              Bounty Unlock Rule
            </label>
            <select
              value={unlockOperator}
              onChange={(e) => {
                setUnlockOperator(e.target.value as UnlockOperator);
                setDirty(true);
              }}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-pink-400"
            >
              <option value="all">ALL mandatory prerequisites (AND)</option>
              <option value="any">ANY prerequisite satisfied (OR)</option>
            </select>
          </div>
        )}

        <div>
          <label className="mb-1 flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-slate-400">
            <Tag className="h-3 w-3" /> Tags (comma-separated)
          </label>
          <input
            type="text"
            value={tagsInput}
            onChange={(e) => {
              setTagsInput(e.target.value);
              setDirty(true);
            }}
            placeholder="focus, milestone, learning"
            className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-slate-200 outline-none focus:border-amber-400"
          />
        </div>

        <div>
          <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
            Markdown Body (supports [[Wiki Links]])
          </label>
          <textarea
            rows={6}
            value={body}
            onChange={(e) => {
              setBody(e.target.value);
              setDirty(true);
            }}
            placeholder="Write Markdown notes or [[Node Title]] cross-links…"
            className="w-full resize-y rounded-lg border border-slate-700 bg-slate-950 p-3 font-mono text-xs leading-relaxed text-slate-200 outline-none focus:border-amber-400"
          />
        </div>

        {/* Temporal State & Scenario Forking */}
        <div className="space-y-2 rounded-xl border border-slate-800/90 bg-slate-950/60 p-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-300">
              <Clock className="h-3.5 w-3.5 text-amber-400" />
              Temporal State
              {isLockedHistory && (
                <span title="Immutable historical record">
                  <Lock className="h-3 w-3 text-amber-400" />
                </span>
              )}
            </span>
            <label className="flex items-center gap-1.5 text-[11px] text-slate-400">
              <input
                type="checkbox"
                checked={temporalEnabled}
                disabled={isLockedHistory}
                onChange={(e) => {
                  setTemporalEnabled(e.target.checked);
                  setDirty(true);
                }}
              />
              On Timeline
            </label>
          </div>

          {temporalEnabled && (
            <div className="space-y-2">
              <div className="grid grid-cols-2 gap-2">
                <select
                  value={temporalKind}
                  disabled={isLockedHistory}
                  onChange={(e) => {
                    setTemporalKind(e.target.value as TemporalKind);
                    setDirty(true);
                  }}
                  className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none disabled:opacity-60"
                >
                  <option value="historical_fact">historical_fact</option>
                  <option value="outcome">outcome</option>
                  <option value="current_state">current_state</option>
                  <option value="scheduled">scheduled</option>
                  <option value="planned">planned</option>
                  <option value="hypothetical">hypothetical</option>
                  <option value="prediction">prediction</option>
                </select>
                <select
                  value={branchId}
                  disabled={isLockedHistory}
                  onChange={(e) => {
                    setBranchId(e.target.value);
                    setDirty(true);
                  }}
                  className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none disabled:opacity-60"
                >
                  {branches.map((b) => (
                    <option key={b.id} value={b.id}>
                      {b.name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <input
                  type="date"
                  value={startAt}
                  onChange={(e) => {
                    setStartAt(e.target.value);
                    setDirty(true);
                  }}
                  className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none"
                />
                <input
                  type="date"
                  value={dueAt}
                  onChange={(e) => {
                    setDueAt(e.target.value);
                    setDirty(true);
                  }}
                  className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none"
                />
              </div>
            </div>
          )}

          {hypotheticalBranches.length > 0 && (
            <div className="flex items-center gap-1.5 pt-1">
              <select
                value={forkTargetBranch}
                onChange={(e) => setForkTargetBranch(e.target.value)}
                className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-300 outline-none"
              >
                {hypotheticalBranches.map((b) => (
                  <option key={b.id} value={b.id}>
                    {b.name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                onClick={() => forkTargetBranch && onForkHypothetical(node.id, forkTargetBranch)}
                className="flex items-center gap-1 rounded-lg bg-cyan-500/20 px-2 py-1 text-[11px] text-cyan-200 hover:bg-cyan-500/30"
              >
                <Sparkles className="h-3 w-3" /> Fork Alt
              </button>
            </div>
          )}
        </div>

        {/* Outgoing Typed Relationships */}
        <div className="space-y-2 rounded-xl border border-slate-800/90 bg-slate-950/60 p-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-300">
              <GitBranch className="h-3.5 w-3.5 text-sky-400" />
              Outgoing Links ({analysis?.outgoing.length ?? 0})
            </span>
            <button
              type="button"
              onClick={() => onOpenLinkModal(node.id)}
              className="flex items-center gap-1 rounded bg-sky-500/15 px-2 py-0.5 text-[11px] font-medium text-sky-300 hover:bg-sky-500/25"
            >
              <Plus className="h-3 w-3" /> Link
            </button>
          </div>
          {analysis && analysis.outgoing.length > 0 ? (
            <div className="space-y-1">
              {analysis.outgoing.map((edge, idx) => (
                <div
                  key={`${edge.targetId}-${edge.relType}-${idx}`}
                  className="flex items-center justify-between rounded-lg bg-slate-900/90 px-2 py-1"
                >
                  <button
                    type="button"
                    onClick={() => onSelectNode(edge.targetId)}
                    className="flex min-w-0 flex-1 items-center gap-1.5 text-left hover:text-amber-300"
                  >
                    <span className="shrink-0 rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-sky-300">
                      {edge.relType}
                    </span>
                    <span className="truncate text-slate-200">
                      {nodeTitleMap.get(edge.targetId) ?? edge.targetId}
                    </span>
                  </button>
                  {edge.origin === 'frontmatter' && (
                    <button
                      type="button"
                      onClick={() =>
                        onRemoveRelation(edge.sourceId, edge.targetId, edge.relType)
                      }
                      className="ml-1 rounded p-0.5 text-slate-500 hover:text-rose-400"
                      title="Remove relationship"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  )}
                </div>
              ))}
            </div>
          ) : (
            <div className="text-[11px] text-slate-500">No outgoing links.</div>
          )}
        </div>

        {/* Incoming Backlinks */}
        <div className="space-y-2 rounded-xl border border-slate-800/90 bg-slate-950/60 p-3">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-300">
            <Link2 className="h-3.5 w-3.5 text-violet-400" />
            Backlinks ({analysis?.backlinks.length ?? 0})
          </div>
          {analysis && analysis.backlinks.length > 0 ? (
            <div className="space-y-1">
              {analysis.backlinks.map((edge, idx) => (
                <button
                  key={`${edge.sourceId}-${edge.relType}-${idx}`}
                  type="button"
                  onClick={() => onSelectNode(edge.sourceId)}
                  className="flex w-full items-center justify-between rounded-lg bg-slate-900/90 px-2 py-1 text-left hover:bg-slate-800"
                >
                  <span className="truncate text-slate-200">
                    {nodeTitleMap.get(edge.sourceId) ?? edge.sourceId}
                  </span>
                  <span className="ml-2 shrink-0 rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-violet-300">
                    {edge.origin === 'wiki_link' ? '[[wiki]]' : edge.relType}
                  </span>
                </button>
              ))}
            </div>
          ) : (
            <div className="text-[11px] text-slate-500">No incoming backlinks.</div>
          )}
        </div>

        {/* Prerequisites & Downstream Effects */}
        {analysis &&
          (analysis.prerequisiteIds.length > 0 || analysis.downstreamIds.length > 0) && (
            <div className="space-y-2 rounded-xl border border-slate-800/90 bg-slate-950/60 p-3 text-[11px]">
              {analysis.prerequisiteIds.length > 0 && (
                <div>
                  <div className="mb-1 font-medium text-amber-300">
                    Prerequisites ({analysis.prerequisiteIds.length})
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {analysis.prerequisiteIds.map((pid) => (
                      <button
                        key={pid}
                        type="button"
                        onClick={() => onSelectNode(pid)}
                        className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-300 hover:text-amber-300"
                      >
                        {nodeTitleMap.get(pid) ?? pid}
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {analysis.downstreamIds.length > 0 && (
                <div>
                  <div className="mb-1 font-medium text-emerald-300">
                    Downstream Effects ({analysis.downstreamIds.length})
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {analysis.downstreamIds.map((did) => (
                      <button
                        key={did}
                        type="button"
                        onClick={() => onSelectNode(did)}
                        className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-300 hover:text-emerald-300"
                      >
                        {nodeTitleMap.get(did) ?? did}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}

            <div className="space-y-2 rounded-xl border border-slate-800/90 bg-slate-950/60 p-3">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-300">
                Custom Properties
              </div>
              {propPairs.map((pair, idx) => (
                <div key={idx} className="flex items-center gap-1.5">
                  <input
                    type="text"
                    value={pair.key}
                    onChange={(e) => {
                      const next = [...propPairs];
                      next[idx] = { ...next[idx], key: e.target.value };
                      setPropPairs(next);
                      setDirty(true);
                    }}
                    className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px] text-slate-300"
                  />
                  <input
                    type="text"
                    value={pair.value}
                    onChange={(e) => {
                      const next = [...propPairs];
                      next[idx] = { ...next[idx], value: e.target.value };
                      setPropPairs(next);
                      setDirty(true);
                    }}
                    className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-200"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      setPropPairs(propPairs.filter((_, i) => i !== idx));
                      setDirty(true);
                    }}
                    className="text-slate-500 hover:text-rose-400"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              ))}
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  value={newPropKey}
                  onChange={(e) => setNewPropKey(e.target.value)}
                  placeholder="key"
                  className="w-24 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-[11px] text-slate-300"
                />
                <input
                  type="text"
                  value={newPropVal}
                  onChange={(e) => setNewPropVal(e.target.value)}
                  placeholder="value"
                  className="flex-1 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-200"
                />
                <button
                  type="button"
                  onClick={() => {
                    if (!newPropKey.trim()) return;
                    setPropPairs([
                      ...propPairs,
                      { key: newPropKey.trim(), value: newPropVal },
                    ]);
                    setNewPropKey('');
                    setNewPropVal('');
                    setDirty(true);
                  }}
                  className="rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
                >
                  +
                </button>
              </div>
            </div>

        <div className="space-y-1 rounded-lg border border-slate-800/80 bg-slate-950/60 p-2.5 text-[10px] text-slate-500">
          <div className="truncate font-mono" title={node.id}>
            ID: {node.id}
          </div>
          <div className="truncate font-mono" title={node.relativePath}>
            File: {node.relativePath}
          </div>
        </div>
      </div>

      <div className="flex items-center justify-between border-t border-slate-800 px-4 py-3">
        <span className="text-[11px] text-slate-400">
          {dirty ? 'Unsaved changes' : 'Synced to Markdown'}
        </span>
        <button
          type="button"
          disabled={!dirty || saving}
          onClick={handleSave}
          className="rounded-lg bg-amber-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-amber-400 disabled:opacity-40"
        >
          {saving ? 'Saving…' : 'Save Markdown'}
        </button>
      </div>
    </aside>
  );
};
