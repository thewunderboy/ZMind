import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Compass, Layers, AlertCircle } from 'lucide-react';
import type { GraphEdge, GraphSnapshot, NodeSummary } from '../types/nexus';

interface KnowledgeGraphViewProps {
  graph: GraphSnapshot;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onJumpToMindMap: (id: string) => void;
}

interface SimNode {
  id: string;
  x: number;
  y: number;
  vx: number;
  vy: number;
}

const EDGE_COLORS: Record<string, string> = {
  parent_of: '#64748b',
  child_of: '#475569',
  depends_on: '#f59e0b',
  blocks: '#fb7185',
  enables: '#34d399',
  contributes_to: '#38bdf8',
  caused_by: '#f97316',
  resolves: '#2dd4bf',
  references: '#a78bfa',
  related_to: '#60a5fa',
};

function computeBoundedNeighborhood(
  centerId: string,
  edges: GraphEdge[],
  hops: number,
): Set<string> {
  const included = new Set<string>([centerId]);
  let frontier = [centerId];
  for (let d = 0; d < hops; d++) {
    const nextFrontier: string[] = [];
    for (const curr of frontier) {
      for (const e of edges) {
        if (e.sourceId === curr && !included.has(e.targetId)) {
          included.add(e.targetId);
          nextFrontier.push(e.targetId);
        } else if (e.targetId === curr && !included.has(e.sourceId)) {
          included.add(e.sourceId);
          nextFrontier.push(e.sourceId);
        }
      }
    }
    frontier = nextFrontier;
  }
  return included;
}

export const KnowledgeGraphView: React.FC<KnowledgeGraphViewProps> = ({
  graph,
  selectedId,
  onSelect,
  onJumpToMindMap,
}) => {
  const [scope, setScope] = useState<'global' | 'local'>('global');
  const [localDepth, setLocalDepth] = useState<1 | 2>(1);
  const [showOrphansOnly, setShowOrphansOnly] = useState(false);
  const [activeRelTypes, setActiveRelTypes] = useState<Set<string> | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [draggingCanvas, setDraggingCanvas] = useState<{
    sx: number;
    sy: number;
    px: number;
    py: number;
  } | null>(null);

  const [positions, setPositions] = useState<Map<string, { x: number; y: number }>>(
    new Map(),
  );
  const positionsRef = useRef<Map<string, { x: number; y: number }>>(new Map());

  const allRelTypes = useMemo(() => {
    const set = new Set<string>();
    for (const e of graph.edges) {
      if (e.relType !== 'child_of') set.add(e.relType);
    }
    return Array.from(set).sort();
  }, [graph.edges]);

  const sharedSet = useMemo(() => new Set(graph.sharedNodeIds), [graph.sharedNodeIds]);
  const orphanSet = useMemo(() => new Set(graph.orphanIds), [graph.orphanIds]);

  const { visibleNodes, visibleEdges } = useMemo(() => {
    const filteredEdges = graph.edges.filter((e) => {
      if (e.relType === 'child_of') return false;
      if (activeRelTypes && !activeRelTypes.has(e.relType)) return false;
      return true;
    });

    let nodes: NodeSummary[] = graph.nodes;
    if (showOrphansOnly) {
      nodes = nodes.filter((n) => orphanSet.has(n.id));
    } else if (scope === 'local' && selectedId) {
      const keep = computeBoundedNeighborhood(selectedId, filteredEdges, localDepth);
      nodes = nodes.filter((n) => keep.has(n.id));
    }

    const visibleIds = new Set(nodes.map((n) => n.id));
    const edges = filteredEdges.filter(
      (e) => visibleIds.has(e.sourceId) && visibleIds.has(e.targetId),
    );
    return { visibleNodes: nodes, visibleEdges: edges };
  }, [graph, scope, localDepth, selectedId, activeRelTypes, showOrphansOnly, orphanSet]);

  // Deterministic bounded force layout (settles in finite ticks; zero idle CPU).
  useEffect(() => {
    const count = visibleNodes.length;
    if (count === 0) {
      setPositions(new Map());
      return;
    }

    const simNodes: SimNode[] = visibleNodes.map((n, idx) => {
      const existing = positionsRef.current.get(n.id);
      if (existing) {
        return { id: n.id, x: existing.x, y: existing.y, vx: 0, vy: 0 };
      }
      if (n.id === graph.rootId) {
        return { id: n.id, x: 0, y: 0, vx: 0, vy: 0 };
      }
      const angle = (idx / Math.max(1, count)) * Math.PI * 2;
      const radius = 140 + (idx % 3) * 60;
      return {
        id: n.id,
        x: Math.cos(angle) * radius,
        y: Math.sin(angle) * radius,
        vx: 0,
        vy: 0,
      };
    });

    const byId = new Map(simNodes.map((s) => [s.id, s]));
    const iterations = 140;

    for (let step = 0; step < iterations; step++) {
      // Repulsion
      for (let i = 0; i < simNodes.length; i++) {
        for (let j = i + 1; j < simNodes.length; j++) {
          const a = simNodes[i];
          const b = simNodes[j];
          const dx = b.x - a.x || 0.5;
          const dy = b.y - a.y || 0.5;
          const dist2 = Math.max(400, dx * dx + dy * dy);
          const force = 5200 / dist2;
          const dist = Math.sqrt(dist2);
          const fx = (dx / dist) * force;
          const fy = (dy / dist) * force;
          a.vx -= fx;
          a.vy -= fy;
          b.vx += fx;
          b.vy += fy;
        }
      }

      // Spring attraction along edges
      for (const e of visibleEdges) {
        const a = byId.get(e.sourceId);
        const b = byId.get(e.targetId);
        if (!a || !b) continue;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dist = Math.sqrt(dx * dx + dy * dy) || 1;
        const targetLen = e.relType === 'parent_of' ? 125 : 170;
        const force = (dist - targetLen) * 0.03;
        const fx = (dx / dist) * force;
        const fy = (dy / dist) * force;
        a.vx += fx;
        a.vy += fy;
        b.vx -= fx;
        b.vy -= fy;
      }

      // Gentle gravity toward center + damping
      for (const n of simNodes) {
        if (n.id === graph.rootId && scope === 'global') {
          n.vx += -n.x * 0.08;
          n.vy += -n.y * 0.08;
        } else {
          n.vx += -n.x * 0.008;
          n.vy += -n.y * 0.008;
        }
        n.vx *= 0.82;
        n.vy *= 0.82;
        n.x += n.vx;
        n.y += n.vy;
      }
    }

    const nextMap = new Map(simNodes.map((n) => [n.id, { x: n.x, y: n.y }]));
    positionsRef.current = nextMap;
    setPositions(nextMap);
  }, [visibleNodes, visibleEdges, graph.rootId, scope]);

  const toggleRelType = (relType: string) => {
    setActiveRelTypes((prev) => {
      const base = prev ? new Set(prev) : new Set(allRelTypes);
      if (base.has(relType)) base.delete(relType);
      else base.add(relType);
      return base.size === allRelTypes.length ? null : base;
    });
  };

  return (
    <div className="nexus-grid-bg relative flex h-full flex-1 flex-col overflow-hidden select-none">
      {/* Graph Controls Overlay */}
      <div className="z-10 flex flex-wrap items-center justify-between gap-2 border-b border-slate-800/80 bg-slate-900/85 px-4 py-2 text-xs backdrop-blur-md">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setScope('global')}
            className={`rounded-lg px-2.5 py-1 font-medium transition ${
              scope === 'global'
                ? 'bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            Global Graph ({graph.nodes.length})
          </button>
          <button
            type="button"
            onClick={() => setScope('local')}
            disabled={!selectedId}
            className={`rounded-lg px-2.5 py-1 font-medium transition disabled:opacity-40 ${
              scope === 'local'
                ? 'bg-sky-500/20 text-sky-300 ring-1 ring-sky-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            Local ({localDepth}-hop)
          </button>
          {scope === 'local' && (
            <button
              type="button"
              onClick={() => setLocalDepth((d) => (d === 1 ? 2 : 1))}
              className="rounded border border-slate-700 bg-slate-950 px-2 py-0.5 text-[11px] text-slate-300 hover:border-sky-400"
            >
              Depth: {localDepth}
            </button>
          )}
          <button
            type="button"
            onClick={() => setShowOrphansOnly((v) => !v)}
            className={`flex items-center gap-1 rounded-lg px-2.5 py-1 font-medium transition ${
              showOrphansOnly
                ? 'bg-rose-500/20 text-rose-300 ring-1 ring-rose-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            <AlertCircle className="h-3.5 w-3.5" />
            Orphans ({graph.orphanIds.length})
          </button>
          {selectedId && (
            <button
              type="button"
              onClick={() => onJumpToMindMap(selectedId)}
              className="flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 hover:border-amber-400"
            >
              <Compass className="h-3.5 w-3.5 text-amber-400" />
              Focus in Mind Map
            </button>
          )}
        </div>

        {/* Relationship Type Filters */}
        <div className="flex flex-wrap items-center gap-1.5">
          {allRelTypes.map((rt) => {
            const active = !activeRelTypes || activeRelTypes.has(rt);
            const color = EDGE_COLORS[rt] ?? '#94a3b8';
            return (
              <button
                key={rt}
                type="button"
                onClick={() => toggleRelType(rt)}
                className={`flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] transition ${
                  active
                    ? 'border-slate-600 bg-slate-800/90 text-slate-200'
                    : 'border-slate-800 bg-slate-950/60 text-slate-500 opacity-50'
                }`}
              >
                <span
                  className="h-2 w-2 rounded-full"
                  style={{ backgroundColor: color }}
                />
                {rt}
              </button>
            );
          })}
        </div>
      </div>

      {/* SVG Graph Canvas */}
      <div
        className="relative flex-1 cursor-grab overflow-hidden active:cursor-grabbing"
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
            setZoom((z) => Math.max(0.35, Math.min(2.6, z * (e.deltaY < 0 ? 1.08 : 0.92))));
          } else {
            setPan((p) => ({ x: p.x - e.deltaX, y: p.y - e.deltaY }));
          }
        }}
        onMouseDown={(e) => {
          setDraggingCanvas({ sx: e.clientX, sy: e.clientY, px: pan.x, py: pan.y });
        }}
        onMouseMove={(e) => {
          if (!draggingCanvas) return;
          setPan({
            x: draggingCanvas.px + (e.clientX - draggingCanvas.sx),
            y: draggingCanvas.py + (e.clientY - draggingCanvas.sy),
          });
        }}
        onMouseUp={() => setDraggingCanvas(null)}
        onMouseLeave={() => setDraggingCanvas(null)}
      >
        <div
          className="absolute inset-0"
          style={{
            transform: `translate(calc(50% + ${pan.x}px), calc(50% + ${pan.y}px)) scale(${zoom})`,
            transformOrigin: '0 0',
          }}
        >
          <svg
            className="overflow-visible"
            style={{ position: 'absolute', left: 0, top: 0, width: 1, height: 1 }}
          >
            {visibleEdges.map((edge) => {
              const a = positions.get(edge.sourceId);
              const b = positions.get(edge.targetId);
              if (!a || !b) return null;
              const isHighlighted =
                selectedId && (edge.sourceId === selectedId || edge.targetId === selectedId);
              const color = EDGE_COLORS[edge.relType] ?? '#94a3b8';
              const mx = (a.x + b.x) / 2;
              const my = (a.y + b.y) / 2;
              return (
                <g key={`${edge.sourceId}-${edge.relType}-${edge.targetId}`}>
                  <line
                    x1={a.x}
                    y1={a.y}
                    x2={b.x}
                    y2={b.y}
                    stroke={color}
                    strokeWidth={isHighlighted ? 2.4 : 1.4}
                    strokeOpacity={isHighlighted ? 0.95 : 0.4}
                    strokeDasharray={edge.origin === 'wiki_link' ? '4 4' : undefined}
                  />
                  {isHighlighted && (
                    <text
                      x={mx}
                      y={my - 4}
                      textAnchor="middle"
                      fill={color}
                      fontSize={9}
                      fontWeight={600}
                    >
                      {edge.relType}
                    </text>
                  )}
                </g>
              );
            })}

            {visibleNodes.map((node) => {
              const pos = positions.get(node.id);
              if (!pos) return null;
              const isRoot = node.id === graph.rootId;
              const isSelected = node.id === selectedId;
              const isShared = sharedSet.has(node.id);
              const isOrphan = orphanSet.has(node.id);
              const radius = isRoot ? 15 : isShared ? 11 : 8;
              const fill = isRoot
                ? '#f59e0b'
                : isOrphan
                  ? '#fb7185'
                  : isShared
                    ? '#22d3ee'
                    : '#38bdf8';

              return (
                <g
                  key={node.id}
                  transform={`translate(${pos.x}, ${pos.y})`}
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelect(node.id);
                  }}
                  className="cursor-pointer"
                >
                  {(isSelected || isShared) && (
                    <circle
                      r={radius + 5}
                      fill="none"
                      stroke={isSelected ? '#fbbf24' : '#22d3ee'}
                      strokeWidth={isSelected ? 2.2 : 1.4}
                      strokeOpacity={0.85}
                    />
                  )}
                  <circle r={radius} fill={fill} stroke="#0f172a" strokeWidth={2} />
                  <text
                    y={radius + 14}
                    textAnchor="middle"
                    fill={isSelected ? '#fef3c7' : '#cbd5e1'}
                    fontSize={isRoot ? 12 : 11}
                    fontWeight={isSelected || isRoot ? 600 : 400}
                  >
                    {node.title}
                  </text>
                </g>
              );
            })}
          </svg>
        </div>

        {/* Legend */}
        <div className="pointer-events-none absolute bottom-4 left-4 flex items-center gap-3 rounded-xl border border-slate-800/90 bg-slate-950/85 px-3 py-2 text-[11px] text-slate-400 backdrop-blur-md">
          <span className="flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-full bg-amber-500" /> Root
          </span>
          <span className="flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-full bg-cyan-400" />
            <Layers className="h-3 w-3 text-cyan-400" /> Shared Node ({graph.sharedNodeIds.length})
          </span>
          <span className="flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-full bg-rose-400" /> Orphan ({graph.orphanIds.length})
          </span>
        </div>
      </div>
    </div>
  );
};
