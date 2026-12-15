import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Diamond,
  GitBranch,
  PenTool,
  Plus,
  Square,
  StickyNote,
  Trash2,
  Type,
} from 'lucide-react';
import * as api from '../api/tauri';
import type {
  CanvasItem,
  CanvasItemKind,
  CanvasPoint,
  CanvasViewState,
  GraphEdge,
  NodeSummary,
} from '../types/nexus';

interface CanvasViewProps {
  vaultPath: string;
  allNodes: NodeSummary[];
  graphEdges: GraphEdge[];
  selectedId: string | null;
  onSelectNode: (id: string) => void;
}

export const CanvasView: React.FC<CanvasViewProps> = ({
  vaultPath,
  allNodes,
  graphEdges,
  selectedId,
  onSelectNode,
}) => {
  const [canvas, setCanvas] = useState<CanvasViewState>({
    items: [],
    connectors: [],
    strokes: [],
    zoom: 1,
    panX: 0,
    panY: 0,
  });
  const [tool, setTool] = useState<'select' | 'draw' | 'connect'>('select');
  const [connectStartId, setConnectStartId] = useState<string | null>(null);
  const [nodePickerId, setNodePickerId] = useState<string>('');
  const [activeStroke, setActiveStroke] = useState<CanvasPoint[] | null>(null);
  const [draggingItem, setDraggingItem] = useState<{
    id: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);
  const [draggingPan, setDraggingPan] = useState<{
    startX: number;
    startY: number;
    origPanX: number;
    origPanY: number;
  } | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  const nodeMap = useMemo(() => new Map(allNodes.map((n) => [n.id, n])), [allNodes]);

  useEffect(() => {
    api
      .loadCanvasState()
      .then(setCanvas)
      .catch(() => {});
  }, [vaultPath]);

  useEffect(() => {
    if (!nodePickerId && allNodes.length > 0) {
      setNodePickerId(selectedId ?? allNodes[0].id);
    }
  }, [allNodes, selectedId, nodePickerId]);

  const persist = (next: CanvasViewState) => {
    setCanvas(next);
    api.saveCanvasState(next).catch(() => {});
  };

  const toCanvasCoords = (clientX: number, clientY: number): CanvasPoint => {
    const rect = containerRef.current?.getBoundingClientRect();
    const ox = rect ? rect.left + rect.width / 2 + canvas.panX : 0;
    const oy = rect ? rect.top + rect.height / 2 + canvas.panY : 0;
    return {
      x: (clientX - ox) / canvas.zoom,
      y: (clientY - oy) / canvas.zoom,
    };
  };

  const addShape = (kind: CanvasItemKind) => {
    const offset = canvas.items.length * 24;
    const item: CanvasItem = {
      id: `ci-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      kind,
      nodeId: null,
      x: -90 + (offset % 180),
      y: -50 + (offset % 120),
      width: kind === 'diamond' ? 140 : 190,
      height: kind === 'diamond' ? 110 : 96,
      text:
        kind === 'sticky'
          ? 'Investigation Note'
          : kind === 'text'
            ? 'Annotation'
            : kind === 'diamond'
              ? 'Decision?'
              : 'Evidence Group',
      color:
        kind === 'sticky'
          ? '#fbbf24'
          : kind === 'diamond'
            ? '#22d3ee'
            : '#38bdf8',
    };
    persist({ ...canvas, items: [...canvas.items, item] });
  };

  const placeCanonicalNode = () => {
    const targetId = nodePickerId || selectedId;
    if (!targetId) return;
    const existing = canvas.items.find((i) => i.kind === 'node' && i.nodeId === targetId);
    if (existing) {
      onSelectNode(targetId);
      return;
    }
    const offset = canvas.items.length * 28;
    const item: CanvasItem = {
      id: `node-${targetId}`,
      kind: 'node',
      nodeId: targetId,
      x: -110 + (offset % 200),
      y: -45 + (offset % 140),
      width: 220,
      height: 84,
      text: null,
      color: null,
    };
    persist({ ...canvas, items: [...canvas.items, item] });
    onSelectNode(targetId);
  };

  const removeItem = (id: string) => {
    persist({
      ...canvas,
      items: canvas.items.filter((i) => i.id !== id),
      connectors: canvas.connectors.filter(
        (c) => c.fromItemId !== id && c.toItemId !== id,
      ),
    });
  };

  const itemById = useMemo(
    () => new Map(canvas.items.map((i) => [i.id, i])),
    [canvas.items],
  );
  const placedNodeToItem = useMemo(() => {
    const m = new Map<string, CanvasItem>();
    for (const item of canvas.items) {
      if (item.kind === 'node' && item.nodeId) m.set(item.nodeId, item);
    }
    return m;
  }, [canvas.items]);

  return (
    <div className="flex h-full flex-1 flex-col overflow-hidden bg-slate-950">
      {/* Canvas Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-slate-900/90 px-4 py-2 text-xs">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              setTool('select');
              setConnectStartId(null);
            }}
            className={`rounded-lg px-2.5 py-1 font-medium ${
              tool === 'select'
                ? 'bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            Select / Drag
          </button>
          <button
            type="button"
            onClick={() => {
              setTool('connect');
              setConnectStartId(null);
            }}
            className={`flex items-center gap-1 rounded-lg px-2.5 py-1 font-medium ${
              tool === 'connect'
                ? 'bg-sky-500/20 text-sky-300 ring-1 ring-sky-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            <GitBranch className="h-3.5 w-3.5" />
            {connectStartId ? 'Click Target…' : 'Connect'}
          </button>
          <button
            type="button"
            onClick={() => {
              setTool('draw');
              setConnectStartId(null);
            }}
            className={`flex items-center gap-1 rounded-lg px-2.5 py-1 font-medium ${
              tool === 'draw'
                ? 'bg-violet-500/20 text-violet-300 ring-1 ring-violet-400/40'
                : 'text-slate-400 hover:bg-slate-800'
            }`}
          >
            <PenTool className="h-3.5 w-3.5" /> Sketch
          </button>

          <div className="mx-1 h-4 w-px bg-slate-800" />

          <button
            type="button"
            onClick={() => addShape('sticky')}
            className="flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-amber-200 hover:border-amber-400"
          >
            <StickyNote className="h-3.5 w-3.5" /> Sticky
          </button>
          <button
            type="button"
            onClick={() => addShape('rect')}
            className="flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-sky-200 hover:border-sky-400"
          >
            <Square className="h-3.5 w-3.5" /> Box
          </button>
          <button
            type="button"
            onClick={() => addShape('diamond')}
            className="flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-cyan-200 hover:border-cyan-400"
          >
            <Diamond className="h-3.5 w-3.5" /> Decision
          </button>
          <button
            type="button"
            onClick={() => addShape('text')}
            className="flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 hover:border-slate-500"
          >
            <Type className="h-3.5 w-3.5" /> Label
          </button>
        </div>

        {/* Place Canonical Node on Canvas */}
        <div className="flex items-center gap-1.5">
          <select
            value={nodePickerId}
            onChange={(e) => setNodePickerId(e.target.value)}
            className="max-w-48 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none"
          >
            {allNodes.map((n) => (
              <option key={n.id} value={n.id}>
                {n.title} ({n.nodeType})
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={placeCanonicalNode}
            className="flex items-center gap-1 rounded-lg bg-amber-500 px-2.5 py-1 font-semibold text-slate-950 hover:bg-amber-400"
          >
            <Plus className="h-3.5 w-3.5" /> Place Node
          </button>
          {canvas.strokes.length > 0 && (
            <button
              type="button"
              onClick={() => persist({ ...canvas, strokes: [] })}
              className="rounded-lg border border-slate-700 px-2 py-1 text-slate-400 hover:text-rose-300"
            >
              Clear Sketch
            </button>
          )}
        </div>
      </div>

      {/* Infinite Canvas */}
      <div
        ref={containerRef}
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
            const nextZoom = Math.max(
              0.35,
              Math.min(2.4, canvas.zoom * (e.deltaY < 0 ? 1.08 : 0.92)),
            );
            persist({ ...canvas, zoom: nextZoom });
          } else {
            persist({
              ...canvas,
              panX: canvas.panX - e.deltaX,
              panY: canvas.panY - e.deltaY,
            });
          }
        }}
        onMouseDown={(e) => {
          if (tool === 'draw') {
            setActiveStroke([toCanvasCoords(e.clientX, e.clientY)]);
            return;
          }
          if (e.target === e.currentTarget || (e.target as HTMLElement).dataset.canvasBg === 'true') {
            setDraggingPan({
              startX: e.clientX,
              startY: e.clientY,
              origPanX: canvas.panX,
              origPanY: canvas.panY,
            });
          }
        }}
        onMouseMove={(e) => {
          if (activeStroke) {
            const pt = toCanvasCoords(e.clientX, e.clientY);
            setActiveStroke((prev) => (prev ? [...prev, pt] : null));
            return;
          }
          if (draggingItem) {
            const dx = (e.clientX - draggingItem.startX) / canvas.zoom;
            const dy = (e.clientY - draggingItem.startY) / canvas.zoom;
            setCanvas((prev) => ({
              ...prev,
              items: prev.items.map((it) =>
                it.id === draggingItem.id
                  ? { ...it, x: draggingItem.origX + dx, y: draggingItem.origY + dy }
                  : it,
              ),
            }));
            return;
          }
          if (draggingPan) {
            setCanvas((prev) => ({
              ...prev,
              panX: draggingPan.origPanX + (e.clientX - draggingPan.startX),
              panY: draggingPan.origPanY + (e.clientY - draggingPan.startY),
            }));
          }
        }}
        onMouseUp={() => {
          if (activeStroke && activeStroke.length > 1) {
            const next: CanvasViewState = {
              ...canvas,
              strokes: [
                ...canvas.strokes,
                {
                  id: `st-${Date.now()}`,
                  color: '#a78bfa',
                  width: 2.5,
                  points: activeStroke,
                },
              ],
            };
            setActiveStroke(null);
            persist(next);
            return;
          }
          setActiveStroke(null);
          if (draggingItem || draggingPan) {
            setDraggingItem(null);
            setDraggingPan(null);
            api.saveCanvasState(canvas).catch(() => {});
          }
        }}
        className={`nexus-grid-bg relative flex-1 overflow-hidden select-none ${
          tool === 'draw' ? 'cursor-crosshair' : 'cursor-grab active:cursor-grabbing'
        }`}
      >
        <div
          data-canvas-bg="true"
          className="absolute inset-0"
          style={{
            transform: `translate(calc(50% + ${canvas.panX}px), calc(50% + ${canvas.panY}px)) scale(${canvas.zoom})`,
            transformOrigin: '0 0',
          }}
        >
          <svg
            className="pointer-events-none absolute overflow-visible"
            style={{ left: 0, top: 0, width: 1, height: 1 }}
          >
            {/* Canonical Graph Edges between placed nodes */}
            {graphEdges.map((edge) => {
              const a = placedNodeToItem.get(edge.sourceId);
              const b = placedNodeToItem.get(edge.targetId);
              if (!a || !b) return null;
              return (
                <line
                  key={`ge-${edge.sourceId}-${edge.relType}-${edge.targetId}`}
                  x1={a.x + a.width / 2}
                  y1={a.y + a.height / 2}
                  x2={b.x + b.width / 2}
                  y2={b.y + b.height / 2}
                  stroke="#38bdf8"
                  strokeOpacity={0.45}
                  strokeWidth={1.8}
                  strokeDasharray="5 5"
                />
              );
            })}

            {/* User-drawn Canvas Connectors */}
            {canvas.connectors.map((c) => {
              const a = itemById.get(c.fromItemId);
              const b = itemById.get(c.toItemId);
              if (!a || !b) return null;
              return (
                <line
                  key={c.id}
                  x1={a.x + a.width / 2}
                  y1={a.y + a.height / 2}
                  x2={b.x + b.width / 2}
                  y2={b.y + b.height / 2}
                  stroke={c.color || '#fbbf24'}
                  strokeWidth={2}
                />
              );
            })}

            {/* Freehand Sketches */}
            {canvas.strokes.map((st) => (
              <polyline
                key={st.id}
                fill="none"
                stroke={st.color}
                strokeWidth={st.width}
                strokeLinecap="round"
                strokeLinejoin="round"
                points={st.points.map((p) => `${p.x},${p.y}`).join(' ')}
              />
            ))}
            {activeStroke && (
              <polyline
                fill="none"
                stroke="#a78bfa"
                strokeWidth={2.5}
                strokeLinecap="round"
                points={activeStroke.map((p) => `${p.x},${p.y}`).join(' ')}
              />
            )}
          </svg>

          {canvas.items.map((item) => {
            const canonical = item.nodeId ? nodeMap.get(item.nodeId) : null;
            const isSelected = canonical && canonical.id === selectedId;
            return (
              <div
                key={item.id}
                style={{
                  left: item.x,
                  top: item.y,
                  width: item.width,
                  height: item.height,
                  borderColor: isSelected
                    ? '#fbbf24'
                    : item.color || '#38bdf8',
                }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  if (tool === 'connect') {
                    if (!connectStartId) {
                      setConnectStartId(item.id);
                    } else if (connectStartId !== item.id) {
                      persist({
                        ...canvas,
                        connectors: [
                          ...canvas.connectors,
                          {
                            id: `cc-${Date.now()}`,
                            fromItemId: connectStartId,
                            toItemId: item.id,
                            label: null,
                            color: '#fbbf24',
                          },
                        ],
                      });
                      setConnectStartId(null);
                      setTool('select');
                    }
                    return;
                  }
                  if (canonical) onSelectNode(canonical.id);
                  setDraggingItem({
                    id: item.id,
                    startX: e.clientX,
                    startY: e.clientY,
                    origX: item.x,
                    origY: item.y,
                  });
                }}
                className={`group absolute flex flex-col justify-between rounded-xl border p-3 shadow-xl ${
                  item.kind === 'sticky'
                    ? 'bg-amber-500/15 text-amber-100'
                    : item.kind === 'text'
                      ? 'border-dashed bg-slate-900/60 text-slate-200'
                      : 'bg-slate-900/95 text-slate-100'
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="font-mono text-[10px] uppercase text-slate-400">
                    {canonical ? canonical.nodeType : item.kind}
                  </span>
                  <button
                    type="button"
                    onMouseDown={(e) => e.stopPropagation()}
                    onClick={() => removeItem(item.id)}
                    className="opacity-0 transition group-hover:opacity-100 text-slate-500 hover:text-rose-400"
                    title="Remove from Canvas (preserves Markdown node)"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>

                {canonical ? (
                  <div className="truncate text-sm font-semibold text-slate-100">
                    {canonical.title}
                  </div>
                ) : (
                  <input
                    type="text"
                    value={item.text ?? ''}
                    onMouseDown={(e) => e.stopPropagation()}
                    onChange={(e) => {
                      const val = e.target.value;
                      setCanvas((prev) => ({
                        ...prev,
                        items: prev.items.map((it) =>
                          it.id === item.id ? { ...it, text: val } : it,
                        ),
                      }));
                    }}
                    onBlur={() => api.saveCanvasState(canvas).catch(() => {})}
                    className="w-full bg-transparent text-xs font-medium outline-none"
                  />
                )}

                {canonical && (
                  <div className="truncate text-[10px] text-slate-400">
                    {canonical.status}
                    {canonical.lifeArea ? ` · ${canonical.lifeArea}` : ''}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
};
