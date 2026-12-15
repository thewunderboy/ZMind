import React, { useState } from 'react';
import { FolderOpen, Sparkles, ShieldCheck, FileText } from 'lucide-react';

interface VaultWelcomeProps {
  suggestedPath: string;
  recentVaults: string[];
  loading: boolean;
  error: string | null;
  onOpenPath: (path: string) => void;
  onBrowseFolder: () => void;
}

export const VaultWelcome: React.FC<VaultWelcomeProps> = ({
  suggestedPath,
  recentVaults,
  loading,
  error,
  onOpenPath,
  onBrowseFolder,
}) => {
  const [customPath, setCustomPath] = useState(suggestedPath);

  return (
    <div className="nexus-grid-bg flex h-full w-full items-center justify-center p-8">
      <div className="w-full max-w-2xl rounded-2xl border border-slate-800/90 bg-slate-900/90 p-8 shadow-2xl backdrop-blur-xl">
        <div className="mb-6 flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-amber-500/15 ring-1 ring-amber-400/40">
            <Sparkles className="h-5 w-5 text-amber-400" />
          </div>
          <div>
            <h1 className="text-xl font-semibold tracking-tight text-slate-100">
              NEXUS <span className="text-amber-400">/</span> BACK TO ROOT
            </h1>
            <p className="text-xs text-slate-400">
              Local-first Personal Operating System — One Source of Truth, Many Views
            </p>
          </div>
        </div>

        <div className="mb-6 grid grid-cols-3 gap-3 text-xs">
          <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
            <FileText className="mb-1.5 h-4 w-4 text-sky-400" />
            <div className="font-medium text-slate-200">Canonical Markdown</div>
            <div className="mt-0.5 text-slate-400">
              Ordinary .md files with stable ULIDs &amp; Obsidian compatibility.
            </div>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
            <ShieldCheck className="mb-1.5 h-4 w-4 text-emerald-400" />
            <div className="font-medium text-slate-200">Derived SQLite Cache</div>
            <div className="mt-0.5 text-slate-400">
              Instant FTS5 search that rebuilds cleanly from your vault.
            </div>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-3">
            <FolderOpen className="mb-1.5 h-4 w-4 text-violet-400" />
            <div className="font-medium text-slate-200">100% Local Ownership</div>
            <div className="mt-0.5 text-slate-400">
              No cloud lock-in, no mandatory AI daemon, atomic writes.
            </div>
          </div>
        </div>

        <div className="space-y-4">
          <div className="flex gap-2">
            <input
              type="text"
              value={customPath}
              onChange={(e) => setCustomPath(e.target.value)}
              placeholder="/Users/you/Documents/NexusVault"
              className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3.5 py-2.5 text-sm text-slate-100 outline-none focus:border-amber-400"
            />
            <button
              type="button"
              onClick={onBrowseFolder}
              disabled={loading}
              className="rounded-lg border border-slate-700 bg-slate-800 px-3.5 py-2.5 text-sm font-medium text-slate-200 transition hover:bg-slate-700 disabled:opacity-50"
            >
              Browse…
            </button>
            <button
              type="button"
              onClick={() => customPath.trim() && onOpenPath(customPath.trim())}
              disabled={loading || !customPath.trim()}
              className="rounded-lg bg-amber-500 px-4 py-2.5 text-sm font-semibold text-slate-950 transition hover:bg-amber-400 disabled:opacity-50"
            >
              {loading ? 'Opening…' : 'Open / Create'}
            </button>
          </div>

          {recentVaults.length > 0 && (
            <div>
              <div className="mb-2 text-xs font-medium uppercase tracking-wider text-slate-400">
                Recent Vaults
              </div>
              <div className="space-y-1.5">
                {recentVaults.map((path) => (
                  <button
                    key={path}
                    type="button"
                    onClick={() => onOpenPath(path)}
                    disabled={loading}
                    className="flex w-full items-center justify-between rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2 text-left text-xs text-slate-300 transition hover:border-amber-500/40 hover:bg-slate-800/70"
                  >
                    <span className="truncate font-mono">{path}</span>
                    <span className="ml-3 shrink-0 text-amber-400">Open →</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {error && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-950/50 px-3.5 py-2.5 text-xs text-rose-200">
              {error}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
