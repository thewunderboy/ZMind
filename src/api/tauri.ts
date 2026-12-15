import { invoke } from '@tauri-apps/api/core';
import type {
  AiMcpSettings,
  AiProposal,
  AuditEntry,
  BountyTrace,
  BranchComparison,
  CanvasViewState,
  CheckpointComparison,
  CreateNodeRequest,
  DashboardSnapshot,
  GraphSnapshot,
  LifeAreaDefinition,
  MindMapViewState,
  NodeGraphAnalysis,
  NodeSummary,
  NodeTypeDefinition,
  RelationMutationRequest,
  ResetCheckpoint,
  ScopedContextBundle,
  TemporalKind,
  TimelineBranch,
  TimelineSnapshot,
  UpdateNodeRequest,
  VaultSnapshot,
  VaultValidationReport,
} from '../types/nexus';

export async function openVault(vaultPath: string): Promise<VaultSnapshot> {
  return invoke<VaultSnapshot>('open_vault', { vaultPath });
}

export async function getDefaultVaultPath(): Promise<string> {
  return invoke<string>('get_default_vault_path');
}

export async function reloadVault(): Promise<VaultSnapshot> {
  return invoke<VaultSnapshot>('reload_vault');
}

export async function createNode(request: CreateNodeRequest): Promise<NodeSummary> {
  return invoke<NodeSummary>('create_node', { request });
}

export async function updateNode(request: UpdateNodeRequest): Promise<NodeSummary> {
  return invoke<NodeSummary>('update_node', { request });
}

export async function deleteSubtree(targetId: string): Promise<NodeSummary[]> {
  return invoke<NodeSummary[]>('delete_subtree', { targetId });
}

export async function restoreNodes(
  nodes: NodeSummary[],
  parentId: string,
): Promise<NodeSummary[]> {
  return invoke<NodeSummary[]>('restore_nodes', { nodes, parentId });
}

export async function saveViewState(viewState: MindMapViewState): Promise<void> {
  return invoke<void>('save_view_state', { viewState });
}

export async function searchNodes(query: string, limit = 25): Promise<NodeSummary[]> {
  return invoke<NodeSummary[]>('search_nodes', { query, limit });
}

export async function getGraphSnapshot(): Promise<GraphSnapshot> {
  return invoke<GraphSnapshot>('get_graph_snapshot');
}

export async function analyzeNodeGraph(nodeId: string): Promise<NodeGraphAnalysis> {
  return invoke<NodeGraphAnalysis>('analyze_node_graph', { nodeId });
}

export async function addRelation(request: RelationMutationRequest): Promise<NodeSummary> {
  return invoke<NodeSummary>('add_relation', { request });
}

export async function removeRelation(request: RelationMutationRequest): Promise<NodeSummary> {
  return invoke<NodeSummary>('remove_relation', { request });
}

export async function findSimilarNodes(
  title: string,
  excludeId?: string,
): Promise<NodeSummary[]> {
  return invoke<NodeSummary[]>('find_similar_nodes', { title, excludeId });
}

export async function getTimelineSnapshot(): Promise<TimelineSnapshot> {
  return invoke<TimelineSnapshot>('get_timeline_snapshot');
}

export async function createTimelineBranch(request: {
  name: string;
  parentBranchId?: string;
  forkNodeId?: string;
  resetLineId?: string;
  description?: string;
}): Promise<TimelineBranch> {
  return invoke<TimelineBranch>('create_timeline_branch', { request });
}

export async function forkHypotheticalNode(request: {
  sourceNodeId: string;
  branchId: string;
  title?: string;
  kind?: TemporalKind;
  startAt?: string;
  dueAt?: string;
  confidence?: number;
}): Promise<NodeSummary> {
  return invoke<NodeSummary>('fork_hypothetical_node', { request });
}

export async function createResetCheckpoint(request: {
  label: string;
  branchId?: string;
  notes?: string;
}): Promise<ResetCheckpoint> {
  return invoke<ResetCheckpoint>('create_reset_checkpoint', { request });
}

export async function restoreResetCheckpoint(request: {
  checkpointId: string;
  createFallbackBranch: boolean;
  fallbackBranchName?: string;
}): Promise<TimelineSnapshot> {
  return invoke<TimelineSnapshot>('restore_reset_checkpoint', { request });
}

export async function compareTimelineBranches(
  baseBranchId: string,
  compareBranchId: string,
): Promise<BranchComparison> {
  return invoke<BranchComparison>('compare_timeline_branches', {
    baseBranchId,
    compareBranchId,
  });
}

export async function compareResetCheckpoint(
  checkpointId: string,
): Promise<CheckpointComparison> {
  return invoke<CheckpointComparison>('compare_reset_checkpoint', { checkpointId });
}

export async function getDashboardSnapshot(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>('get_dashboard_snapshot');
}

export async function traceBounty(bountyId: string): Promise<BountyTrace> {
  return invoke<BountyTrace>('trace_bounty', { bountyId });
}

export async function registerNodeType(
  definition: NodeTypeDefinition,
): Promise<NodeTypeDefinition[]> {
  return invoke<NodeTypeDefinition[]>('register_node_type', { definition });
}

export async function registerLifeArea(
  definition: LifeAreaDefinition,
): Promise<LifeAreaDefinition[]> {
  return invoke<LifeAreaDefinition[]>('register_life_area', { definition });
}

export async function getAiMcpSettings(): Promise<AiMcpSettings> {
  return invoke<AiMcpSettings>('get_ai_mcp_settings');
}

export async function saveAiMcpSettings(settings: AiMcpSettings): Promise<AiMcpSettings> {
  return invoke<AiMcpSettings>('save_ai_mcp_settings', { settings });
}

export async function retrieveScopedContext(
  nodeId: string,
  depth = 1,
  enforcePolicy = true,
): Promise<ScopedContextBundle> {
  return invoke<ScopedContextBundle>('retrieve_scoped_context', {
    nodeId,
    depth,
    enforcePolicy,
  });
}

export async function generateAiSuggestions(focusNodeId: string): Promise<AiProposal[]> {
  return invoke<AiProposal[]>('generate_ai_suggestions', { focusNodeId });
}

export async function listProposals(): Promise<AiProposal[]> {
  return invoke<AiProposal[]>('list_proposals');
}

export async function approveProposal(proposalId: string): Promise<AiProposal> {
  return invoke<AiProposal>('approve_proposal', { proposalId });
}

export async function rejectProposal(proposalId: string): Promise<AiProposal> {
  return invoke<AiProposal>('reject_proposal', { proposalId });
}

export async function listAuditLogs(limit = 50): Promise<AuditEntry[]> {
  return invoke<AuditEntry[]>('list_audit_logs', { limit });
}

export async function hasAiApiKey(account: string): Promise<boolean> {
  return invoke<boolean>('has_ai_api_key', { account });
}

export async function setAiApiKey(account: string, secret: string): Promise<void> {
  return invoke<void>('set_ai_api_key', { account, secret });
}

export async function deleteAiApiKey(account: string): Promise<void> {
  return invoke<void>('delete_ai_api_key', { account });
}

export async function testMcpReadNode(nodeId: string): Promise<unknown> {
  return invoke<unknown>('test_mcp_read_node', { nodeId });
}

export async function loadCanvasState(): Promise<CanvasViewState> {
  return invoke<CanvasViewState>('load_canvas_state');
}

export async function saveCanvasState(canvas: CanvasViewState): Promise<void> {
  return invoke<void>('save_canvas_state', { canvas });
}

export async function validateVault(): Promise<VaultValidationReport> {
  return invoke<VaultValidationReport>('validate_vault');
}

export async function exportVaultJson(): Promise<string> {
  return invoke<string>('export_vault_json');
}
