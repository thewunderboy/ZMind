pub mod ai;
pub mod graph;
pub mod index;
pub mod markdown;
pub mod mcp;
pub mod model;
pub mod personal_os;
pub mod temporal;
pub mod vault;

pub use ai::{
    AiConfig, AiMcpSettings, AiProposal, AiProvider, AiProviderKind, AuditEntry,
    DisabledAiProvider, ExternalMcpServerConfig, McpPolicyConfig, OfflineHeuristicAiProvider,
    ProposalKind, ProposalStatus, ScopedContextBundle, ScopedContextItem,
};
pub use model::{
    BranchComparison, BountyPrereqStatus, BountyTrace, CanvasConnector, CanvasItem,
    CanvasItemKind, CanvasPoint, CanvasStroke, CanvasViewState, CheckpointComparison,
    CheckpointNodeState, CreateBranchRequest, CreateCheckpointRequest, CreateNodeRequest,
    DashboardSnapshot, EdgeOrigin, ForkNodeRequest, GoalProgressItem, GraphEdge, GraphSnapshot,
    LifeAreaDefinition, LifeAreaSummary, MindMapViewState, NexusNode, NodeDiffEntry,
    NodeFrontmatter, NodeGraphAnalysis, NodeSummary, NodeTypeDefinition, Relation,
    RelationMutationRequest, RelationType, ResetCheckpoint, RestoreCheckpointRequest,
    TemporalKind, TemporalMeta, TimelineBranch, TimelineSnapshot, UnlockOperator, UnlockRule,
    UpdateNodeRequest, VaultSnapshot, VaultValidationReport,
};
pub use vault::{VaultError, VaultService};
