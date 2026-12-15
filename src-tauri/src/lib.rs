use nexus_core::{
    AiMcpSettings, AiProposal, AuditEntry, BountyTrace, BranchComparison, CanvasViewState,
    CheckpointComparison, CreateBranchRequest, CreateCheckpointRequest, CreateNodeRequest,
    DashboardSnapshot, ForkNodeRequest, GraphSnapshot, LifeAreaDefinition, MindMapViewState,
    NodeGraphAnalysis, NodeSummary, NodeTypeDefinition, RelationMutationRequest, ResetCheckpoint,
    RestoreCheckpointRequest, ScopedContextBundle, TimelineBranch, TimelineSnapshot,
    UpdateNodeRequest, VaultService, VaultSnapshot, VaultValidationReport,
};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    vault: Arc<Mutex<Option<VaultService>>>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    suppress_until: Arc<Mutex<Instant>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            vault: Arc::new(Mutex::new(None)),
            watcher: Mutex::new(None),
            suppress_until: Arc::new(Mutex::new(Instant::now())),
        }
    }
}

fn mark_internal_write(suppress: &Arc<Mutex<Instant>>) {
    if let Ok(mut guard) = suppress.lock() {
        *guard = Instant::now() + Duration::from_millis(350);
    }
}

fn should_ignore_path(path: &Path) -> bool {
    path.components().any(|c| {
        let name = c.as_os_str().to_string_lossy();
        name == ".nexus" || name == ".git" || name == ".obsidian"
    })
}

fn start_watcher(
    app: AppHandle,
    vault_path: &Path,
    vault_arc: Arc<Mutex<Option<VaultService>>>,
    suppress_arc: Arc<Mutex<Instant>>,
) -> Result<RecommendedWatcher, String> {
    let mut watcher = RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            let Ok(event) = res else { return };
            let relevant_kind = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            );
            if !relevant_kind {
                return;
            }
            let touches_md = event
                .paths
                .iter()
                .any(|p| !should_ignore_path(p) && p.extension().and_then(|s| s.to_str()) == Some("md"));
            if !touches_md {
                return;
            }
            if let Ok(until) = suppress_arc.lock() {
                if Instant::now() < *until {
                    return;
                }
            }

            if let Ok(mut guard) = vault_arc.lock() {
                if let Some(svc) = guard.as_mut() {
                    if let Ok(snap) = svc.reload_from_disk() {
                        let _ = app.emit("vault://reloaded", snap);
                    }
                }
            }
        },
        Config::default(),
    )
    .map_err(|e| e.to_string())?;

    watcher
        .watch(vault_path, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}

#[tauri::command]
fn get_default_vault_path(app: AppHandle) -> Result<String, String> {
    let base = app
        .path()
        .document_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    Ok(base.join("NEXUS-Vault").to_string_lossy().to_string())
}

#[tauri::command]
fn open_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    vault_path: String,
) -> Result<VaultSnapshot, String> {
    let path = PathBuf::from(vault_path.trim());
    let (service, rebuilt) = VaultService::open_or_init(&path).map_err(|e| e.to_string())?;
    let snapshot = service.snapshot(rebuilt);

    {
        let mut vault_guard = state.vault.lock().map_err(|e| e.to_string())?;
        *vault_guard = Some(service);
    }

    let watcher = start_watcher(
        app,
        &path,
        Arc::clone(&state.vault),
        Arc::clone(&state.suppress_until),
    )?;
    {
        let mut watcher_guard = state.watcher.lock().map_err(|e| e.to_string())?;
        *watcher_guard = Some(watcher);
    }

    Ok(snapshot)
}

#[tauri::command]
fn reload_vault(state: State<'_, AppState>) -> Result<VaultSnapshot, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.reload_from_disk().map_err(|e| e.to_string())
}

#[tauri::command]
fn create_node(
    state: State<'_, AppState>,
    request: CreateNodeRequest,
) -> Result<NodeSummary, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.create_node(request).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn update_node(
    state: State<'_, AppState>,
    request: UpdateNodeRequest,
) -> Result<NodeSummary, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.update_node(request).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn delete_subtree(
    state: State<'_, AppState>,
    target_id: String,
) -> Result<Vec<NodeSummary>, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.delete_subtree(&target_id).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn restore_nodes(
    state: State<'_, AppState>,
    nodes: Vec<NodeSummary>,
    parent_id: String,
) -> Result<Vec<NodeSummary>, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc
        .restore_nodes(nodes, &parent_id)
        .map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn save_view_state(
    state: State<'_, AppState>,
    view_state: MindMapViewState,
) -> Result<(), String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.save_view_state(view_state).map_err(|e| e.to_string())
}

#[tauri::command]
fn search_nodes(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<NodeSummary>, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.search(&query, limit.unwrap_or(25))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_graph_snapshot(state: State<'_, AppState>) -> Result<GraphSnapshot, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    Ok(svc.graph_snapshot())
}

#[tauri::command]
fn analyze_node_graph(
    state: State<'_, AppState>,
    node_id: String,
) -> Result<NodeGraphAnalysis, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.analyze_node_graph(&node_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_relation(
    state: State<'_, AppState>,
    request: RelationMutationRequest,
) -> Result<NodeSummary, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.add_relation(request).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn remove_relation(
    state: State<'_, AppState>,
    request: RelationMutationRequest,
) -> Result<NodeSummary, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.remove_relation(request).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn find_similar_nodes(
    state: State<'_, AppState>,
    title: String,
    exclude_id: Option<String>,
) -> Result<Vec<NodeSummary>, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    Ok(svc.find_similar_nodes(&title, exclude_id.as_deref()))
}

#[tauri::command]
fn get_timeline_snapshot(state: State<'_, AppState>) -> Result<TimelineSnapshot, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    Ok(svc.timeline_snapshot())
}

#[tauri::command]
fn create_timeline_branch(
    state: State<'_, AppState>,
    request: CreateBranchRequest,
) -> Result<TimelineBranch, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.create_timeline_branch(request).map_err(|e| e.to_string())
}

#[tauri::command]
fn fork_hypothetical_node(
    state: State<'_, AppState>,
    request: ForkNodeRequest,
) -> Result<NodeSummary, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc
        .fork_hypothetical_node(request)
        .map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn create_reset_checkpoint(
    state: State<'_, AppState>,
    request: CreateCheckpointRequest,
) -> Result<ResetCheckpoint, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.create_reset_checkpoint(request)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_reset_checkpoint(
    state: State<'_, AppState>,
    request: RestoreCheckpointRequest,
) -> Result<TimelineSnapshot, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc
        .restore_reset_checkpoint(request)
        .map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn compare_timeline_branches(
    state: State<'_, AppState>,
    base_branch_id: String,
    compare_branch_id: String,
) -> Result<BranchComparison, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.compare_timeline_branches(&base_branch_id, &compare_branch_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn compare_reset_checkpoint(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> Result<CheckpointComparison, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.compare_reset_checkpoint(&checkpoint_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_dashboard_snapshot(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    Ok(svc.dashboard_snapshot())
}

#[tauri::command]
fn trace_bounty(
    state: State<'_, AppState>,
    bounty_id: String,
) -> Result<BountyTrace, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.trace_bounty(&bounty_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn register_node_type(
    state: State<'_, AppState>,
    definition: NodeTypeDefinition,
) -> Result<Vec<NodeTypeDefinition>, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.register_node_type(definition).map_err(|e| e.to_string())
}

#[tauri::command]
fn register_life_area(
    state: State<'_, AppState>,
    definition: LifeAreaDefinition,
) -> Result<Vec<LifeAreaDefinition>, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.register_life_area(definition).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_ai_mcp_settings(state: State<'_, AppState>) -> Result<AiMcpSettings, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    Ok(svc.ai_mcp_settings().clone())
}

#[tauri::command]
fn save_ai_mcp_settings(
    state: State<'_, AppState>,
    settings: AiMcpSettings,
) -> Result<AiMcpSettings, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.save_ai_mcp_settings(settings)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn retrieve_scoped_context(
    state: State<'_, AppState>,
    node_id: String,
    depth: Option<usize>,
    enforce_policy: Option<bool>,
) -> Result<ScopedContextBundle, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.retrieve_context_for_node(&node_id, depth.unwrap_or(1), enforce_policy.unwrap_or(true))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn generate_ai_suggestions(
    state: State<'_, AppState>,
    focus_node_id: String,
) -> Result<Vec<AiProposal>, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.generate_ai_suggestions(&focus_node_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_proposals(state: State<'_, AppState>) -> Result<Vec<AiProposal>, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.list_proposals().map_err(|e| e.to_string())
}

#[tauri::command]
fn approve_proposal(
    state: State<'_, AppState>,
    proposal_id: String,
) -> Result<AiProposal, String> {
    mark_internal_write(&state.suppress_until);
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let out = svc.approve_proposal(&proposal_id).map_err(|e| e.to_string())?;
    mark_internal_write(&state.suppress_until);
    Ok(out)
}

#[tauri::command]
fn reject_proposal(
    state: State<'_, AppState>,
    proposal_id: String,
) -> Result<AiProposal, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.reject_proposal(&proposal_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_audit_logs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<AuditEntry>, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.list_audit_logs(limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn has_ai_api_key(account: String) -> Result<bool, String> {
    let acct = account.trim();
    if acct.is_empty() {
        return Ok(false);
    }
    let output = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", "com.zmind.nexus.ai", "-a", acct])
        .output()
        .map_err(|e| e.to_string())?;
    Ok(output.status.success())
}

#[tauri::command]
fn set_ai_api_key(account: String, secret: String) -> Result<(), String> {
    let acct = account.trim();
    if acct.is_empty() || secret.trim().is_empty() {
        return Err("Account and secret are required".to_string());
    }
    let escaped_acct = acct.replace('"', "");
    let escaped_secret = secret.trim().replace('"', "\\\"");
    let mut child = Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        writeln!(
            stdin,
            "add-generic-password -U -s \"com.zmind.nexus.ai\" -a \"{}\" -w \"{}\"",
            escaped_acct, escaped_secret
        )
        .map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(())
}

#[tauri::command]
fn delete_ai_api_key(account: String) -> Result<(), String> {
    let acct = account.trim();
    if acct.is_empty() {
        return Ok(());
    }
    let _ = Command::new("/usr/bin/security")
        .args(["delete-generic-password", "-s", "com.zmind.nexus.ai", "-a", acct])
        .output();
    Ok(())
}

#[tauri::command]
fn test_mcp_read_node(
    state: State<'_, AppState>,
    node_id: String,
) -> Result<serde_json::Value, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    let resp = nexus_core::mcp::handle_mcp_request(
        svc,
        "in_app_mcp_simulator",
        nexus_core::mcp::JsonRpcRequest {
            jsonrpc: Some("2.0".to_string()),
            id: Some(serde_json::json!(1)),
            method: "tools/call".to_string(),
            params: serde_json::json!({
                "name": "read_node",
                "arguments": { "node_id": node_id }
            }),
        },
    );
    Ok(serde_json::to_value(resp).unwrap_or_default())
}

#[tauri::command]
fn load_canvas_state(state: State<'_, AppState>) -> Result<CanvasViewState, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.load_canvas_state().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_canvas_state(state: State<'_, AppState>, canvas: CanvasViewState) -> Result<(), String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.save_canvas_state(&canvas).map_err(|e| e.to_string())
}

#[tauri::command]
fn validate_vault(state: State<'_, AppState>) -> Result<VaultValidationReport, String> {
    let mut guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_mut().ok_or("No vault is currently open")?;
    svc.validate_vault().map_err(|e| e.to_string())
}

#[tauri::command]
fn export_vault_json(state: State<'_, AppState>) -> Result<String, String> {
    let guard = state.vault.lock().map_err(|e| e.to_string())?;
    let svc = guard.as_ref().ok_or("No vault is currently open")?;
    svc.export_vault_json().map_err(|e| e.to_string())
}

fn build_native_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let app_menu = SubmenuBuilder::new(app, "NEXUS")
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    let open_vault_item = MenuItemBuilder::with_id("file_open_vault", "Open / Switch Vault…")
        .accelerator("CmdOrCtrl+O")
        .build(app)?;
    let validate_item =
        MenuItemBuilder::with_id("file_validate_vault", "Validate Vault & Rebuild Index")
            .build(app)?;
    let export_item =
        MenuItemBuilder::with_id("file_export_vault", "Export Portable JSON Backup…")
            .build(app)?;

    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&open_vault_item)
        .separator()
        .item(&validate_item)
        .item(&export_item)
        .separator()
        .close_window()
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let view_mindmap = MenuItemBuilder::with_id("view_mindmap", "Mind Map")
        .accelerator("CmdOrCtrl+1")
        .build(app)?;
    let view_graph = MenuItemBuilder::with_id("view_graph", "Knowledge Graph")
        .accelerator("CmdOrCtrl+2")
        .build(app)?;
    let view_timeline = MenuItemBuilder::with_id("view_timeline", "Timeline")
        .accelerator("CmdOrCtrl+3")
        .build(app)?;
    let view_canvas = MenuItemBuilder::with_id("view_canvas", "Freeform Canvas")
        .accelerator("CmdOrCtrl+4")
        .build(app)?;
    let view_dashboard = MenuItemBuilder::with_id("view_dashboard", "Mission Control Dashboard")
        .accelerator("CmdOrCtrl+5")
        .build(app)?;
    let view_aimcp = MenuItemBuilder::with_id("view_ai_mcp", "AI & MCP")
        .accelerator("CmdOrCtrl+6")
        .build(app)?;

    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&view_mindmap)
        .item(&view_graph)
        .item(&view_timeline)
        .item(&view_canvas)
        .item(&view_dashboard)
        .item(&view_aimcp)
        .separator()
        .fullscreen()
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .bring_all_to_front()
        .build()?;

    MenuBuilder::new(app)
        .items(&[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu])
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            let menu = build_native_menu(app.handle())?;
            app.set_menu(menu)?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            let _ = app.emit("menu://action", event.id().as_ref());
        })
        .invoke_handler(tauri::generate_handler![
            get_default_vault_path,
            open_vault,
            reload_vault,
            create_node,
            update_node,
            delete_subtree,
            restore_nodes,
            save_view_state,
            search_nodes,
            get_graph_snapshot,
            analyze_node_graph,
            add_relation,
            remove_relation,
            find_similar_nodes,
            get_timeline_snapshot,
            create_timeline_branch,
            fork_hypothetical_node,
            create_reset_checkpoint,
            restore_reset_checkpoint,
            compare_timeline_branches,
            compare_reset_checkpoint,
            get_dashboard_snapshot,
            trace_bounty,
            register_node_type,
            register_life_area,
            get_ai_mcp_settings,
            save_ai_mcp_settings,
            retrieve_scoped_context,
            generate_ai_suggestions,
            list_proposals,
            approve_proposal,
            reject_proposal,
            list_audit_logs,
            has_ai_api_key,
            set_ai_api_key,
            delete_ai_api_key,
            test_mcp_read_node,
            load_canvas_state,
            save_canvas_state,
            validate_vault,
            export_vault_json,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NEXUS");
}
