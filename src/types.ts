export interface SystemMetrics {
  cpu_usage: number;
  total_memory: number;
  used_memory: number;
  total_rx: number;
  total_tx: number;
  rx_speed: number;
  tx_speed: number;
  battery_available: boolean;
  battery_level: number;
  is_charging: boolean;
}

export interface HudOverview {
  app_version: string;
  metrics: SystemMetrics;
  active_tasks: number;
  mcp_online: boolean;
  mcp_url: string;
  config_dir: string;
  token_file: string;
}

export interface ProcessInfo {
  pid: number;
  name: string;
  cpu_usage: number;
  memory_bytes: number;
  start_time: number;
  exe_path: string;
}

export interface ListeningPort {
  port: number;
  local_addr: string;
  protocol: string;
  pid: number;
  process_name: string;
  start_time: number;
}

export interface KillResult {
  killed: boolean;
  access_denied: boolean;
  message: string;
}

export type TaskStatus = "open" | "doing" | "done";

export interface Task {
  id: number;
  title: string;
  status: TaskStatus;
  priority: number; // 0=low, 1=med, 2=high
  shortcut_id: string | null;
  created_at: number;
  updated_at: number;
}

export type ShortcutKind = "folder" | "app" | "url" | "command";

export interface ShortcutEntry {
  id: string;
  label: string;
  kind: ShortcutKind;
  description: string;
  program: string;
  args: string[];
  cwd: string | null;
  requires_confirm: boolean;
}

export interface ApprovalRequest {
  id: string;
  source: string;
  title: string;
  detail: string;
  risk: string;
  ttl_secs: number;
  expires_at_ms: number;
}

export interface AuditEntry {
  id: number;
  source: string;
  action_name: string;
  payload: string | null;
  outcome: string;
  created_at: number;
}

export interface McpSetupInfo {
  online: boolean;
  url: string;
  token: string;
  exe_path: string;
  config_dir: string;
  claude_code_cmd: string;
  codex_toml: string;
  claude_desktop_json: string;
  gemini_cli_json: string;
}

export interface OllamaStatus {
  installed: boolean;
  running: boolean;
  models: string[];
  error: string | null;
}

export interface AiActionPreview {
  action_type: string;
  summary: string;
  executed: boolean;
  requires_confirm: boolean;
  payload: Record<string, unknown>;
}

export interface LocalAiReply {
  model: string;
  reply: string;
  action: AiActionPreview | null;
}

export interface NowPlaying {
  title: string;
  artist: string;
  source_app: string;
  is_playing: boolean;
}

export type ProcessSortField = "cpu" | "memory" | "name" | "pid";

export type PaletteTab = "shortcuts" | "ports" | "processes" | "tasks" | "ai";
