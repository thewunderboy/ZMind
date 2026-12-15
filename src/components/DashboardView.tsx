import React, { useState } from 'react';
import {
  AlertTriangle,
  Award,
  CheckCircle2,
  Circle,
  Compass,
  Flag,
  Layers,
  Lock,
  Plus,
  Rocket,
  ShieldAlert,
  Sparkles,
  Target,
  Zap,
} from 'lucide-react';
import * as api from '../api/tauri';
import type { BountyTrace, DashboardSnapshot } from '../types/nexus';

interface DashboardViewProps {
  dashboard: DashboardSnapshot;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onJumpToMindMap: (id: string) => void;
  onRefresh: (focusId?: string) => Promise<void>;
}

export const DashboardView: React.FC<DashboardViewProps> = ({
  dashboard,
  selectedId,
  onSelect,
  onJumpToMindMap,
  onRefresh,
}) => {
  const [selectedAreaId, setSelectedAreaId] = useState<string | null>(null);
  const [tracedBounty, setTracedBounty] = useState<BountyTrace | null>(null);
  const [customTypeLabel, setCustomTypeLabel] = useState('');
  const [customTypeColor, setCustomTypeColor] = useState('#22d3ee');
  const [customAreaLabel, setCustomAreaLabel] = useState('');
  const [busy, setBusy] = useState(false);

  const areaLabels = new Map(dashboard.lifeAreas.map((s) => [s.area.id, s.area.label]));

  const matchesArea = (lifeArea?: string | null) =>
    !selectedAreaId || lifeArea === selectedAreaId;

  const handleAddCustomType = async (e: React.FormEvent) => {
    e.preventDefault();
    const label = customTypeLabel.trim();
    if (!label) return;
    setBusy(true);
    try {
      await api.registerNodeType({
        id: label.toLowerCase().replace(/[^a-z0-9]+/g, '_'),
        label,
        color: customTypeColor,
        description: 'User-defined domain concept',
        isCustom: true,
      });
      setCustomTypeLabel('');
      await onRefresh(selectedId ?? undefined);
    } finally {
      setBusy(false);
    }
  };

  const handleAddLifeArea = async (e: React.FormEvent) => {
    e.preventDefault();
    const label = customAreaLabel.trim();
    if (!label) return;
    setBusy(true);
    try {
      await api.registerLifeArea({
        id: label.toLowerCase().replace(/[^a-z0-9]+/g, '_'),
        label,
        color: '#38bdf8',
        description: 'Custom life area',
      });
      setCustomAreaLabel('');
      await onRefresh(selectedId ?? undefined);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="nexus-grid-bg flex-1 overflow-y-auto p-5 text-xs">
      <div className="mx-auto max-w-6xl space-y-5">
        {/* Header Row */}
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-800/90 bg-slate-900/90 px-5 py-4 backdrop-blur-md">
          <div>
            <div className="flex items-center gap-2 text-base font-semibold text-slate-100">
              <Rocket className="h-5 w-5 text-amber-400" />
              Mission Control Dashboard
            </div>
            <p className="mt-0.5 text-xs text-slate-400">
              Live projection from canonical Markdown nodes &amp; dependencies — filter by Life Area or trace any Bounty.
            </p>
          </div>
          {selectedAreaId && (
            <button
              type="button"
              onClick={() => setSelectedAreaId(null)}
              className="rounded-lg border border-amber-400/40 bg-amber-500/15 px-3 py-1.5 text-xs text-amber-200 hover:bg-amber-500/25"
            >
              Clear Filter: {areaLabels.get(selectedAreaId) ?? selectedAreaId} ×
            </button>
          )}
        </div>

        {/* Life Areas Grid */}
        <section>
          <div className="mb-2.5 flex items-center justify-between">
            <h2 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-300">
              <Layers className="h-4 w-4 text-sky-400" />
              Life Areas ({dashboard.lifeAreas.length})
            </h2>
            <form onSubmit={handleAddLifeArea} className="flex items-center gap-1.5">
              <input
                type="text"
                value={customAreaLabel}
                onChange={(e) => setCustomAreaLabel(e.target.value)}
                placeholder="New Life Area…"
                className="w-36 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none focus:border-sky-400"
              />
              <button
                type="submit"
                disabled={busy || !customAreaLabel.trim()}
                className="flex items-center gap-1 rounded-lg bg-slate-800 px-2.5 py-1 text-slate-200 hover:bg-slate-700 disabled:opacity-40"
              >
                <Plus className="h-3 w-3" /> Area
              </button>
            </form>
          </div>

          <div className="grid grid-cols-3 gap-3">
            {dashboard.lifeAreas.map(({ area, totalNodes, activeGoals, completedNodes, bountyCount }) => {
              const active = selectedAreaId === area.id;
              return (
                <button
                  key={area.id}
                  type="button"
                  onClick={() => setSelectedAreaId(active ? null : area.id)}
                  className={`rounded-xl border p-3 text-left transition ${
                    active
                      ? 'border-amber-400 bg-amber-500/10'
                      : 'border-slate-800 bg-slate-900/85 hover:border-slate-700'
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <span className="font-semibold text-slate-100">{area.label}</span>
                    <span
                      className="h-2.5 w-2.5 rounded-full"
                      style={{ backgroundColor: area.color }}
                    />
                  </div>
                  <div className="mt-2 flex flex-wrap gap-2 text-[11px] text-slate-400">
                    <span>{totalNodes} nodes</span>
                    <span>· {activeGoals} active goals</span>
                    <span>· {completedNodes} done</span>
                    {bountyCount > 0 && <span className="text-pink-300">· {bountyCount} Bounties</span>}
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        {/* Bounties & Prerequisite Tracer */}
        <section className="rounded-2xl border border-pink-500/25 bg-slate-900/90 p-4">
          <div className="mb-3 flex items-center justify-between">
            <h2 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-pink-300">
              <Award className="h-4 w-4 text-pink-400" />
              Bounties &amp; Prerequisite Chains ({dashboard.bounties.filter((b) => matchesArea(b.bounty.lifeArea)).length})
            </h2>
            <span className="text-[11px] text-slate-400">
              Supports mandatory (AND/OR) and optional prerequisites across life areas
            </span>
          </div>

          {dashboard.bounties.filter((b) => matchesArea(b.bounty.lifeArea)).length === 0 ? (
            <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-slate-500">
              No Bounties yet. Set any node&apos;s Type to <code className="text-pink-300">bounty</code> in the Inspector and link prerequisites with <code className="text-sky-300">depends_on</code>.
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              {dashboard.bounties
                .filter((b) => matchesArea(b.bounty.lifeArea))
                .map((trace) => (
                  <div
                    key={trace.bounty.id}
                    className={`rounded-xl border p-3.5 ${
                      trace.isEligible
                        ? 'border-emerald-500/45 bg-emerald-950/20'
                        : 'border-slate-800 bg-slate-950/70'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <button
                        type="button"
                        onClick={() => onSelect(trace.bounty.id)}
                        className="text-left text-sm font-semibold text-slate-100 hover:text-amber-300"
                      >
                        {trace.bounty.title}
                      </button>
                      <span
                        className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          trace.isEligible
                            ? 'bg-emerald-500/20 text-emerald-300'
                            : 'bg-slate-800 text-slate-300'
                        }`}
                      >
                        {trace.isEligible ? 'ELIGIBLE' : 'LOCKED'}
                      </span>
                    </div>

                    <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
                      <div
                        className={`h-full transition-all ${
                          trace.isEligible ? 'bg-emerald-400' : 'bg-pink-400'
                        }`}
                        style={{ width: `${Math.round(trace.progressPercent)}%` }}
                      />
                    </div>

                    <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400">
                      <span>
                        Rule: <strong className="text-slate-200">{trace.operator.toUpperCase()}</strong> ·{' '}
                        {trace.mandatorySatisfied}/{trace.mandatoryTotal} mandatory ·{' '}
                        {trace.optionalSatisfied}/{trace.optionalTotal} optional
                      </span>
                      <button
                        type="button"
                        onClick={() => setTracedBounty(trace)}
                        className="text-pink-300 hover:underline"
                      >
                        Trace Chain →
                      </button>
                    </div>

                    {trace.relatedLifeAreas.length > 0 && (
                      <div className="mt-2 flex flex-wrap gap-1">
                        {trace.relatedLifeAreas.map((la) => (
                          <span
                            key={la}
                            className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-sky-300"
                          >
                            {areaLabels.get(la) ?? la}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                ))}
            </div>
          )}

          {tracedBounty && (
            <div className="mt-3 rounded-xl border border-pink-400/35 bg-slate-950/90 p-3.5">
              <div className="mb-2 flex items-center justify-between">
                <div className="flex items-center gap-2 font-semibold text-pink-200">
                  <Compass className="h-4 w-4 text-pink-400" />
                  Dependency Trace for {tracedBounty.bounty.title}
                </div>
                <button
                  type="button"
                  onClick={() => setTracedBounty(null)}
                  className="text-slate-400 hover:text-slate-200"
                >
                  Close
                </button>
              </div>
              {tracedBounty.prerequisites.length === 0 ? (
                <div className="text-slate-500">No prerequisite edges attached yet.</div>
              ) : (
                <div className="space-y-1">
                  {tracedBounty.prerequisites.map((p) => (
                    <div
                      key={`${p.nodeId}-${p.depth}`}
                      className="flex items-center justify-between rounded-lg bg-slate-900 px-3 py-1.5"
                    >
                      <button
                        type="button"
                        onClick={() => onSelect(p.nodeId)}
                        className="flex items-center gap-2 text-left hover:text-amber-300"
                      >
                        {p.isSatisfied ? (
                          <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
                        ) : p.required ? (
                          <Lock className="h-3.5 w-3.5 text-rose-400" />
                        ) : (
                          <Circle className="h-3.5 w-3.5 text-slate-500" />
                        )}
                        <span className="font-mono text-[10px] text-slate-500">
                          L{p.depth}
                        </span>
                        <span className="font-medium text-slate-200">{p.title}</span>
                      </button>
                      <div className="flex items-center gap-2 text-[10px]">
                        {p.lifeArea && (
                          <span className="rounded bg-slate-800 px-1.5 py-0.5 text-sky-300">
                            {areaLabels.get(p.lifeArea) ?? p.lifeArea}
                          </span>
                        )}
                        <span
                          className={`rounded px-1.5 py-0.5 ${
                            p.required
                              ? 'bg-amber-500/15 text-amber-300'
                              : 'bg-slate-800 text-slate-400'
                          }`}
                        >
                          {p.required ? 'mandatory' : 'optional'}
                        </span>
                        <span className="font-mono text-slate-400">{p.status}</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </section>

        {/* Two-Column Core Telemetry */}
        <div className="grid grid-cols-2 gap-4">
          {/* Goal Progress & Visions/Missions */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-emerald-300">
              <Target className="h-4 w-4 text-emerald-400" />
              Missions &amp; Goal Progress
            </h2>
            {dashboard.goalProgress.filter((g) => matchesArea(g.node.lifeArea)).length === 0 ? (
              <div className="text-slate-500">No goals, missions, or projects yet.</div>
            ) : (
              <div className="space-y-2.5">
                {dashboard.goalProgress
                  .filter((g) => matchesArea(g.node.lifeArea))
                  .map((g) => (
                    <div
                      key={g.node.id}
                      className="rounded-xl border border-slate-800 bg-slate-950/70 p-3"
                    >
                      <div className="flex items-center justify-between">
                        <button
                          type="button"
                          onClick={() => onSelect(g.node.id)}
                          className="font-medium text-slate-100 hover:text-amber-300"
                        >
                          {g.node.title}
                        </button>
                        <span className="text-[11px] text-slate-400">
                          {g.completedChildren}/{g.totalChildren} ({Math.round(g.progressPercent)}%)
                        </span>
                      </div>
                      <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
                        <div
                          className="h-full bg-emerald-400"
                          style={{ width: `${Math.round(g.progressPercent)}%` }}
                        />
                      </div>
                    </div>
                  ))}
              </div>
            )}
          </section>

          {/* Blocked Dependencies & Unresolved Problems */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-rose-300">
              <ShieldAlert className="h-4 w-4 text-rose-400" />
              Blocked Dependencies &amp; Hardships
            </h2>
            {dashboard.blockedItems.filter((b) => matchesArea(b.node.lifeArea)).length === 0 &&
            dashboard.unresolvedProblems.filter((p) => matchesArea(p.lifeArea)).length === 0 ? (
              <div className="text-slate-500">Zero blocked items or unresolved hardships.</div>
            ) : (
              <div className="space-y-2">
                {dashboard.blockedItems
                  .filter((b) => matchesArea(b.node.lifeArea))
                  .map((b) => (
                    <div
                      key={b.node.id}
                      className="rounded-xl border border-rose-500/30 bg-rose-950/20 p-2.5"
                    >
                      <button
                        type="button"
                        onClick={() => onSelect(b.node.id)}
                        className="font-medium text-rose-200 hover:underline"
                      >
                        {b.node.title}
                      </button>
                      {b.blockedByTitles.length > 0 && (
                        <div className="mt-1 text-[11px] text-slate-400">
                          Blocked by: {b.blockedByTitles.join(', ')}
                        </div>
                      )}
                    </div>
                  ))}
                {dashboard.unresolvedProblems
                  .filter((p) => matchesArea(p.lifeArea))
                  .map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => onSelect(p.id)}
                      className="flex w-full items-center justify-between rounded-xl border border-amber-500/30 bg-amber-950/20 px-3 py-2 text-left hover:border-amber-400"
                    >
                      <span className="flex items-center gap-1.5 text-amber-200">
                        <AlertTriangle className="h-3.5 w-3.5 text-amber-400" />
                        {p.title}
                      </span>
                      <span className="font-mono text-[10px] text-slate-400">{p.nodeType}</span>
                    </button>
                  ))}
              </div>
            )}
          </section>

          {/* Upcoming Milestones & Next Actions */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-sky-300">
              <Flag className="h-4 w-4 text-sky-400" />
              Upcoming Milestones &amp; Next Actions
            </h2>
            <div className="space-y-1.5">
              {dashboard.upcomingMilestones
                .filter((m) => matchesArea(m.lifeArea))
                .slice(0, 6)
                .map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => onSelect(m.id)}
                    className="flex w-full items-center justify-between rounded-lg bg-slate-950/70 px-3 py-2 text-left hover:bg-slate-800"
                  >
                    <span className="text-slate-200">{m.title}</span>
                    <span className="font-mono text-[10px] text-sky-300">
                      {m.temporal?.due_at?.slice(0, 10) ?? 'unscheduled'}
                    </span>
                  </button>
                ))}
              {dashboard.nextActions
                .filter((a) => matchesArea(a.lifeArea))
                .slice(0, 6)
                .map((a) => (
                  <button
                    key={a.id}
                    type="button"
                    onClick={() => onSelect(a.id)}
                    className="flex w-full items-center justify-between rounded-lg bg-slate-950/50 px-3 py-1.5 text-left hover:bg-slate-800"
                  >
                    <span className="flex items-center gap-1.5 text-slate-300">
                      <Zap className="h-3 w-3 text-amber-400" />
                      {a.title}
                    </span>
                    <span className="text-[10px] text-slate-500">{a.nodeType}</span>
                  </button>
                ))}
            </div>
          </section>

          {/* Custom Type Registry & Recently Modified */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-violet-300">
              <Sparkles className="h-4 w-4 text-violet-400" />
              Type Registry &amp; Recent Knowledge
            </h2>
            <form onSubmit={handleAddCustomType} className="flex items-center gap-1.5">
              <input
                type="text"
                value={customTypeLabel}
                onChange={(e) => setCustomTypeLabel(e.target.value)}
                placeholder="Define custom node type…"
                className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none focus:border-violet-400"
              />
              <input
                type="color"
                value={customTypeColor}
                onChange={(e) => setCustomTypeColor(e.target.value)}
                className="h-7 w-9 cursor-pointer rounded border border-slate-700 bg-slate-950"
              />
              <button
                type="submit"
                disabled={busy || !customTypeLabel.trim()}
                className="rounded-lg bg-violet-500/20 px-3 py-1.5 font-medium text-violet-200 ring-1 ring-violet-400/40 hover:bg-violet-500/30 disabled:opacity-40"
              >
                + Type
              </button>
            </form>

            <div className="flex flex-wrap gap-1.5">
              {dashboard.nodeTypes.map((nt) => (
                <span
                  key={nt.id}
                  className="inline-flex items-center gap-1 rounded-full border border-slate-800 bg-slate-950 px-2 py-0.5 text-[10px] text-slate-300"
                >
                  <span
                    className="h-2 w-2 rounded-full"
                    style={{ backgroundColor: nt.color }}
                  />
                  {nt.label}
                </span>
              ))}
            </div>

            <div className="space-y-1 pt-1">
              <div className="text-[11px] font-medium text-slate-400">Recently Modified</div>
              {dashboard.recentlyModified
                .filter((n) => matchesArea(n.lifeArea))
                .slice(0, 5)
                .map((n) => (
                  <div
                    key={n.id}
                    className="flex items-center justify-between rounded-lg bg-slate-950/60 px-2.5 py-1.5"
                  >
                    <button
                      type="button"
                      onClick={() => onSelect(n.id)}
                      className="truncate text-slate-200 hover:text-amber-300"
                    >
                      {n.title}
                    </button>
                    <button
                      type="button"
                      onClick={() => onJumpToMindMap(n.id)}
                      className="ml-2 shrink-0 text-[10px] text-amber-400 hover:underline"
                    >
                      Map →
                    </button>
                  </div>
                ))}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
};
