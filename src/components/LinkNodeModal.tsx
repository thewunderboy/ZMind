import React, { useMemo, useState } from 'react';
import { Link2, Search, X } from 'lucide-react';
import type { NodeSummary } from '../types/nexus';

interface LinkNodeModalProps {
  sourceNode: NodeSummary;
  allNodes: NodeSummary[];
  onLink: (targetId: string, relType: string, note?: string) => Promise<void>;
  onClose: () => void;
}

const RELATION_TYPES = [
  { value: 'parent_of', label: 'parent_of — Share existing node in this branch' },
  { value: 'depends_on', label: 'depends_on — Source requires target' },
  { value: 'enables', label: 'enables — Source unlocks target' },
  { value: 'blocks', label: 'blocks — Source blocks target' },
  { value: 'contributes_to', label: 'contributes_to — Feeds into target' },
  { value: 'caused_by', label: 'caused_by — Root cause link' },
  { value: 'resolves', label: 'resolves — Resolves problem/hardship' },
  { value: 'related_to', label: 'related_to — Conceptual link' },
];

export const LinkNodeModal: React.FC<LinkNodeModalProps> = ({
  sourceNode,
  allNodes,
  onLink,
  onClose,
}) => {
  const [query, setQuery] = useState('');
  const [relType, setRelType] = useState('parent_of');
  const [note, setNote] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const candidates = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allNodes
      .filter((n) => n.id !== sourceNode.id)
      .filter((n) => {
        if (!q) return true;
        return (
          n.title.toLowerCase().includes(q) ||
          n.nodeType.toLowerCase().includes(q) ||
          n.tags.some((t) => t.toLowerCase().includes(q))
        );
      })
      .slice(0, 12);
  }, [allNodes, query, sourceNode.id]);

  const handleSelect = async (targetId: string) => {
    setSubmitting(true);
    try {
      await onLink(targetId, relType, note.trim() || undefined);
      onClose();
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/75 p-4 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg rounded-2xl border border-slate-700 bg-slate-900 p-5 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold text-slate-100">
            <Link2 className="h-4 w-4 text-sky-400" />
            Link Existing Node from <span className="text-amber-400">{sourceNode.title}</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3 text-xs">
          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Relationship Type
            </label>
            <select
              value={relType}
              onChange={(e) => setRelType(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-slate-200 outline-none focus:border-amber-400"
            >
              {RELATION_TYPES.map((rt) => (
                <option key={rt.value} value={rt.value}>
                  {rt.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="mb-1 block text-[11px] font-medium uppercase tracking-wider text-slate-400">
              Optional Note
            </label>
            <input
              type="text"
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="Why are these connected?"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-slate-200 outline-none focus:border-amber-400"
            />
          </div>

          <div className="relative">
            <Search className="pointer-events-none absolute top-2.5 left-3 h-3.5 w-3.5 text-slate-500" />
            <input
              type="text"
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Find canonical node to link (prevents duplicates)…"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 py-2 pr-3 pl-8 text-slate-100 outline-none focus:border-sky-400"
            />
          </div>

          <div className="max-h-60 space-y-1 overflow-y-auto rounded-xl border border-slate-800 bg-slate-950/70 p-1.5">
            {candidates.length === 0 ? (
              <div className="py-6 text-center text-slate-500">No matching nodes found.</div>
            ) : (
              candidates.map((cand) => (
                <button
                  key={cand.id}
                  type="button"
                  disabled={submitting}
                  onClick={() => handleSelect(cand.id)}
                  className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left transition hover:bg-slate-800 disabled:opacity-50"
                >
                  <div>
                    <div className="font-medium text-slate-200">{cand.title}</div>
                    <div className="font-mono text-[10px] text-slate-500">{cand.relativePath}</div>
                  </div>
                  <span className="rounded bg-slate-800 px-2 py-0.5 text-[10px] text-sky-300">
                    {cand.nodeType}
                  </span>
                </button>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
