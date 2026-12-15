use crate::ai::retrieve_scoped_context;
use crate::vault::VaultService;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    #[allow(dead_code)]
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
}

impl JsonRpcResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

/// Processes one MCP JSON-RPC 2.0 request against `VaultService` under least-privilege policy.
/// Returns `None` for notifications that carry no `id`.
pub fn handle_mcp_request(
    svc: &mut VaultService,
    actor: &str,
    req: JsonRpcRequest,
) -> Option<JsonRpcResponse> {
    let id = req.id?;

    let resp = match req.method.as_str() {
        "initialize" => {
            let client_version = req
                .params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-11-25");
            JsonRpcResponse::ok(
                id,
                json!({
                    "protocolVersion": client_version,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "nexus-mcp",
                        "version": "0.1.0"
                    }
                }),
            )
        }
        "ping" => JsonRpcResponse::ok(id, json!({})),
        "tools/list" => JsonRpcResponse::ok(
            id,
            json!({
                "tools": [
                    {
                        "name": "search_nodes",
                        "description": "Search authorized NEXUS vault nodes using FTS5 under least-privilege scope rules.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "query": { "type": "string" },
                                "limit": { "type": "integer", "minimum": 1, "maximum": 25 }
                            },
                            "required": ["query"]
                        }
                    },
                    {
                        "name": "read_node",
                        "description": "Read a single authorized node by ULID within policy character budget.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "node_id": { "type": "string" }
                            },
                            "required": ["node_id"]
                        }
                    },
                    {
                        "name": "query_relationships",
                        "description": "Retrieve bounded k-hop graph neighborhood around an authorized node.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "node_id": { "type": "string" },
                                "depth": { "type": "integer", "minimum": 1, "maximum": 2 }
                            },
                            "required": ["node_id"]
                        }
                    },
                    {
                        "name": "inspect_timeline",
                        "description": "List authorized timeline events and milestones on a branch.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "branch_id": { "type": "string" }
                            }
                        }
                    },
                    {
                        "name": "list_blocked_goals",
                        "description": "List authorized goals, missions, or Bounties currently blocked by prerequisites.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {}
                        }
                    }
                ]
            }),
        ),
        "tools/call" => handle_tool_call(svc, actor, id, &req.params),
        "resources/list" => {
            let policy = svc.ai_mcp_settings().mcp.clone();
            if !policy.enabled {
                let _ = svc.append_audit(
                    actor,
                    "resources/list",
                    vec![],
                    false,
                    "MCP server disabled",
                    0,
                );
                JsonRpcResponse::err(id, -32001, "MCP server access is disabled in vault policy")
            } else {
                let authorized = svc.authorized_node_summaries();
                let resources: Vec<Value> = authorized
                    .iter()
                    .take(policy.max_nodes_per_query)
                    .map(|n| {
                        json!({
                            "uri": format!("nexus://node/{}", n.id),
                            "name": n.title,
                            "mimeType": "text/markdown"
                        })
                    })
                    .collect();
                let payload = json!({ "resources": resources });
                let _ = svc.append_audit(
                    actor,
                    "resources/list",
                    authorized.iter().map(|n| n.id.clone()).collect(),
                    true,
                    "Listed authorized resources",
                    payload.to_string().len(),
                );
                JsonRpcResponse::ok(id, payload)
            }
        }
        "resources/read" => handle_resource_read(svc, actor, id, &req.params),
        other => JsonRpcResponse::err(id, -32601, format!("Method not found: {other}")),
    };

    Some(resp)
}

fn tool_ok(id: Value, payload: Value) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({
            "content": [
                {
                    "type": "text",
                    "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                }
            ],
            "isError": false
        }),
    )
}

fn tool_err(id: Value, message: impl Into<String>) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({
            "content": [
                {
                    "type": "text",
                    "text": message.into()
                }
            ],
            "isError": true
        }),
    )
}

fn handle_tool_call(
    svc: &mut VaultService,
    actor: &str,
    id: Value,
    params: &Value,
) -> JsonRpcResponse {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let policy = svc.ai_mcp_settings().mcp.clone();

    if !policy.enabled {
        let _ = svc.append_audit(
            actor,
            &format!("tool:{name}"),
            vec![],
            false,
            "MCP disabled by policy",
            0,
        );
        return tool_err(id, "ACCESS_DENIED: MCP server is disabled in NEXUS settings.");
    }

    match name {
        "search_nodes" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10)
                .min(policy.max_nodes_per_query as u64) as usize;
            match svc.mcp_search_authorized(query, limit) {
                Ok(hits) => {
                    let ids: Vec<String> = hits.iter().map(|n| n.id.clone()).collect();
                    let payload = json!({ "nodes": hits });
                    let _ = svc.append_audit(
                        actor,
                        "tool:search_nodes",
                        ids,
                        true,
                        &format!("query={query}"),
                        payload.to_string().len(),
                    );
                    tool_ok(id, payload)
                }
                Err(err) => {
                    let _ = svc.append_audit(actor, "tool:search_nodes", vec![], false, &err, 0);
                    tool_err(id, err)
                }
            }
        }
        "read_node" => {
            let Some(node_id) = args.get("node_id").and_then(|v| v.as_str()) else {
                return tool_err(id, "Missing required argument: node_id");
            };
            match svc.mcp_read_authorized_node(node_id) {
                Ok(bundle) => {
                    let payload = serde_json::to_value(&bundle).unwrap_or_default();
                    let _ = svc.append_audit(
                        actor,
                        "tool:read_node",
                        vec![node_id.to_string()],
                        true,
                        "Authorized node read",
                        bundle.total_chars,
                    );
                    tool_ok(id, payload)
                }
                Err(err) => {
                    let _ = svc.append_audit(
                        actor,
                        "tool:read_node",
                        vec![node_id.to_string()],
                        false,
                        &err,
                        0,
                    );
                    tool_err(id, format!("ACCESS_DENIED: {err}"))
                }
            }
        }
        "query_relationships" => {
            let Some(node_id) = args.get("node_id").and_then(|v| v.as_str()) else {
                return tool_err(id, "Missing required argument: node_id");
            };
            let depth = args
                .get("depth")
                .and_then(|v| v.as_u64())
                .unwrap_or(1)
                .clamp(1, 2) as usize;
            let (nodes, edges) = svc.raw_nodes_and_edges();
            match retrieve_scoped_context(node_id, nodes, &edges, &policy, depth, true) {
                Ok(bundle) => {
                    let ids: Vec<String> = bundle.items.iter().map(|i| i.id.clone()).collect();
                    let payload = serde_json::to_value(&bundle).unwrap_or_default();
                    let _ = svc.append_audit(
                        actor,
                        "tool:query_relationships",
                        ids,
                        true,
                        &format!("depth={depth}"),
                        bundle.total_chars,
                    );
                    tool_ok(id, payload)
                }
                Err(err) => {
                    let _ = svc.append_audit(
                        actor,
                        "tool:query_relationships",
                        vec![node_id.to_string()],
                        false,
                        &err,
                        0,
                    );
                    tool_err(id, format!("ACCESS_DENIED: {err}"))
                }
            }
        }
        "inspect_timeline" => {
            let branch_id = args
                .get("branch_id")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let items = svc.mcp_inspect_timeline(branch_id);
            let ids: Vec<String> = items.iter().map(|n| n.id.clone()).collect();
            let payload = json!({ "branchId": branch_id, "items": items });
            let _ = svc.append_audit(
                actor,
                "tool:inspect_timeline",
                ids,
                true,
                &format!("branch={branch_id}"),
                payload.to_string().len(),
            );
            tool_ok(id, payload)
        }
        "list_blocked_goals" => {
            let blocked = svc.mcp_list_blocked_goals();
            let ids: Vec<String> = blocked.iter().map(|b| b.node.id.clone()).collect();
            let payload = json!({ "blocked": blocked });
            let _ = svc.append_audit(
                actor,
                "tool:list_blocked_goals",
                ids,
                true,
                "Listed authorized blocked goals",
                payload.to_string().len(),
            );
            tool_ok(id, payload)
        }
        unknown => {
            let _ = svc.append_audit(
                actor,
                &format!("tool:{unknown}"),
                vec![],
                false,
                "Unknown tool",
                0,
            );
            tool_err(id, format!("Unknown tool: {unknown}"))
        }
    }
}

fn handle_resource_read(
    svc: &mut VaultService,
    actor: &str,
    id: Value,
    params: &Value,
) -> JsonRpcResponse {
    let uri = params
        .get("uri")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let Some(node_id) = uri.strip_prefix("nexus://node/") else {
        return JsonRpcResponse::err(id, -32602, "Invalid resource URI; expected nexus://node/<id>");
    };

    match svc.mcp_read_authorized_node(node_id) {
        Ok(bundle) => {
            let text = serde_json::to_string_pretty(&bundle).unwrap_or_default();
            let _ = svc.append_audit(
                actor,
                "resources/read",
                vec![node_id.to_string()],
                true,
                "Authorized resource read",
                text.len(),
            );
            JsonRpcResponse::ok(
                id,
                json!({
                    "contents": [
                        {
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text
                        }
                    ]
                }),
            )
        }
        Err(err) => {
            let _ = svc.append_audit(
                actor,
                "resources/read",
                vec![node_id.to_string()],
                false,
                &err,
                0,
            );
            JsonRpcResponse::err(id, -32001, format!("ACCESS_DENIED: {err}"))
        }
    }
}
