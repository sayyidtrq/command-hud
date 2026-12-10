import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ApprovalRequest,
  AuditEntry,
  HudOverview,
  KillResult,
  ListeningPort,
  LocalAiReply,
  McpSetupInfo,
  NowPlaying,
  OllamaStatus,
  PaletteTab,
  ProcessInfo,
  ProcessSortField,
  ShortcutEntry,
  SystemMetrics,
  Task,
  TaskStatus,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const MOCK_METRICS: SystemMetrics = {
  cpu_usage: 18.4,
  total_memory: 16 * 1024 * 1024 * 1024,
  used_memory: 9.8 * 1024 * 1024 * 1024,
  total_rx: 0,
  total_tx: 0,
  rx_speed: 1_450_000,
  tx_speed: 180_000,
  battery_available: true,
  battery_level: 84,
  is_charging: true,
};

let mockTasks: Task[] = [
  {
    id: 1,
    title: "Wire MCP token into Claude Code",
    status: "doing",
    priority: 2,
    shortcut_id: null,
    created_at: Date.now() - 300_000,
    updated_at: Date.now() - 300_000,
  },
  {
    id: 2,
    title: "Add personal WSL shortcuts to shortcuts.toml",
    status: "open",
    priority: 1,
    shortcut_id: null,
    created_at: Date.now() - 120_000,
    updated_at: Date.now() - 120_000,
  },
];

export const api = {
  async getHudOverview(): Promise<HudOverview> {
    if (!isTauriRuntime()) {
      return {
        app_version: "0.2.0",
        metrics: MOCK_METRICS,
        active_tasks: mockTasks.filter((t) => t.status !== "done").length,
        mcp_online: true,
        mcp_url: "http://127.0.0.1:47821/mcp",
        config_dir: "%APPDATA%\\CommandHUD",
        token_file: "%APPDATA%\\CommandHUD\\mcp.token",
      };
    }
    return invoke<HudOverview>("get_hud_overview");
  },

  async openPalette(tab?: PaletteTab): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("open_palette", { tab: tab ?? null });
  },

  async hidePalette(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("hide_palette");
  },

  async hidePill(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("hide_pill_cmd");
  },

  async quitApp(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("quit_app_cmd");
  },

  async openReleaseUrl(url: string): Promise<string> {
    if (!isTauriRuntime()) {
      window.open(url, "_blank", "noopener,noreferrer");
      return url;
    }
    return invoke<string>("open_release_url_cmd", { url });
  },

  async listProcesses(
    limit = 40,
    sortBy: ProcessSortField = "cpu",
    descending = true
  ): Promise<ProcessInfo[]> {
    if (!isTauriRuntime()) {
      const mock: ProcessInfo[] = [
        {
          pid: 14820,
          name: "node.exe",
          cpu_usage: 14.2,
          memory_bytes: 412 * 1024 * 1024,
          start_time: 1700000000,
          exe_path: "C:\\Program Files\\nodejs\\node.exe",
        },
        {
          pid: 9412,
          name: "Code.exe",
          cpu_usage: 8.6,
          memory_bytes: 1_240 * 1024 * 1024,
          start_time: 1700000001,
          exe_path: "C:\\Users\\dev\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe",
        },
      ];
      return mock.sort((a, b) => {
        const cmp =
          sortBy === "memory"
            ? a.memory_bytes - b.memory_bytes
            : sortBy === "name"
              ? a.name.toLowerCase().localeCompare(b.name.toLowerCase())
              : sortBy === "pid"
                ? a.pid - b.pid
                : a.cpu_usage - b.cpu_usage;
        return descending ? -cmp : cmp;
      });
    }
    return invoke<ProcessInfo[]>("list_processes_cmd", {
      limit,
      sortBy,
      descending,
    });
  },

  async listPorts(): Promise<ListeningPort[]> {
    if (!isTauriRuntime()) {
      return [
        {
          port: 1420,
          local_addr: "127.0.0.1",
          protocol: "TCP",
          pid: 14820,
          process_name: "node.exe",
          start_time: 1700000000,
        },
        {
          port: 5432,
          local_addr: "127.0.0.1",
          protocol: "TCP",
          pid: 4120,
          process_name: "postgres.exe",
          start_time: 1700000002,
        },
      ];
    }
    return invoke<ListeningPort[]>("list_ports_cmd", {
      portMin: null,
      portMax: null,
    });
  },

  async killProcess(pid: number, startTime: number): Promise<KillResult> {
    if (!isTauriRuntime()) {
      return {
        killed: true,
        access_denied: false,
        message: `[Preview] Terminated PID ${pid}`,
      };
    }
    return invoke<KillResult>("kill_process_cmd", {
      pid,
      startTime,
    });
  },

  async killProcessAdmin(pid: number): Promise<string> {
    if (!isTauriRuntime()) {
      return `[Preview] Elevated kill requested for PID ${pid}`;
    }
    return invoke<string>("kill_process_admin_cmd", { pid });
  },

  async listTasks(): Promise<Task[]> {
    if (!isTauriRuntime()) return [...mockTasks];
    return invoke<Task[]>("list_tasks_cmd", { status: null });
  },

  async addTask(title: string, priority = 1): Promise<Task> {
    if (!isTauriRuntime()) {
      const task: Task = {
        id: Date.now(),
        title,
        status: "open",
        priority,
        shortcut_id: null,
        created_at: Date.now(),
        updated_at: Date.now(),
      };
      mockTasks = [task, ...mockTasks];
      return task;
    }
    return invoke<Task>("add_task_cmd", {
      title,
      priority,
      shortcutId: null,
    });
  },

  async updateTaskStatus(id: number, status: TaskStatus): Promise<Task> {
    if (!isTauriRuntime()) {
      mockTasks = mockTasks.map((t) => (t.id === id ? { ...t, status } : t));
      return mockTasks.find((t) => t.id === id)!;
    }
    return invoke<Task>("update_task_status_cmd", { id, status });
  },

  async deleteTask(id: number): Promise<boolean> {
    if (!isTauriRuntime()) {
      mockTasks = mockTasks.filter((t) => t.id !== id);
      return true;
    }
    return invoke<boolean>("delete_task_cmd", { id });
  },

  async listShortcuts(): Promise<ShortcutEntry[]> {
    if (!isTauriRuntime()) {
      return [
        {
          id: "open-terminal",
          label: "Open Windows Terminal",
          kind: "app",
          description: "Launch a new Windows Terminal window",
          program: "wt.exe",
          args: [],
          cwd: null,
          requires_confirm: false,
        },
        {
          id: "nuke-node",
          label: "Kill All Node Processes",
          kind: "command",
          description: "Force-stop every running node.exe process",
          program: "taskkill.exe",
          args: ["/F", "/IM", "node.exe"],
          cwd: null,
          requires_confirm: true,
        },
      ];
    }
    return invoke<ShortcutEntry[]>("list_shortcuts_cmd");
  },

  async runShortcut(id: string): Promise<string> {
    if (!isTauriRuntime()) return `[Preview] Launched shortcut '${id}'`;
    return invoke<string>("run_shortcut_cmd", { id });
  },

  async upsertShortcut(entry: ShortcutEntry): Promise<ShortcutEntry[]> {
    if (!isTauriRuntime()) return [entry];
    return invoke<ShortcutEntry[]>("upsert_shortcut_cmd", { entry });
  },

  async deleteShortcut(id: string): Promise<ShortcutEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke<ShortcutEntry[]>("delete_shortcut_cmd", { id });
  },

  async openFolderWith(
    id: string,
    target: "explorer" | "vscode" | "terminal"
  ): Promise<string> {
    if (!isTauriRuntime()) return `[Preview] Opened '${id}' in ${target}`;
    return invoke<string>("open_folder_with_cmd", { id, target });
  },

  async openConfigDir(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("open_config_dir_cmd");
  },

  async resolveApproval(id: string, approved: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    return invoke<boolean>("resolve_approval_cmd", { id, approved });
  },

  async listAudit(limit = 20): Promise<AuditEntry[]> {
    if (!isTauriRuntime()) {
      return [
        {
          id: 1,
          source: "mcp",
          action_name: "add_task",
          payload: '{"title":"Preview MCP action"}',
          outcome: "ok",
          created_at: Date.now() - 45_000,
        },
      ];
    }
    return invoke<AuditEntry[]>("list_audit_cmd", { limit });
  },

  async getMcpSetup(): Promise<McpSetupInfo> {
    if (!isTauriRuntime()) {
      return {
        online: true,
        url: "http://127.0.0.1:47821/mcp",
        token: "preview-token-0123456789abcdef",
        exe_path: "C:\\path\\to\\command-hud.exe",
        config_dir: "%APPDATA%\\CommandHUD",
        claude_code_cmd:
          'claude mcp add --transport http command-hud http://127.0.0.1:47821/mcp --header "Authorization: Bearer preview-token"',
        codex_toml:
          '[mcp_servers.command-hud]\ncommand = "C:\\\\path\\\\to\\\\command-hud.exe"\nargs = ["--mcp-stdio"]',
        claude_desktop_json:
          '{\n  "mcpServers": {\n    "command-hud": {\n      "command": "C:\\\\path\\\\to\\\\command-hud.exe",\n      "args": ["--mcp-stdio"]\n    }\n  }\n}',
        gemini_cli_json:
          '{\n  "mcpServers": {\n    "command-hud": {\n      "command": "C:\\\\path\\\\to\\\\command-hud.exe",\n      "args": ["--mcp-stdio"]\n    }\n  }\n}',
      };
    }
    return invoke<McpSetupInfo>("get_mcp_setup_cmd");
  },

  async getOllamaStatus(): Promise<OllamaStatus> {
    if (!isTauriRuntime()) {
      return {
        installed: true,
        running: false,
        models: [],
        error: "Ollama preview offline",
      };
    }
    return invoke<OllamaStatus>("get_ollama_status_cmd");
  },

  async startOllama(): Promise<string> {
    if (!isTauriRuntime()) return "[Preview] Started Ollama";
    return invoke<string>("start_ollama_cmd");
  },

  async askLocalAi(model: string, prompt: string): Promise<LocalAiReply> {
    if (!isTauriRuntime()) {
      return {
        model,
        reply: `[Preview] Checked live system state for: ${prompt}`,
        action: null,
      };
    }
    return invoke<LocalAiReply>("ask_local_ai_cmd", { model, prompt });
  },

  async testApprovalToast(): Promise<string> {
    if (!isTauriRuntime()) return "[Preview] Approval toast triggered";
    return invoke<string>("test_approval_toast_cmd");
  },

  async getNowPlaying(): Promise<NowPlaying | null> {
    if (!isTauriRuntime()) return null;
    return invoke<NowPlaying | null>("get_now_playing_cmd");
  },

  async mediaControl(action: "toggle" | "next" | "prev"): Promise<NowPlaying | null> {
    if (!isTauriRuntime()) return null;
    return invoke<NowPlaying | null>("media_control_cmd", { action });
  },

  async onMetrics(cb: (m: SystemMetrics) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<SystemMetrics>("sys://metrics", (e) => cb(e.payload));
  },

  async onTasksUpdated(cb: (count: number) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<number>("tasks://updated", (e) => cb(e.payload));
  },

  async onMcpStatus(cb: (online: boolean) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<boolean>("mcp://status", (e) => cb(e.payload));
  },

  async onApprovalRequest(cb: (req: ApprovalRequest) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ApprovalRequest>("hud://approval-request", (e) => cb(e.payload));
  },

  async onApprovalResolved(cb: (id: string) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<string>("hud://approval-resolved", (e) => cb(e.payload));
  },

  async onPaletteFocusTab(cb: (tab: PaletteTab) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<PaletteTab>("palette://focus-tab", (e) => cb(e.payload));
  },

  async onPaletteOpened(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<boolean>("palette://opened", () => cb());
  },

  async onAuditUpdated(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<boolean>("audit://updated", () => cb());
  },

  async onMediaUpdated(cb: (np: NowPlaying | null) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<NowPlaying | null>("media://updated", (e) => cb(e.payload));
  },
};
