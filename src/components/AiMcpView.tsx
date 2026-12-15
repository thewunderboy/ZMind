import React, { useEffect, useState } from 'react';
import {
  Bot,
  Check,
  KeyRound,
  Lock,
  ScrollText,
  Server,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import * as api from '../api/tauri';
import type {
  AiMcpSettings,
  AiProposal,
  AiProviderKind,
  AuditEntry,
  LifeAreaDefinition,
  NodeSummary,
  ScopedContextBundle,
} from '../types/nexus';

interface AiMcpViewProps {
  vaultPath: string;
  selectedNode: NodeSummary | null;
  lifeAreas: LifeAreaDefinition[];
  onRefresh: (focusId?: string) => Promise<void>;
}

export const AiMcpView: React.FC<AiMcpViewProps> = ({
  vaultPath,
  selectedNode,
  lifeAreas,
  onRefresh,
}) => {
  const [settings, setSettings] = useState<AiMcpSettings | null>(null);
  const [proposals, setProposals] = useState<AiProposal[]>([]);
  const [auditLogs, setAuditLogs] = useState<AuditEntry[]>([]);
  const [hasKey, setHasKey] = useState(false);
  const [apiKeyDraft, setApiKeyDraft] = useState('');
  const [contextPreview, setContextPreview] = useState<ScopedContextBundle | null>(null);
  const [mcpTestOutput, setMcpTestOutput] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const loadAll = async () => {
    const [s, p, logs] = await Promise.all([
      api.getAiMcpSettings(),
      api.listProposals(),
      api.listAuditLogs(40),
    ]);
    setSettings(s);
    setProposals(p);
    setAuditLogs(logs);
    const keyExists = await api
      .hasAiApiKey(s.ai.keychainAccount || 'default')
      .catch(() => false);
    setHasKey(keyExists);
  };

  useEffect(() => {
    loadAll().catch(() => {});
  }, [vaultPath]);

  if (!settings) {
    return (
      <div className="flex flex-1 items-center justify-center text-xs text-slate-400">
        Loading AI &amp; MCP configuration…
      </div>
    );
  }

  const handleSaveSettings = async (next: AiMcpSettings) => {
    setBusy(true);
    try {
      const saved = await api.saveAiMcpSettings(next);
      setSettings(saved);
      setStatusMessage('Saved AI & MCP policy to .nexus/config/ai_mcp.yaml');
      setAuditLogs(await api.listAuditLogs(40));
    } finally {
      setBusy(false);
    }
  };

  const toggleAllowedArea = (areaId: string) => {
    const exists = settings.mcp.allowedLifeAreas.includes(areaId);
    const nextAreas = exists
      ? settings.mcp.allowedLifeAreas.filter((a) => a !== areaId)
      : [...settings.mcp.allowedLifeAreas, areaId];
    const nextDenied = exists
      ? settings.mcp.deniedLifeAreas
      : settings.mcp.deniedLifeAreas.filter((a) => a !== areaId);
    handleSaveSettings({
      ...settings,
      mcp: {
        ...settings.mcp,
        allowedLifeAreas: nextAreas,
        deniedLifeAreas: nextDenied,
      },
    });
  };

  const handleGenerateSuggestions = async () => {
    if (!selectedNode) return;
    setBusy(true);
    setStatusMessage(null);
    try {
      const created = await api.generateAiSuggestions(selectedNode.id);
      setStatusMessage(`Staged ${created.length} draft proposal(s) for review.`);
      await loadAll();
    } catch (err) {
      setStatusMessage(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleApproveProposal = async (id: string) => {
    setBusy(true);
    try {
      await api.approveProposal(id);
      await loadAll();
      await onRefresh(selectedNode?.id);
    } finally {
      setBusy(false);
    }
  };

  const handleRejectProposal = async (id: string) => {
    setBusy(true);
    try {
      await api.rejectProposal(id);
      await loadAll();
    } finally {
      setBusy(false);
    }
  };

  const handleSaveKey = async () => {
    if (!apiKeyDraft.trim()) return;
    setBusy(true);
    try {
      const acct = settings.ai.keychainAccount || 'default';
      await api.setAiApiKey(acct, apiKeyDraft.trim());
      setApiKeyDraft('');
      setHasKey(true);
      setStatusMessage('API key stored securely in macOS Keychain (never in vault files).');
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteKey = async () => {
    setBusy(true);
    try {
      await api.deleteAiApiKey(settings.ai.keychainAccount || 'default');
      setHasKey(false);
      setStatusMessage('Removed API key from macOS Keychain.');
    } finally {
      setBusy(false);
    }
  };

  const handlePreviewContext = async () => {
    if (!selectedNode) return;
    try {
      const bundle = await api.retrieveScopedContext(selectedNode.id, 1, false);
      setContextPreview(bundle);
    } catch (err) {
      setStatusMessage(String(err));
    }
  };

  const handleTestMcpRead = async () => {
    if (!selectedNode) return;
    const res = await api.testMcpReadNode(selectedNode.id);
    setMcpTestOutput(JSON.stringify(res, null, 2));
    setAuditLogs(await api.listAuditLogs(40));
  };

  const pendingProposals = proposals.filter((p) => p.status === 'pending');

  return (
    <div className="nexus-grid-bg flex-1 overflow-y-auto p-5 text-xs">
      <div className="mx-auto max-w-6xl space-y-5">
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-800 bg-slate-900/90 px-5 py-4 backdrop-blur-md">
          <div>
            <div className="flex items-center gap-2 text-base font-semibold text-slate-100">
              <ShieldCheck className="h-5 w-5 text-sky-400" />
              AI &amp; MCP Control Center
            </div>
            <p className="mt-0.5 text-xs text-slate-400">
              Provider-independent AI drafts require explicit approval. MCP server is read-only &amp; least-privilege scoped.
            </p>
          </div>
          {selectedNode && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handlePreviewContext}
                className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-slate-200 hover:border-sky-400"
              >
                Preview Context ({selectedNode.title})
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={handleGenerateSuggestions}
                className="flex items-center gap-1.5 rounded-lg bg-violet-500/20 px-3 py-1.5 font-medium text-violet-200 ring-1 ring-violet-400/40 hover:bg-violet-500/30 disabled:opacity-40"
              >
                <Sparkles className="h-3.5 w-3.5" />
                Propose Suggestions
              </button>
            </div>
          )}
        </div>

        {statusMessage && (
          <div className="flex items-center justify-between rounded-xl border border-sky-500/30 bg-sky-950/40 px-4 py-2 text-sky-200">
            <span>{statusMessage}</span>
            <button type="button" onClick={() => setStatusMessage(null)} className="underline">
              Dismiss
            </button>
          </div>
        )}

        <div className="grid grid-cols-2 gap-4">
          {/* AI Provider & Keychain Security */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-violet-300">
              <Bot className="h-4 w-4 text-violet-400" />
              AI Provider Abstraction (Optional)
            </h2>

            <div className="grid grid-cols-2 gap-2">
              <div>
                <label className="mb-1 block text-[11px] text-slate-400">Provider Mode</label>
                <select
                  value={settings.ai.providerKind}
                  onChange={(e) =>
                    handleSaveSettings({
                      ...settings,
                      ai: {
                        ...settings.ai,
                        providerKind: e.target.value as AiProviderKind,
                      },
                    })
                  }
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none"
                >
                  <option value="disabled">Disabled (Zero AI)</option>
                  <option value="offline_heuristic">Offline Heuristic (No Network)</option>
                  <option value="open_ai_compatible">OpenAI-Compatible Endpoint</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block text-[11px] text-slate-400">
                  Context Budget (chars)
                </label>
                <input
                  type="number"
                  min={512}
                  max={64000}
                  value={settings.ai.contextBudgetChars}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      ai: {
                        ...settings.ai,
                        contextBudgetChars: Number(e.target.value) || 8000,
                      },
                    })
                  }
                  onBlur={() => handleSaveSettings(settings)}
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200 outline-none"
                />
              </div>
            </div>

            {settings.ai.providerKind === 'open_ai_compatible' && (
              <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <input
                  type="text"
                  value={settings.ai.endpointUrl ?? ''}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      ai: { ...settings.ai, endpointUrl: e.target.value },
                    })
                  }
                  onBlur={() => handleSaveSettings(settings)}
                  placeholder="http://127.0.0.1:11434/v1/chat/completions"
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 font-mono text-[11px] text-slate-200 outline-none"
                />
                <div className="flex items-center gap-2">
                  <KeyRound className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                  <input
                    type="password"
                    value={apiKeyDraft}
                    onChange={(e) => setApiKeyDraft(e.target.value)}
                    placeholder={
                      hasKey ? 'Key stored in macOS Keychain (enter to rotate)' : 'Optional API key (macOS Keychain)'
                    }
                    className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-slate-200 outline-none"
                  />
                  <button
                    type="button"
                    onClick={handleSaveKey}
                    className="rounded-lg bg-amber-500/20 px-2.5 py-1 text-amber-200 hover:bg-amber-500/30"
                  >
                    Save Key
                  </button>
                  {hasKey && (
                    <button
                      type="button"
                      onClick={handleDeleteKey}
                      className="rounded p-1 text-rose-400 hover:bg-slate-800"
                      title="Delete Key from Keychain"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>
            )}

            {contextPreview && (
              <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
                <div className="mb-1 flex items-center justify-between font-medium text-sky-300">
                  <span>Targeted Context ({contextPreview.items.length} nodes)</span>
                  <span>
                    {contextPreview.totalChars} chars
                    {contextPreview.truncated ? ' (budget-capped)' : ''}
                  </span>
                </div>
                {contextPreview.items.map((item) => (
                  <div key={item.id} className="truncate text-[11px] text-slate-400">
                    [hop {item.hopDistance}] {item.title} ({item.nodeType})
                  </div>
                ))}
              </div>
            )}
          </section>

          {/* Read-Only MCP Server Policy */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <div className="flex items-center justify-between">
              <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-sky-300">
                <Server className="h-4 w-4 text-sky-400" />
                MCP Server (Read-Only, Least-Privilege)
              </h2>
              <label className="flex items-center gap-1.5 font-medium text-slate-200">
                <input
                  type="checkbox"
                  checked={settings.mcp.enabled}
                  onChange={(e) =>
                    handleSaveSettings({
                      ...settings,
                      mcp: { ...settings.mcp, enabled: e.target.checked },
                    })
                  }
                />
                Enabled
              </label>
            </div>

            <div>
              <div className="mb-1.5 text-[11px] text-slate-400">
                Allowed Life Areas (all others &amp; private tags stay blocked):
              </div>
              <div className="flex flex-wrap gap-1.5">
                {lifeAreas.map((la) => {
                  const allowed = settings.mcp.allowedLifeAreas.includes(la.id);
                  return (
                    <button
                      key={la.id}
                      type="button"
                      onClick={() => toggleAllowedArea(la.id)}
                      className={`flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] transition ${
                        allowed
                          ? 'border-emerald-400/50 bg-emerald-500/15 text-emerald-200'
                          : 'border-slate-800 bg-slate-950 text-slate-500 hover:border-slate-700'
                      }`}
                    >
                      {!allowed && <Lock className="h-2.5 w-2.5" />}
                      {la.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="rounded-xl border border-slate-800 bg-slate-950/75 p-2.5">
              <div className="mb-1 flex items-center justify-between text-[11px] text-slate-400">
                <span className="flex items-center gap-1">
                  <Terminal className="h-3 w-3 text-amber-400" />
                  External MCP stdio command:
                </span>
                {selectedNode && (
                  <button
                    type="button"
                    onClick={handleTestMcpRead}
                    className="rounded bg-sky-500/20 px-2 py-0.5 text-sky-200 hover:bg-sky-500/30"
                  >
                    Test Policy on Selected
                  </button>
                )}
              </div>
              <code className="block truncate font-mono text-[10px] text-slate-300">
                nexus-mcp --vault &quot;{vaultPath}&quot;
              </code>
              {mcpTestOutput && (
                <pre className="mt-2 max-h-28 overflow-auto rounded bg-slate-900 p-2 font-mono text-[10px] text-slate-300">
                  {mcpTestOutput}
                </pre>
              )}
            </div>
          </section>

          {/* Draft Approval Queue */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-amber-300">
              <Sparkles className="h-4 w-4 text-amber-400" />
              Proposal Approval Queue ({pendingProposals.length} pending)
            </h2>
            {pendingProposals.length === 0 ? (
              <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-slate-500">
                No pending AI proposals. Select any node and click &ldquo;Propose Suggestions&rdquo; to preview drafts before modifying Markdown files.
              </div>
            ) : (
              <div className="space-y-2">
                {pendingProposals.map((p) => (
                  <div
                    key={p.id}
                    className="rounded-xl border border-amber-500/30 bg-slate-950/75 p-3"
                  >
                    <div className="flex items-center justify-between">
                      <span className="rounded bg-violet-500/20 px-1.5 py-0.5 font-mono text-[10px] text-violet-200">
                        {p.kind} · {p.provider}
                      </span>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => handleApproveProposal(p.id)}
                          className="flex items-center gap-1 rounded bg-emerald-500/20 px-2 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/30"
                        >
                          <Check className="h-3 w-3" /> Approve
                        </button>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => handleRejectProposal(p.id)}
                          className="flex items-center gap-1 rounded bg-rose-500/20 px-2 py-1 text-[11px] font-medium text-rose-200 hover:bg-rose-500/30"
                        >
                          <X className="h-3 w-3" /> Reject
                        </button>
                      </div>
                    </div>
                    <p className="mt-1.5 text-slate-200">{p.rationale}</p>
                  </div>
                ))}
              </div>
            )}
          </section>

          {/* Audit Log */}
          <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/85 p-4">
            <h2 className="flex items-center gap-1.5 font-semibold uppercase tracking-wider text-slate-300">
              <ScrollText className="h-4 w-4 text-slate-400" />
              Security &amp; AI Audit Log ({auditLogs.length})
            </h2>
            {auditLogs.length === 0 ? (
              <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-slate-500">
                No MCP or AI audit events recorded yet.
              </div>
            ) : (
              <div className="max-h-64 space-y-1.5 overflow-y-auto">
                {auditLogs.map((log) => (
                  <div
                    key={log.id}
                    className={`rounded-lg border px-3 py-2 ${
                      log.allowed
                        ? 'border-slate-800 bg-slate-950/70'
                        : 'border-rose-500/35 bg-rose-950/20'
                    }`}
                  >
                    <div className="flex items-center justify-between font-mono text-[10px]">
                      <span className={log.allowed ? 'text-emerald-300' : 'text-rose-300'}>
                        {log.allowed ? 'ALLOW' : 'DENY'} · {log.action}
                      </span>
                      <span className="text-slate-500">{log.timestamp.slice(0, 19)}</span>
                    </div>
                    <div className="mt-0.5 text-[11px] text-slate-300">
                      {log.actor}: {log.reason}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
};
