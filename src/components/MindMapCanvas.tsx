import React, { useEffect, useRef, useState } from 'react';
import { ChevronRight, ChevronLeft, Layers } from 'lucide-react';
import type { MindMapLayout, PositionedNode } from '../state/mindmapStore';
import { navigateMindMap } from '../state/mindmapStore';

interface MindMapCanvasProps {
  layout: MindMapLayout;
  rootId: string;
  selectedId: string | null;
  editingId: string | null;
  showCrossLinks: boolean;
  zoom: number;
  panX: number;
  panY: number;
  onSelect: (id: string) => void;
  onStartEdit: (id: string) => void;
  onCommitEdit: (id: string, title: string) => void;
  onCancelEdit: () => void;
  onCreateChild: (parentId: string) => void;
  onCreateSibling: (nodeId: string) => void;
  onDeleteNode: (id: string) => void;
  onToggleCollapse: (id: string) => void;
  onOpenLinkModal: (sourceId: string) => void;
  onViewportChange: (zoom: number, panX: number, panY: number) => void;
  onUndo: () => void;
  onRedo: () => void;
  onFocusSearch: () => void;
}

export const MindMapCanvas: React.FC<MindMapCanvasProps> = ({
  layout,
  rootId,
  selectedId,
  editingId,
  showCrossLinks,
  zoom,
  panX,
  panY,
  onSelect,
  onStartEdit,
  onCommitEdit,
  onCancelEdit,
  onCreateChild,
  onCreateSibling,
  onDeleteNode,
  onToggleCollapse,
  onOpenLinkModal,
  onViewportChange,
  onUndo,
  onRedo,
  onFocusSearch,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [draftTitle, setDraftTitle] = useState('');
  const [dragging, setDragging] = useState<{
    startX: number;
    startY: number;
    origPanX: number;
    origPanY: number;
  } | null>(null);

  useEffect(() => {
    if (!editingId) return;
    const node = layout.byId.get(editingId);
    if (node) {
      setDraftTitle(node.node.title);
      requestAnimationFrame(() => {
        inputRef.current?.focus();
        inputRef.current?.select();
      });
    }
  }, [editingId]);

  useEffect(() => {
    if (!editingId) {
      containerRef.current?.focus();
    }
  }, [editingId]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (editingId) return;
    const target = e.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT')
    ) {
      return;
    }

    const meta = e.metaKey || e.ctrlKey;

    if ((meta && e.key.toLowerCase() === 'k') || e.key === '/') {
      e.preventDefault();
      onFocusSearch();
      return;
    }
    if (meta && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) onRedo();
      else onUndo();
      return;
    }
    if (meta && (e.key === '=' || e.key === '+')) {
      e.preventDefault();
      onViewportChange(Math.min(2.4, zoom * 1.15), panX, panY);
      return;
    }
    if (meta && e.key === '-') {
      e.preventDefault();
      onViewportChange(Math.max(0.35, zoom / 1.15), panX, panY);
      return;
    }
    if (meta && e.key === '0') {
      e.preventDefault();
      onViewportChange(1.0, 0, 0);
      return;
    }

    const activeId = selectedId ?? rootId;

    if (e.key === 'Tab') {
      e.preventDefault();
      onCreateChild(activeId);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      if (activeId === rootId) onCreateChild(rootId);
      else onCreateSibling(activeId);
      return;
    }
    if (e.key === 'F2' || e.key === ' ') {
      e.preventDefault();
      onStartEdit(activeId);
      return;
    }
    if (e.key.toLowerCase() === 'l' && !meta) {
      e.preventDefault();
      onOpenLinkModal(activeId);
      return;
    }
    if (e.key === 'c' || e.key === '.') {
      e.preventDefault();
      onToggleCollapse(activeId);
      return;
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      if (activeId !== rootId) {
        e.preventDefault();
        onDeleteNode(activeId);
      }
      return;
    }

    if (
      e.key === 'ArrowUp' ||
      e.key === 'ArrowDown' ||
      e.key === 'ArrowLeft' ||
      e.key === 'ArrowRight'
    ) {
      e.preventDefault();
      const next = navigateMindMap(layout, activeId, e.key);
      if (next) onSelect(next);
    }
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.08 : 0.92;
      const nextZoom = Math.max(0.35, Math.min(2.4, zoom * factor));
      onViewportChange(nextZoom, panX, panY);
    } else {
      onViewportChange(zoom, panX - e.deltaX, panY - e.deltaY);
    }
  };

  const renderEdgePath = (
    fromX: number,
    fromY: number,
    toX: number,
    toY: number,
  ): string => {
    const dx = Math.abs(toX - fromX) * 0.52;
    const c1x = fromX < toX ? fromX + dx : fromX - dx;
    const c2x = fromX < toX ? toX - dx : toX + dx;
    return `M ${fromX} ${fromY} C ${c1x} ${fromY}, ${c2x} ${toY}, ${toX} ${toY}`;
  };

  return (
    <div
      ref={containerRef}
      tabIndex={0}
      onKeyDown={handleKeyDown}
      onWheel={handleWheel}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget || (e.target as HTMLElement).dataset.canvasBg === 'true') {
          setDragging({
            startX: e.clientX,
            startY: e.clientY,
            origPanX: panX,
            origPanY: panY,
          });
        }
      }}
      onMouseMove={(e) => {
        if (!dragging) return;
        onViewportChange(
          zoom,
          dragging.origPanX + (e.clientX - dragging.startX),
          dragging.origPanY + (e.clientY - dragging.startY),
        );
      }}
      onMouseUp={() => setDragging(null)}
      onMouseLeave={() => setDragging(null)}
      className="nexus-grid-bg relative h-full flex-1 overflow-hidden outline-none select-none cursor-grab active:cursor-grabbing"
    >
      <div
        data-canvas-bg="true"
        className="absolute inset-0"
        style={{
          transform: `translate(calc(50% + ${panX}px), calc(50% + ${panY}px)) scale(${zoom})`,
          transformOrigin: '0 0',
        }}
      >
        <svg
          className="pointer-events-none absolute overflow-visible"
          style={{ left: 0, top: 0, width: 1, height: 1 }}
        >
          {layout.spineLine && (
            <line
              x1={layout.spineLine.x1}
              y1={layout.spineLine.y1}
              x2={layout.spineLine.x2}
              y2={layout.spineLine.y2}
              stroke="#f59e0b"
              strokeWidth={3.5}
              strokeLinecap="round"
              strokeOpacity={0.85}
            />
          )}
          {layout.edges.map((edge) => (
            <path
              key={edge.id}
              d={
                layout.spineLine
                  ? `M ${edge.fromX} ${edge.fromY} L ${edge.toX} ${edge.toY}`
                  : renderEdgePath(edge.fromX, edge.fromY, edge.toX, edge.toY)
              }
              fill="none"
              stroke={edge.color}
              strokeOpacity={0.65}
              strokeWidth={2.2}
              strokeLinecap="round"
            />
          ))}

          {showCrossLinks &&
            layout.crossLinks.map((cl) => {
              const mx = (cl.fromX + cl.toX) / 2;
              const my = (cl.fromY + cl.toY) / 2 - 48;
              return (
                <g key={cl.id}>
                  <path
                    d={`M ${cl.fromX} ${cl.fromY} Q ${mx} ${my}, ${cl.toX} ${cl.toY}`}
                    fill="none"
                    stroke="#38bdf8"
                    strokeOpacity={0.45}
                    strokeWidth={1.6}
                    strokeDasharray="5 5"
                  />
                  <text
                    x={mx}
                    y={my + 12}
                    textAnchor="middle"
                    fill="#7dd3fc"
                    fontSize={10}
                    opacity={0.8}
                  >
                    {cl.edge.relType}
                  </text>
                </g>
              );
            })}
        </svg>

        {layout.nodes.map((item: PositionedNode) => {
          const isRoot = item.node.id === rootId;
          const isSelected = item.node.id === selectedId;
          const isEditing =
            item.node.id === editingId &&
            layout.byId.get(item.node.id)?.instanceId === item.instanceId;

          return (
            <div
              key={item.instanceId}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onSelect(item.node.id);
              }}
              onDoubleClick={(e) => {
                e.stopPropagation();
                onStartEdit(item.node.id);
              }}
              style={{
                left: item.x,
                top: item.y,
                width: item.width,
                height: item.height,
                borderColor: isSelected ? '#fbbf24' : item.branchColor,
                boxShadow: isSelected
                  ? '0 0 0 2px rgba(251, 191, 36, 0.35), 0 10px 25px -8px rgba(0,0,0,0.7)'
                  : '0 6px 18px -6px rgba(0,0,0,0.6)',
              }}
              className={`group absolute flex items-center justify-between rounded-xl border px-3.5 transition-shadow ${
                isRoot
                  ? 'bg-gradient-to-br from-amber-500/20 via-slate-900 to-slate-950 font-semibold text-amber-100'
                  : 'bg-slate-900/95 text-slate-100 hover:bg-slate-800/95'
              }`}
            >
              {isEditing ? (
                <input
                  ref={inputRef}
                  type="text"
                  value={draftTitle}
                  onChange={(e) => setDraftTitle(e.target.value)}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      onCommitEdit(item.node.id, draftTitle);
                    } else if (e.key === 'Escape') {
                      e.preventDefault();
                      onCancelEdit();
                    }
                  }}
                  onBlur={() => onCommitEdit(item.node.id, draftTitle)}
                  className="w-full bg-transparent text-sm text-slate-100 outline-none"
                />
              ) : (
                <span className="truncate text-sm">{item.node.title}</span>
              )}

              <div className="ml-2 flex shrink-0 items-center gap-1">
                {item.sharedCount > 1 && !isEditing && (
                  <span
                    title={`Shared node: appears in ${item.sharedCount} branches`}
                    className="flex items-center gap-0.5 rounded-full border border-cyan-400/40 bg-cyan-500/15 px-1.5 py-0.5 text-[10px] font-medium text-cyan-300"
                  >
                    <Layers className="h-2.5 w-2.5" />
                    {item.sharedCount}
                  </span>
                )}

                {item.hasChildren && !isEditing && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleCollapse(item.node.id);
                    }}
                    title={item.isCollapsed ? 'Expand branch (c)' : 'Collapse branch (c)'}
                    className="flex h-5 min-w-5 items-center justify-center rounded-full border border-slate-700 bg-slate-950/90 px-1 text-[10px] font-medium text-slate-300 hover:border-amber-400 hover:text-amber-300"
                  >
                    {item.isCollapsed ? (
                      item.childCount
                    ) : item.side === 'left' ? (
                      <ChevronLeft className="h-3 w-3" />
                    ) : (
                      <ChevronRight className="h-3 w-3" />
                    )}
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>

      <div className="pointer-events-none absolute bottom-4 left-4 flex flex-wrap gap-2 rounded-xl border border-slate-800/90 bg-slate-950/85 px-3 py-2 text-[11px] text-slate-400 backdrop-blur-md">
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">Tab</kbd> Child
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">Enter</kbd> Sibling
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">L</kbd> Link Existing
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">Space</kbd> Edit
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">c</kbd> Collapse
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">⌘Z</kbd> Undo
        </span>
        <span>
          <kbd className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-200">⌘K</kbd> Search
        </span>
      </div>
    </div>
  );
};
