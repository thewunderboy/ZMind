import React, { useMemo, useState } from 'react';
import {
  Bookmark,
  CheckCircle2,
  GitBranch,
  History,
  Lock,
  Plus,
  RotateCcw,
  Shield,
  Sparkles,
} from 'lucide-react';
import * as api from '../api/tauri';
import type {
  BranchComparison,
  CheckpointComparison,
  NodeSummary,
  TemporalKind,
  TimelineSnapshot,
} from '../types/nexus';

export type TimeScale = 'year' | 'quarter' | 'month' | 'week' | 'day';

interface TimelineViewProps {
  timeline: TimelineSnapshot;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onRefresh: (focusId?: string) => Promise<void>;
}

const SCALE_PX_PER_DAY: Record<TimeScale, number> = {
  year: 1.4,
  quarter: 3.6,
  month: 9,
  week: 28,
  day: 96,
};

const KIND_STYLES: Record<
  TemporalKind,
  { badge: string; border: string; label: string; locked?: boolean }
> = {
  historical_fact: {
    badge: 'bg-amber-500/20 text-amber-200 border-amber-400/50',
    border: '#f59e0b',
    label: 'Historical Fact',
    locked: true,
  },
  outcome: {
    badge: 'bg-emerald-500/20 text-emerald-200 border-emerald-400/50',
    border: '#10b981',
    label: 'Outcome',
    locked: true,
  },
  current_state: {
    badge: 'bg-amber-400/20 text-amber-300 border-amber-300/60',
    border: '#fbbf24',
    label: 'Current',
  },
  scheduled: {
    badge: 'bg-sky-500/20 text-sky-200 border-sky-400/50',
    border: '#38bdf8',
    label: 'Scheduled',
  },
  planned: {
    badge: 'bg-slate-700/60 text-slate-200 border-slate-500/60',
    border: '#94a3b8',
    label: 'Planned',
  },
  hypothetical: {
    badge: 'bg-cyan-500/20 text-cyan-200 border-cyan-400/60',
    border: '#22d3ee',
    label: 'Hypothetical',
  },
  prediction: {
    badge: 'bg-violet-500/20 text-violet-200 border-violet-400/60',
    border: '#a78bfa',
    label: 'Prediction',
  },
};

function parseItemTimeMs(node: NodeSummary): number {
  const raw =
    node.temporal?.start_at || node.temporal?.due_at || node.createdAt;
  const parsed = Date.parse(raw);
  return Number.isNaN(parsed) ? Date.now() : parsed;
}

function formatShortDate(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10);
}

export const TimelineView: React.FC<TimelineViewProps> = ({
  timeline,
  selectedId,
  onSelect,
  onRefresh,
}) => {
  const [scale, setScale] = useState<TimeScale>('month');
  const [newBranchName, setNewBranchName] = useState('');
  const [newCheckpointLabel, setNewCheckpointLabel] = useState('');
  const [newEventTitle, setNewEventTitle] = useState('');
  const [newEventDate, setNewEventDate] = useState(() =>
    new Date().toISOString().slice(0, 10),
  );
  const [newEventKind, setNewEventKind] = useState<TemporalKind>('planned');
  const [newEventBranch, setNewEventBranch] = useState('main');

  const [branchCmp, setBranchCmp] = useState<BranchComparison | null>(null);
  const [cpCmp, setCpCmp] = useState<CheckpointComparison | null>(null);
  const [busy, setBusy] = useState(false);

  const pxPerDay = SCALE_PX_PER_DAY[scale];

  const { minMs, maxMs, ticks, itemCoords, laneRows } = useMemo(() => {
    const times = [
      ...timeline.items.map(parseItemTimeMs),
      ...timeline.checkpoints.map((c) => Date.parse(c.createdAt) || Date.now()),
      Date.now(),
    ];
    const min = Math.min(...times) - 14 * 86_400_000;
    const max = Math.max(...times) + 45 * 86_400_000;

    const rows = timeline.branches.map((branch, idx) => ({
      branch,
      y: 90 + idx * 124,
    }));
    const rowByBranch = new Map(rows.map((r) => [r.branch.id, r.y]));

    const coords = new Map<string, { x: number; y: number }>();
    for (const item of timeline.items) {
      const ms = parseItemTimeMs(item);
      const x = 140 + ((ms - min) / 86_400_000) * pxPerDay;
      const bId = item.temporal?.branch_id || 'main';
      const y = rowByBranch.get(bId) ?? 90;
      coords.set(item.id, { x, y });
    }

    const tickStepDays =
      scale === 'year'
        ? 90
        : scale === 'quarter'
          ? 30
          : scale === 'month'
            ? 14
            : scale === 'week'
              ? 7
              : 1;
    const totalDays = Math.ceil((max - min) / 86_400_000);
    const tickList: { x: number; label: string }[] = [];
    for (let d = 0; d <= totalDays; d += tickStepDays) {
      const tMs = min + d * 86_400_000;
      tickList.push({
        x: 140 + d * pxPerDay,
        label: formatShortDate(tMs),
      });
    }

    return {
      minMs: min,
      maxMs: max,
      ticks: tickList,
      itemCoords: coords,
      laneRows: rows,
    };
  }, [timeline, pxPerDay, scale]);

  const canvasWidth = Math.max(
    1100,
    180 + ((maxMs - minMs) / 86_400_000) * pxPerDay,
  );
  const canvasHeight = Math.max(360, 140 + laneRows.length * 124);

  const handleCreateEvent = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newEventTitle.trim()) return;
    setBusy(true);
    try {
      const created = await api.createNode({
        parentId: timeline.rootId,
        title: newEventTitle.trim(),
        nodeType: newEventKind === 'historical_fact' ? 'event' : 'milestone',
        temporal: {
          kind: newEventKind,
          branch_id: newEventBranch,
          start_at: newEventDate,
          due_at: newEventDate,
          ai_generated: false,
        },
      });
      setNewEventTitle('');
      await onRefresh(created.id);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateBranch = async () => {
    if (!newBranchName.trim()) return;
    setBusy(true);
    try {
      const branch = await api.createTimelineBranch({
        name: newBranchName.trim(),
        parentBranchId: 'main',
        forkNodeId: selectedId ?? undefined,
      });
      setNewBranchName('');
      setNewEventBranch(branch.id);
      await onRefresh(selectedId ?? undefined);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateCheckpoint = async () => {
    if (!newCheckpointLabel.trim()) return;
    setBusy(true);
    try {
      await api.createResetCheckpoint({
        label: newCheckpointLabel.trim(),
        branchId: 'main',
      });
      setNewCheckpointLabel('');
      await onRefresh(selectedId ?? undefined);
    } finally {
      setBusy(false);
    }
  };

  const handleCompareBranch = async (branchId: string) => {
    setCpCmp(null);
    const res = await api.compareTimelineBranches('main', branchId);
    setBranchCmp(res);
  };

  const handleCompareCheckpoint = async (checkpointId: string) => {
    setBranchCmp(null);
    const res = await api.compareResetCheckpoint(checkpointId);
    setCpCmp(res);
  };

  const handleRestoreCheckpoint = async (
    checkpointId: string,
    createFallbackBranch: boolean,
  ) => {
    setBusy(true);
    try {
      await api.restoreResetCheckpoint({
        checkpointId,
        createFallbackBranch,
      });
      await onRefresh(selectedId ?? undefined);
      await handleCompareCheckpoint(checkpointId);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full flex-1 flex-col overflow-hidden bg-slate-950">
      {/* Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-slate-900/90 px-4 py-2 text-xs">
        <div className="flex items-center gap-1.5">
          <span className="mr-1 font-medium text-slate-400">Scale:</span>
          {(['year', 'quarter', 'month', 'week', 'day'] as TimeScale[]).map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => setScale(s)}
              className={`rounded-md px-2 py-1 capitalize transition ${
                scale === s
                  ? 'bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/40'
                  : 'text-slate-400 hover:bg-slate-800'
              }`}
            >
              {s}
            </button>
          ))}
        </div>

        {/* Quick Temporal Item Creator */}
        <form onSubmit={handleCreateEvent} className="flex flex-wrap items-center gap-1.5">
          <input
            type="text"
            value={newEventTitle}
            onChange={(e) => setNewEventTitle(e.target.value)}
            placeholder="New event / milestone…"
            className="w-40 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none focus:border-amber-400"
          />
          <input
            type="date"
            value={newEventDate}
            onChange={(e) => setNewEventDate(e.target.value)}
            className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none"
          />
          <select
            value={newEventKind}
            onChange={(e) => setNewEventKind(e.target.value as TemporalKind)}
            className="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none"
          >
            <option value="historical_fact">Historical Fact</option>
            <option value="outcome">Completed Outcome</option>
            <option value="current_state">Current State</option>
            <option value="scheduled">Scheduled</option>
            <option value="planned">Planned</option>
            <option value="hypothetical">Hypothetical</option>
            <option value="prediction">Prediction</option>
          </select>
          <select
            value={newEventBranch}
            onChange={(e) => setNewEventBranch(e.target.value)}
            className="max-w-36 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 outline-none"
          >
            {timeline.branches.map((b) => (
              <option key={b.id} value={b.id}>
                {b.name}
              </option>
            ))}
          </select>
          <button
            type="submit"
            disabled={busy || !newEventTitle.trim()}
            className="flex items-center gap-1 rounded-lg bg-amber-500 px-2.5 py-1 font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" /> Add
          </button>
        </form>

        {/* Branch & Reset Line Actions */}
        <div className="flex items-center gap-1.5">
          <input
            type="text"
            value={newBranchName}
            onChange={(e) => setNewBranchName(e.target.value)}
            placeholder="Hypothetical branch…"
            className="w-36 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none focus:border-cyan-400"
          />
          <button
            type="button"
            disabled={busy || !newBranchName.trim()}
            onClick={handleCreateBranch}
            className="flex items-center gap-1 rounded-lg bg-cyan-500/20 px-2.5 py-1 text-cyan-200 ring-1 ring-cyan-400/40 hover:bg-cyan-500/30 disabled:opacity-40"
          >
            <GitBranch className="h-3.5 w-3.5" /> Branch
          </button>

          <input
            type="text"
            value={newCheckpointLabel}
            onChange={(e) => setNewCheckpointLabel(e.target.value)}
            placeholder="Reset Line label…"
            className="w-32 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none focus:border-amber-400"
          />
          <button
            type="button"
            disabled={busy || !newCheckpointLabel.trim()}
            onClick={handleCreateCheckpoint}
            className="flex items-center gap-1 rounded-lg bg-amber-500/20 px-2.5 py-1 text-amber-200 ring-1 ring-amber-400/40 hover:bg-amber-500/30 disabled:opacity-40"
          >
            <Bookmark className="h-3.5 w-3.5" /> Reset Line
          </button>
        </div>
      </div>

      {/* Main Scrollable Temporal Loom Canvas */}
      <div className="nexus-grid-bg relative flex-1 overflow-auto">
        <div style={{ width: canvasWidth, height: canvasHeight }} className="relative">
          {/* Date Ticks */}
          {ticks.map((tick, idx) => (
            <div
              key={idx}
              style={{ left: tick.x }}
              className="pointer-events-none absolute top-0 bottom-0 border-l border-slate-800/70"
            >
              <span className="ml-1.5 inline-block pt-2 font-mono text-[10px] text-slate-500">
                {tick.label}
              </span>
            </div>
          ))}

          {/* Branch Spines & Diverging Bezier Connectors */}
          <svg
            width={canvasWidth}
            height={canvasHeight}
            className="pointer-events-none absolute inset-0"
          >
            {laneRows.map(({ branch, y }) => {
              const color = branch.isHypothetical ? '#22d3ee' : '#f59e0b';
              return (
                <g key={branch.id}>
                  <line
                    x1={140}
                    y1={y}
                    x2={canvasWidth - 40}
                    y2={y}
                    stroke={color}
                    strokeWidth={branch.isHypothetical ? 2 : 3}
                    strokeOpacity={branch.isHypothetical ? 0.55 : 0.8}
                    strokeDasharray={branch.isHypothetical ? '6 4' : undefined}
                  />
                  {branch.isHypothetical && branch.forkNodeId && itemCoords.has(branch.forkNodeId) && (
                    <path
                      d={`M ${itemCoords.get(branch.forkNodeId)!.x} ${itemCoords.get(branch.forkNodeId)!.y} C ${itemCoords.get(branch.forkNodeId)!.x + 40} ${itemCoords.get(branch.forkNodeId)!.y}, ${itemCoords.get(branch.forkNodeId)!.x + 40} ${y}, ${itemCoords.get(branch.forkNodeId)!.x + 90} ${y}`}
                      fill="none"
                      stroke="#22d3ee"
                      strokeWidth={2}
                      strokeOpacity={0.7}
                    />
                  )}
                </g>
              );
            })}

            {/* Dependency / Alternative Edges */}
            {timeline.edges.map((edge) => {
              if (
                !['depends_on', 'enables', 'blocks', 'alternative_to'].includes(
                  edge.relType,
                )
              ) {
                return null;
              }
              const a = itemCoords.get(edge.sourceId);
              const b = itemCoords.get(edge.targetId);
              if (!a || !b) return null;
              const mx = (a.x + b.x) / 2;
              const my = Math.min(a.y, b.y) - 36;
              return (
                <path
                  key={`${edge.sourceId}-${edge.relType}-${edge.targetId}`}
                  d={`M ${a.x} ${a.y} Q ${mx} ${my}, ${b.x} ${b.y}`}
                  fill="none"
                  stroke={edge.relType === 'alternative_to' ? '#a78bfa' : '#38bdf8'}
                  strokeWidth={1.5}
                  strokeDasharray="4 4"
                  strokeOpacity={0.65}
                />
              );
            })}
          </svg>

          {/* Branch Lane Labels & Compare Buttons */}
          {laneRows.map(({ branch, y }) => (
            <div
              key={branch.id}
              style={{ top: y - 24 }}
              className="absolute left-3 z-10 w-32 rounded-lg border border-slate-800 bg-slate-900/95 px-2.5 py-1.5 text-[11px] shadow-lg"
            >
              <div className="flex items-center gap-1 font-semibold text-slate-200">
                {branch.isHypothetical ? (
                  <Sparkles className="h-3 w-3 shrink-0 text-cyan-400" />
                ) : (
                  <History className="h-3 w-3 shrink-0 text-amber-400" />
                )}
                <span className="truncate" title={branch.name}>
                  {branch.name}
                </span>
              </div>
              {branch.isHypothetical && (
                <button
                  type="button"
                  onClick={() => handleCompareBranch(branch.id)}
                  className="mt-1 text-[10px] text-cyan-300 hover:underline"
                >
                  Compare vs Main →
                </button>
              )}
            </div>
          ))}

          {/* Reset Line Checkpoint Anchors */}
          {timeline.checkpoints.map((cp) => {
            const ms = Date.parse(cp.createdAt) || Date.now();
            const x = 140 + ((ms - minMs) / 86_400_000) * pxPerDay;
            return (
              <div
                key={cp.id}
                style={{ left: x }}
                className="absolute top-6 bottom-4 z-10 border-l-2 border-dashed border-amber-400/70"
              >
                <div className="-ml-3 flex items-center gap-1 rounded-lg border border-amber-400/50 bg-slate-950/95 px-2 py-1 text-[10px] text-amber-200 shadow-lg">
                  <Bookmark className="h-3 w-3 text-amber-400" />
                  <span className="font-semibold whitespace-nowrap">{cp.label}</span>
                  <button
                    type="button"
                    onClick={() => handleCompareCheckpoint(cp.id)}
                    className="ml-1 rounded bg-slate-800 px-1.5 py-0.5 text-[9px] text-sky-300 hover:bg-slate-700"
                    title="Compare Intended vs Actual"
                  >
                    Diff
                  </button>
                  <button
                    type="button"
                    onClick={() => handleRestoreCheckpoint(cp.id, true)}
                    className="rounded bg-cyan-500/20 px-1.5 py-0.5 text-[9px] text-cyan-200 hover:bg-cyan-500/30"
                    title="Fork Fallback Branch from Reset Line"
                  >
                    Fallback
                  </button>
                  <button
                    type="button"
                    onClick={() => handleRestoreCheckpoint(cp.id, false)}
                    className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[9px] text-amber-200 hover:bg-amber-500/30"
                    title="Restore Planned States (Preserves Historical Facts)"
                  >
                    <RotateCcw className="inline h-2.5 w-2.5" />
                  </button>
                </div>
              </div>
            );
          })}

          {/* Temporal Event / Milestone Nodes */}
          {timeline.items.map((item) => {
            const pos = itemCoords.get(item.id);
            if (!pos) return null;
            const kind: TemporalKind = item.temporal?.kind ?? 'planned';
            const style = KIND_STYLES[kind];
            const isSelected = item.id === selectedId;
            const dateLabel =
              item.temporal?.due_at ||
              item.temporal?.start_at ||
              item.createdAt.slice(0, 10);

            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelect(item.id)}
                style={{
                  left: pos.x - 68,
                  top: pos.y - 24,
                  borderColor: isSelected ? '#fbbf24' : style.border,
                }}
                className={`absolute z-20 w-36 rounded-xl border bg-slate-900/95 px-2.5 py-1.5 text-left shadow-xl transition hover:bg-slate-800 ${
                  isSelected ? 'ring-2 ring-amber-400/50' : ''
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <span
                    className={`rounded border px-1 py-0.2 text-[9px] font-medium ${style.badge}`}
                  >
                    {style.label}
                  </span>
                  {style.locked && (
                    <Lock
                      className="h-2.5 w-2.5 shrink-0 text-amber-400"
                      aria-label="Immutable Historical Fact"
                    />
                  )}
                </div>
                <div className="mt-1 truncate text-xs font-medium text-slate-100">
                  {item.title}
                </div>
                <div className="mt-0.5 flex items-center justify-between text-[10px] text-slate-400">
                  <span className="font-mono">{dateLabel.slice(0, 10)}</span>
                  <span>{item.status}</span>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Comparison Drawer (Actual vs Hypothetical OR Reset Line Intended vs Actual) */}
      {(branchCmp || cpCmp) && (
        <div className="max-h-56 shrink-0 overflow-y-auto border-t border-slate-800 bg-slate-900/95 px-5 py-3 text-xs">
          {branchCmp && (
            <div>
              <div className="mb-2 flex items-center justify-between">
                <div className="flex items-center gap-2 font-semibold text-cyan-300">
                  <Shield className="h-4 w-4 text-amber-400" />
                  Branch Comparison: Main vs. {branchCmp.compareBranchId}
                  <span className="rounded bg-amber-500/15 px-2 py-0.5 text-[10px] text-amber-200">
                    {branchCmp.immutableHistoryCount} Immutable Historical Fact(s) Protected
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => setBranchCmp(null)}
                  className="text-slate-400 hover:text-slate-200"
                >
                  Close
                </button>
              </div>
              <div className="grid grid-cols-3 gap-3">
                <div className="rounded-lg border border-slate-800 bg-slate-950/70 p-2.5">
                  <div className="mb-1 font-medium text-amber-300">
                    Actual / Main ({branchCmp.baseOnlyNodes.length})
                  </div>
                  {branchCmp.baseOnlyNodes.map((n) => (
                    <div key={n.id} className="truncate text-slate-300">
                      • {n.title} ({n.status})
                    </div>
                  ))}
                </div>
                <div className="rounded-lg border border-slate-800 bg-slate-950/70 p-2.5">
                  <div className="mb-1 font-medium text-cyan-300">
                    Hypothetical ({branchCmp.compareOnlyNodes.length})
                  </div>
                  {branchCmp.compareOnlyNodes.map((n) => (
                    <div key={n.id} className="truncate text-slate-300">
                      • {n.title} ({n.status})
                    </div>
                  ))}
                </div>
                <div className="rounded-lg border border-slate-800 bg-slate-950/70 p-2.5">
                  <div className="mb-1 font-medium text-violet-300">
                    Diverging Alternatives ({branchCmp.alternativePairs.length})
                  </div>
                  {branchCmp.alternativePairs.map((d) => (
                    <div key={d.nodeId} className="text-[11px] text-slate-300">
                      {d.baselineSummary} → <span className="text-cyan-300">{d.targetSummary}</span>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}

          {cpCmp && (
            <div>
              <div className="mb-2 flex items-center justify-between">
                <div className="flex items-center gap-2 font-semibold text-amber-300">
                  <Bookmark className="h-4 w-4" />
                  Reset Line Diff: {cpCmp.checkpointLabel} ({cpCmp.diffs.length} change(s),{' '}
                  {cpCmp.unchangedCount} unchanged)
                </div>
                <button
                  type="button"
                  onClick={() => setCpCmp(null)}
                  className="text-slate-400 hover:text-slate-200"
                >
                  Close
                </button>
              </div>
              {cpCmp.diffs.length === 0 ? (
                <div className="flex items-center gap-1.5 text-emerald-300">
                  <CheckCircle2 className="h-4 w-4" />
                  Current timeline matches this Reset Line checkpoint.
                </div>
              ) : (
                <div className="space-y-1">
                  {cpCmp.diffs.map((d) => (
                    <div
                      key={d.nodeId}
                      className="flex items-center justify-between rounded bg-slate-950/70 px-3 py-1.5"
                    >
                      <span className="font-medium text-slate-200">{d.title}</span>
                      <span className="font-mono text-[11px] text-slate-400">
                        {d.baselineSummary} → <span className="text-amber-300">{d.targetSummary}</span>
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
