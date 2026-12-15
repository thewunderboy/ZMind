export interface Relation {
  to: string;
  type: string;
  required: boolean;
  note?: string | null;
}

export type TemporalKind =
  | 'historical_fact'
  | 'current_state'
  | 'scheduled'
  | 'planned'
  | 'hypothetical'
  | 'prediction'
  | 'outcome';

export interface TemporalMeta {
  kind: TemporalKind;
  branch_id: string;
  start_at?: string | null;
  end_at?: string | null;
  due_at?: string | null;
  confidence?: number | null;
  checkpoint_id?: string | null;
  ai_generated?: boolean;
}

export type UnlockOperator = 'all' | 'any';

export interface UnlockRule {
  operator: UnlockOperator;
}

export interface NodeSummary {
  id: string;
  nodeType: string;
  title: string;
  status: string;
  priority?: string | null;
  lifeArea?: string | null;
  tags: string[];
  relations: Relation[];
  temporal?: TemporalMeta | null;
  unlockRule?: UnlockRule | null;
  properties?: Record<string, unknown>;
  body: string;
  relativePath: string;
  contentHash: string;
  createdAt: string;
  updatedAt: string;
}

export interface MindMapViewState {
  rootId: string;
  collapsedIds: string[];
  childOrder: Record<string, string[]>;
  branchColors: Record<string, string>;
  zoom: number;
  panX: number;
  panY: number;
}

export interface VaultSnapshot {
  vaultPath: string;
  vaultName: string;
  rootId: string;
  nodes: NodeSummary[];
  viewState: MindMapViewState;
  rebuiltFromMarkdown: boolean;
}

export interface CreateNodeRequest {
  parentId?: string;
  insertAfterId?: string;
  title: string;
  nodeType?: string;
  lifeArea?: string;
  priority?: string;
  body?: string;
  temporal?: TemporalMeta | null;
  unlockRule?: UnlockRule | null;
}

export interface UpdateNodeRequest {
  id: string;
  title?: string;
  body?: string;
  status?: string;
  nodeType?: string;
  priority?: string;
  lifeArea?: string;
  tags?: string[];
  temporal?: TemporalMeta | null;
  unlockRule?: UnlockRule | null;
  properties?: Record<string, unknown>;
  expectedHash?: string;
}

export type EdgeOrigin = 'frontmatter' | 'wiki_link';

export interface GraphEdge {
  sourceId: string;
  targetId: string;
  relType: string;
  required: boolean;
  note?: string | null;
  origin: EdgeOrigin;
}

export interface GraphSnapshot {
  rootId: string;
  nodes: NodeSummary[];
  edges: GraphEdge[];
  orphanIds: string[];
  sharedNodeIds: string[];
}

export interface NodeGraphAnalysis {
  nodeId: string;
  outgoing: GraphEdge[];
  backlinks: GraphEdge[];
  pathsToRoot: string[][];
  prerequisiteIds: string[];
  downstreamIds: string[];
  parentIds: string[];
  isOrphan: boolean;
}

export interface RelationMutationRequest {
  sourceId: string;
  targetId: string;
  relType: string;
  required?: boolean;
  note?: string;
}

export interface TimelineBranch {
  id: string;
  name: string;
  parentBranchId?: string | null;
  forkNodeId?: string | null;
  resetLineId?: string | null;
  description?: string | null;
  isHypothetical: boolean;
  createdAt: string;
}

export interface CheckpointNodeState {
  nodeId: string;
  title: string;
  status: string;
  temporalKind?: TemporalKind | null;
  branchId: string;
  dueAt?: string | null;
  startAt?: string | null;
  contentHash: string;
}

export interface ResetCheckpoint {
  id: string;
  label: string;
  branchId: string;
  createdAt: string;
  notes?: string | null;
  nodeStates: CheckpointNodeState[];
}

export interface TimelineSnapshot {
  rootId: string;
  branches: TimelineBranch[];
  checkpoints: ResetCheckpoint[];
  items: NodeSummary[];
  edges: GraphEdge[];
}

export interface NodeDiffEntry {
  nodeId: string;
  title: string;
  changeKind: string;
  baselineSummary: string;
  targetSummary: string;
}

export interface BranchComparison {
  baseBranchId: string;
  compareBranchId: string;
  immutableHistoryCount: number;
  baseOnlyNodes: NodeSummary[];
  compareOnlyNodes: NodeSummary[];
  alternativePairs: NodeDiffEntry[];
}

export interface CheckpointComparison {
  checkpointId: string;
  checkpointLabel: string;
  branchId: string;
  diffs: NodeDiffEntry[];
  completedOutcomes: NodeSummary[];
  unchangedCount: number;
}

export interface NodeTypeDefinition {
  id: string;
  label: string;
  color: string;
  description?: string | null;
  isCustom: boolean;
}

export interface LifeAreaDefinition {
  id: string;
  label: string;
  color: string;
  description?: string | null;
}

export interface BountyPrereqStatus {
  nodeId: string;
  title: string;
  nodeType: string;
  status: string;
  lifeArea?: string | null;
  required: boolean;
  isSatisfied: boolean;
  depth: number;
  relType: string;
}

export interface BountyTrace {
  bounty: NodeSummary;
  operator: UnlockOperator;
  isEligible: boolean;
  mandatoryTotal: number;
  mandatorySatisfied: number;
  optionalTotal: number;
  optionalSatisfied: number;
  progressPercent: number;
  prerequisites: BountyPrereqStatus[];
  relatedLifeAreas: string[];
  blockedByIds: string[];
}

export interface GoalProgressItem {
  node: NodeSummary;
  completedChildren: number;
  totalChildren: number;
  progressPercent: number;
  isBlocked: boolean;
  blockedByTitles: string[];
}

export interface LifeAreaSummary {
  area: LifeAreaDefinition;
  totalNodes: number;
  activeGoals: number;
  completedNodes: number;
  bountyCount: number;
}

export interface DashboardSnapshot {
  lifeAreas: LifeAreaSummary[];
  nodeTypes: NodeTypeDefinition[];
  visionsAndMissions: NodeSummary[];
  goalProgress: GoalProgressItem[];
  upcomingMilestones: NodeSummary[];
  blockedItems: GoalProgressItem[];
  bounties: BountyTrace[];
  nextActions: NodeSummary[];
  unresolvedProblems: NodeSummary[];
  recentlyModified: NodeSummary[];
}

export type AiProviderKind = 'disabled' | 'offline_heuristic' | 'open_ai_compatible';

export interface AiConfig {
  providerKind: AiProviderKind;
  endpointUrl?: string | null;
  model?: string | null;
  keychainAccount?: string | null;
  contextBudgetChars: number;
}

export interface ExternalMcpServerConfig {
  id: string;
  name: string;
  command: string;
  args: string[];
  enabled: boolean;
  requireConfirmation: boolean;
}

export interface McpPolicyConfig {
  enabled: boolean;
  readOnly: boolean;
  allowedLifeAreas: string[];
  deniedLifeAreas: string[];
  deniedTags: string[];
  allowedNodeIds: string[];
  allowUnassignedTopics: boolean;
  maxNodesPerQuery: number;
  maxContextChars: number;
  externalMcpServers: ExternalMcpServerConfig[];
}

export interface AiMcpSettings {
  ai: AiConfig;
  mcp: McpPolicyConfig;
}

export interface AuditEntry {
  id: string;
  timestamp: string;
  actor: string;
  action: string;
  targetIds: string[];
  allowed: boolean;
  reason: string;
  charsReturned: number;
}

export type ProposalKind = 'create_node' | 'add_relation' | 'update_node';
export type ProposalStatus = 'pending' | 'approved' | 'rejected';

export interface AiProposal {
  id: string;
  createdAt: string;
  provider: string;
  rationale: string;
  kind: ProposalKind;
  status: ProposalStatus;
  sourceNodeIds: string[];
  createNode?: CreateNodeRequest | null;
  addRelation?: RelationMutationRequest | null;
  updateNode?: UpdateNodeRequest | null;
}

export interface ScopedContextItem {
  id: string;
  title: string;
  nodeType: string;
  status: string;
  lifeArea?: string | null;
  tags: string[];
  excerpt: string;
  hopDistance: number;
}

export interface ScopedContextBundle {
  seedId: string;
  items: ScopedContextItem[];
  edges: GraphEdge[];
  totalChars: number;
  truncated: boolean;
  deniedNeighborCount: number;
}

export type CanvasItemKind = 'node' | 'sticky' | 'rect' | 'diamond' | 'text';

export interface CanvasItem {
  id: string;
  kind: CanvasItemKind;
  nodeId?: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  text?: string | null;
  color?: string | null;
}

export interface CanvasConnector {
  id: string;
  fromItemId: string;
  toItemId: string;
  label?: string | null;
  color?: string | null;
}

export interface CanvasPoint {
  x: number;
  y: number;
}

export interface CanvasStroke {
  id: string;
  color: string;
  width: number;
  points: CanvasPoint[];
}

export interface CanvasViewState {
  items: CanvasItem[];
  connectors: CanvasConnector[];
  strokes: CanvasStroke[];
  zoom: number;
  panX: number;
  panY: number;
}

export interface VaultValidationReport {
  totalNodes: number;
  totalEdges: number;
  orphanCount: number;
  danglingRelations: string[];
  duplicateTitleGroups: string[][];
  sqliteRebuilt: boolean;
}

export type UndoEntry =
  | {
      kind: 'create';
      createdId: string;
      parentId: string;
    }
  | {
      kind: 'update';
      nodeId: string;
      before: { title: string; body: string; status: string; tags: string[] };
      after: { title: string; body: string; status: string; tags: string[] };
    }
  | {
      kind: 'delete';
      parentId: string;
      deletedNodes: NodeSummary[];
    };
