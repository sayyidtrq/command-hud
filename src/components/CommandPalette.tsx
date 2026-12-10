import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Circle,
  Clock,
  FolderOpen,
  Network,
  Play,
  Plus,
  RefreshCw,
  Search,
  ShieldAlert,
  Skull,
  Sparkles,
  Terminal,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import clsx from "clsx";
import { api } from "../api";
import { AiMcpPanel } from "./AiMcpPanel";
import type {
  ListeningPort,
  PaletteTab,
  ProcessInfo,
  ProcessSortField,
  ShortcutEntry,
  Task,
  TaskStatus,
} from "../types";
import { formatBytesCompact } from "../utils/format";

const TABS: Array<{ id: PaletteTab; label: string; keyHint: string }> = [
  { id: "shortcuts", label: "Shortcuts", keyHint: "Alt+1" },
  { id: "ports", label: "Ports", keyHint: "Alt+2" },
  { id: "processes", label: "Processes", keyHint: "Alt+3" },
  { id: "tasks", label: "Tasks", keyHint: "Alt+4" },
  { id: "ai", label: "AI / MCP", keyHint: "Alt+5" },
];

interface BannerState {
  tone: "info" | "ok" | "err";
  text: string;
  adminRetryPid?: number;
}

export function CommandPalette() {
  const [tab, setTab] = useState<PaletteTab>("shortcuts");
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [loading, setLoading] = useState(false);

  const [shortcuts, setShortcuts] = useState<ShortcutEntry[]>([]);
  const [ports, setPorts] = useState<ListeningPort[]>([]);
  const [processes, setProcesses] = useState<ProcessInfo[]>([]);
  const [procSortBy, setProcSortBy] = useState<ProcessSortField>("cpu");
  const [procSortDesc, setProcSortDesc] = useState<boolean>(true);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [mcpOnline, setMcpOnline] = useState(false);
  const [mcpUrl, setMcpUrl] = useState("http://127.0.0.1:47821/mcp");

  const [newTaskTitle, setNewTaskTitle] = useState("");
  const [newTaskPriority, setNewTaskPriority] = useState<number>(1);
  const [banner, setBanner] = useState<BannerState | null>(null);

  const searchRef = useRef<HTMLInputElement>(null);
  const taskInputRef = useRef<HTMLInputElement>(null);

  const loadActiveTab = useCallback(async (targetTab: PaletteTab) => {
    setLoading(true);
    try {
      if (targetTab === "shortcuts") {
        setShortcuts(await api.listShortcuts());
      } else if (targetTab === "ports") {
        setPorts(await api.listPorts());
      } else if (targetTab === "processes") {
        setProcesses(await api.listProcesses(40, procSortBy, procSortDesc));
      } else if (targetTab === "tasks") {
        setTasks(await api.listTasks());
      }
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    } finally {
      setLoading(false);
    }
  }, [procSortBy, procSortDesc]);

  const toggleProcessSort = (field: ProcessSortField) => {
    if (procSortBy === field) {
      setProcSortDesc((prev) => !prev);
    } else {
      setProcSortBy(field);
      setProcSortDesc(true);
    }
  };

  useEffect(() => {
    loadActiveTab(tab);
    setSelectedIdx(0);
  }, [tab, loadActiveTab]);

  useEffect(() => {
    let mounted = true;
    const unlisteners: Array<() => void> = [];

    api.getHudOverview().then((ov) => {
      if (!mounted) return;
      setMcpOnline(ov.mcp_online);
      setMcpUrl(ov.mcp_url);
    });

    Promise.all([
      api.onMcpStatus((online) => mounted && setMcpOnline(online)),
      api.onTasksUpdated(() => {
        if (mounted) {
          api.listTasks().then((list) => mounted && setTasks(list));
        }
      }),
      api.onPaletteFocusTab((nextTab) => {
        if (!mounted) return;
        setTab(nextTab);
        setQuery("");
        setBanner(null);
        setTimeout(() => {
          if (nextTab === "tasks") {
            taskInputRef.current?.focus();
          } else {
            searchRef.current?.focus();
          }
        }, 30);
      }),
      api.onPaletteOpened(() => {
        if (!mounted) return;
        setQuery("");
        setBanner(null);
        loadActiveTab(tab);
        setTimeout(() => searchRef.current?.focus(), 30);
      }),
    ]).then((fns) => {
      if (mounted) unlisteners.push(...fns);
      else fns.forEach((fn) => fn());
    });

    return () => {
      mounted = false;
      unlisteners.forEach((u) => u());
    };
  }, [tab, loadActiveTab]);

  const q = query.trim().toLowerCase();

  const filteredShortcuts = useMemo(
    () =>
      shortcuts.filter(
        (s) =>
          !q ||
          s.label.toLowerCase().includes(q) ||
          s.id.toLowerCase().includes(q) ||
          s.description.toLowerCase().includes(q) ||
          s.program.toLowerCase().includes(q)
      ),
    [shortcuts, q]
  );

  const filteredPorts = useMemo(
    () =>
      ports.filter(
        (p) =>
          !q ||
          String(p.port).includes(q) ||
          p.process_name.toLowerCase().includes(q) ||
          String(p.pid).includes(q) ||
          p.local_addr.includes(q)
      ),
    [ports, q]
  );

  const filteredProcesses = useMemo(
    () =>
      processes.filter(
        (p) =>
          !q ||
          p.name.toLowerCase().includes(q) ||
          String(p.pid).includes(q) ||
          p.exe_path.toLowerCase().includes(q)
      ),
    [processes, q]
  );

  const filteredTasks = useMemo(
    () =>
      tasks.filter(
        (t) =>
          !q ||
          t.title.toLowerCase().includes(q) ||
          t.status.toLowerCase().includes(q)
      ),
    [tasks, q]
  );

  const activeCount =
    tab === "shortcuts"
      ? filteredShortcuts.length
      : tab === "ports"
        ? filteredPorts.length
        : tab === "processes"
          ? filteredProcesses.length
          : filteredTasks.length;

  const handleRunShortcut = async (entry: ShortcutEntry) => {
    try {
      const msg = await api.runShortcut(entry.id);
      setBanner({ tone: "ok", text: msg });
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    }
  };

  const handleKill = async (pid: number, startTime: number) => {
    const res = await api.killProcess(pid, startTime);
    if (res.killed) {
      setBanner({ tone: "ok", text: res.message });
      loadActiveTab(tab);
    } else if (res.access_denied) {
      setBanner({ tone: "err", text: res.message, adminRetryPid: pid });
    } else {
      setBanner({ tone: "err", text: res.message });
    }
  };

  const handleAdminKill = async (pid: number) => {
    try {
      const msg = await api.killProcessAdmin(pid);
      setBanner({ tone: "ok", text: msg });
      setTimeout(() => loadActiveTab(tab), 600);
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    }
  };

  const handleAddTask = async () => {
    const clean = newTaskTitle.trim();
    if (!clean) return;
    try {
      await api.addTask(clean, newTaskPriority);
      setNewTaskTitle("");
      setTasks(await api.listTasks());
      setBanner({ tone: "ok", text: `Added task: ${clean}` });
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    }
  };

  const cycleStatus = async (task: Task) => {
    const next: TaskStatus =
      task.status === "open" ? "doing" : task.status === "doing" ? "done" : "open";
    try {
      await api.updateTaskStatus(task.id, next);
      setTasks(await api.listTasks());
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    }
  };

  const handleDeleteTask = async (id: number) => {
    try {
      await api.deleteTask(id);
      setTasks(await api.listTasks());
    } catch (err) {
      setBanner({ tone: "err", text: String(err) });
    }
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        api.hidePalette();
        return;
      }
      if (e.altKey && ["1", "2", "3", "4", "5"].includes(e.key)) {
        e.preventDefault();
        const idx = Number(e.key) - 1;
        setTab(TABS[idx].id);
        return;
      }
      if ((e.ctrlKey && e.key.toLowerCase() === "r") || e.key === "F5") {
        e.preventDefault();
        loadActiveTab(tab);
        return;
      }
      if (
        document.activeElement === taskInputRef.current ||
        document.activeElement?.getAttribute("data-local-ai-input") === "true"
      ) {
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((cur) => (activeCount > 0 ? (cur + 1) % activeCount : 0));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((cur) =>
          activeCount > 0 ? (cur - 1 + activeCount) % activeCount : 0
        );
      } else if (e.key === "Enter" && activeCount > 0) {
        e.preventDefault();
        if (tab === "shortcuts") {
          const item = filteredShortcuts[selectedIdx];
          if (item) handleRunShortcut(item);
        } else if (tab === "tasks") {
          const item = filteredTasks[selectedIdx];
          if (item) cycleStatus(item);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [tab, activeCount, selectedIdx, filteredShortcuts, filteredTasks, loadActiveTab]);

  return (
    <div className="w-full h-full p-2">
      <div className="hud-palette-surface w-full h-full rounded-2xl flex flex-col overflow-hidden">
        {/* Top Search Bar */}
        <div className="px-4 py-3 border-b border-white/[0.08] flex items-center gap-2.5">
          <Search className="w-4 h-4 text-[#8B92A5] shrink-0" />
          <input
            ref={searchRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIdx(0);
            }}
            placeholder={`Filter ${tab}...`}
            autoFocus
            className="w-full bg-transparent text-sm text-[#F3F4F6] placeholder-[#8B92A5]/70 focus:outline-none"
          />
          <button
            type="button"
            onClick={() => loadActiveTab(tab)}
            title="Refresh (Ctrl+R)"
            className="p-1.5 rounded-lg text-[#8B92A5] hover:text-[#F3F4F6] hover:bg-white/5 transition-colors cursor-pointer"
          >
            <RefreshCw className={clsx("w-3.5 h-3.5", loading && "animate-spin")} />
          </button>
          <button
            type="button"
            onClick={() => api.hidePalette()}
            title="Close (Esc)"
            className="p-1.5 rounded-lg text-[#8B92A5] hover:text-[#F3F4F6] hover:bg-white/5 transition-colors cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Navigation Tabs */}
        <div className="px-3 py-2 border-b border-white/[0.06] flex items-center justify-between gap-2 bg-white/[0.015]">
          <div className="flex items-center gap-1">
            {TABS.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className={clsx(
                    "px-2.5 py-1 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer",
                    active
                      ? "bg-[#38BDF8]/15 text-[#38BDF8] border border-[#38BDF8]/30"
                      : "text-[#8B92A5] hover:text-[#F3F4F6] hover:bg-white/5 border border-transparent"
                  )}
                >
                  {item.id === "shortcuts" && <Terminal className="w-3.5 h-3.5" />}
                  {item.id === "ports" && <Network className="w-3.5 h-3.5" />}
                  {item.id === "processes" && <Activity className="w-3.5 h-3.5" />}
                  {item.id === "tasks" && <CheckCircle2 className="w-3.5 h-3.5" />}
                  {item.id === "ai" && <Sparkles className="w-3.5 h-3.5" />}
                  <span>{item.label}</span>
                  <span className="text-[10px] font-mono-tabular opacity-60">
                    {item.keyHint}
                  </span>
                </button>
              );
            })}
          </div>

          {tab === "shortcuts" && (
            <button
              type="button"
              onClick={() => api.openConfigDir()}
              title="Open shortcuts.toml & mcp.token folder"
              className="px-2 py-1 rounded-lg text-[11px] text-[#8B92A5] hover:text-[#F3F4F6] hover:bg-white/5 flex items-center gap-1 transition-colors cursor-pointer"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              <span>Config</span>
            </button>
          )}
        </div>

        {/* Status / Feedback Banner */}
        {banner && (
          <div
            className={clsx(
              "px-4 py-2 text-xs flex items-center justify-between gap-2 border-b",
              banner.tone === "err"
                ? "bg-[#EF4444]/10 text-[#FCA5A5] border-[#EF4444]/25"
                : "bg-[#10B981]/10 text-[#6EE7B7] border-[#10B981]/25"
            )}
          >
            <span className="truncate font-mono-tabular">{banner.text}</span>
            <div className="flex items-center gap-2 shrink-0">
              {banner.adminRetryPid && (
                <button
                  type="button"
                  onClick={() => handleAdminKill(banner.adminRetryPid!)}
                  className="px-2 py-0.5 rounded bg-[#EF4444] hover:bg-[#DC2626] text-white text-[11px] font-medium cursor-pointer"
                >
                  Retry as Admin
                </button>
              )}
              <button
                type="button"
                onClick={() => setBanner(null)}
                className="opacity-70 hover:opacity-100 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        )}

        {/* Sort Bar for Processes Tab */}
        {tab === "processes" && (
          <div className="px-4 py-1.5 border-b border-white/[0.06] flex items-center justify-between text-[10px] font-mono-tabular uppercase tracking-wider text-[#8B92A5] bg-[#161922]/50">
            <div className="flex items-center gap-3">
              {(["name", "pid"] as ProcessSortField[]).map((field) => (
                <button
                  key={field}
                  type="button"
                  onClick={() => toggleProcessSort(field)}
                  className={clsx(
                    "flex items-center gap-1 hover:text-[#F3F4F6] transition-colors cursor-pointer",
                    procSortBy === field && "text-[#38BDF8]"
                  )}
                >
                  <span>{field}</span>
                  {procSortBy === field &&
                    (procSortDesc ? (
                      <ArrowDown className="w-3 h-3" />
                    ) : (
                      <ArrowUp className="w-3 h-3" />
                    ))}
                </button>
              ))}
            </div>
            <div className="flex items-center gap-3 pr-14">
              {(
                [
                  { id: "cpu", label: "CPU", width: "w-12" },
                  { id: "memory", label: "RAM", width: "w-14" },
                ] as Array<{ id: ProcessSortField; label: string; width: string }>
              ).map((col) => (
                <button
                  key={col.id}
                  type="button"
                  onClick={() => toggleProcessSort(col.id)}
                  className={clsx(
                    col.width,
                    "flex items-center justify-end gap-1 hover:text-[#F3F4F6] transition-colors cursor-pointer",
                    procSortBy === col.id && "text-[#38BDF8]"
                  )}
                >
                  <span>{col.label}</span>
                  {procSortBy === col.id &&
                    (procSortDesc ? (
                      <ArrowDown className="w-3 h-3" />
                    ) : (
                      <ArrowUp className="w-3 h-3" />
                    ))}
                </button>
              ))}
            </div>
          </div>
        )}

        {/* Quick-Add Bar for Tasks Tab */}
        {tab === "tasks" && (
          <div className="px-4 py-2.5 border-b border-white/[0.06] flex items-center gap-2 bg-[#161922]/60">
            <input
              ref={taskInputRef}
              type="text"
              value={newTaskTitle}
              onChange={(e) => setNewTaskTitle(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  handleAddTask();
                }
              }}
              placeholder="Add quick task and hit Enter..."
              className="flex-1 bg-transparent text-xs text-[#F3F4F6] placeholder-[#8B92A5]/70 focus:outline-none"
            />
            <select
              value={newTaskPriority}
              onChange={(e) => setNewTaskPriority(Number(e.target.value))}
              className="bg-[#0F1115] border border-white/10 rounded-md px-1.5 py-1 text-[11px] text-[#D1D5DB] focus:outline-none"
            >
              <option value={0}>Low</option>
              <option value={1}>Med</option>
              <option value={2}>High</option>
            </select>
            <button
              type="button"
              onClick={handleAddTask}
              className="px-2.5 py-1 rounded-md bg-[#38BDF8] hover:bg-[#0EA5E9] text-[#0F1115] text-xs font-semibold flex items-center gap-1 transition-colors cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
              Add
            </button>
          </div>
        )}

        {/* Main Scrollable Content */}
        <div className="flex-1 overflow-y-auto hud-scroll p-2 space-y-1">
          {tab === "shortcuts" &&
            (filteredShortcuts.length === 0 ? (
              <EmptyState text="No matching shortcuts in shortcuts.toml." />
            ) : (
              filteredShortcuts.map((s, idx) => (
                <div
                  key={s.id}
                  onMouseEnter={() => setSelectedIdx(idx)}
                  onClick={() => handleRunShortcut(s)}
                  className={clsx(
                    "px-3 py-2 rounded-xl flex items-center justify-between gap-3 cursor-pointer transition-colors border",
                    selectedIdx === idx
                      ? "bg-[#1B202C] border-[#38BDF8]/35"
                      : "bg-transparent border-transparent hover:bg-white/[0.03]"
                  )}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-medium text-[#F3F4F6] truncate">
                        {s.label}
                      </span>
                      <span className="text-[10px] font-mono-tabular px-1.5 py-0.5 rounded bg-white/5 text-[#8B92A5]">
                        {s.id}
                      </span>
                      {s.requires_confirm && (
                        <span className="text-[10px] font-mono-tabular px-1.5 py-0.5 rounded bg-[#EF4444]/15 text-[#FCA5A5] flex items-center gap-1">
                          <ShieldAlert className="w-2.5 h-2.5" />
                          Confirm
                        </span>
                      )}
                    </div>
                    <div className="text-[11px] font-mono-tabular text-[#8B92A5] truncate mt-0.5">
                      {s.program} {s.args.join(" ")}
                    </div>
                  </div>
                  <span className="p-1.5 rounded-lg bg-[#38BDF8]/10 text-[#38BDF8] shrink-0">
                    <Play className="w-3.5 h-3.5" />
                  </span>
                </div>
              ))
            ))}

          {tab === "ports" &&
            (filteredPorts.length === 0 ? (
              <EmptyState text="No listening TCP ports match your filter." />
            ) : (
              filteredPorts.map((p, idx) => (
                <div
                  key={`${p.port}-${p.pid}-${p.local_addr}`}
                  onMouseEnter={() => setSelectedIdx(idx)}
                  className={clsx(
                    "px-3 py-2 rounded-xl flex items-center justify-between gap-3 transition-colors border",
                    selectedIdx === idx
                      ? "bg-[#1B202C] border-[#38BDF8]/30"
                      : "bg-transparent border-transparent hover:bg-white/[0.03]"
                  )}
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <span className="font-mono-tabular text-xs font-semibold text-[#38BDF8] w-14 shrink-0">
                      :{p.port}
                    </span>
                    <div className="min-w-0">
                      <div className="text-xs font-medium text-[#F3F4F6] truncate">
                        {p.process_name}
                      </div>
                      <div className="text-[11px] font-mono-tabular text-[#8B92A5]">
                        {p.local_addr} · PID {p.pid}
                      </div>
                    </div>
                  </div>

                  {p.pid > 0 && (
                    <button
                      type="button"
                      onClick={() => handleKill(p.pid, p.start_time)}
                      className="px-2 py-1 rounded-lg bg-[#EF4444]/15 hover:bg-[#EF4444] text-[#FCA5A5] hover:text-white text-[11px] font-medium flex items-center gap-1 transition-colors cursor-pointer shrink-0"
                    >
                      <Skull className="w-3 h-3" />
                      Kill
                    </button>
                  )}
                </div>
              ))
            ))}

          {tab === "processes" &&
            (filteredProcesses.length === 0 ? (
              <EmptyState text="No running processes match your filter." />
            ) : (
              filteredProcesses.map((p, idx) => (
                <div
                  key={`${p.pid}-${p.start_time}`}
                  onMouseEnter={() => setSelectedIdx(idx)}
                  className={clsx(
                    "px-3 py-2 rounded-xl flex items-center justify-between gap-3 transition-colors border",
                    selectedIdx === idx
                      ? "bg-[#1B202C] border-[#38BDF8]/30"
                      : "bg-transparent border-transparent hover:bg-white/[0.03]"
                  )}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-medium text-[#F3F4F6] truncate">
                        {p.name}
                      </span>
                      <span className="text-[10px] font-mono-tabular text-[#8B92A5]">
                        PID {p.pid}
                      </span>
                    </div>
                    <div className="text-[10px] font-mono-tabular text-[#8B92A5]/70 truncate">
                      {p.exe_path || "System process"}
                    </div>
                  </div>

                  <div className="flex items-center gap-3 shrink-0 font-mono-tabular text-[11px]">
                    <span
                      className={clsx(
                        "w-12 text-right",
                        p.cpu_usage >= 50 ? "text-[#F59E0B]" : "text-[#D1D5DB]"
                      )}
                    >
                      {p.cpu_usage.toFixed(1)}%
                    </span>
                    <span className="w-14 text-right text-[#8B92A5]">
                      {formatBytesCompact(p.memory_bytes)}
                    </span>
                    <button
                      type="button"
                      onClick={() => handleKill(p.pid, p.start_time)}
                      className="px-2 py-1 rounded-lg bg-[#EF4444]/15 hover:bg-[#EF4444] text-[#FCA5A5] hover:text-white text-[11px] font-medium flex items-center gap-1 transition-colors cursor-pointer"
                    >
                      <Skull className="w-3 h-3" />
                      Kill
                    </button>
                  </div>
                </div>
              ))
            ))}

          {tab === "tasks" &&
            (filteredTasks.length === 0 ? (
              <EmptyState text="Inbox zero. Add a task above or via MCP." />
            ) : (
              filteredTasks.map((t, idx) => (
                <div
                  key={t.id}
                  onMouseEnter={() => setSelectedIdx(idx)}
                  className={clsx(
                    "px-3 py-2 rounded-xl flex items-center justify-between gap-2 transition-colors border",
                    selectedIdx === idx
                      ? "bg-[#1B202C] border-[#38BDF8]/30"
                      : "bg-transparent border-transparent hover:bg-white/[0.03]"
                  )}
                >
                  <button
                    type="button"
                    onClick={() => cycleStatus(t)}
                    className="flex items-center gap-2.5 min-w-0 flex-1 text-left cursor-pointer"
                  >
                    {t.status === "done" ? (
                      <CheckCircle2 className="w-4 h-4 text-[#10B981] shrink-0" />
                    ) : t.status === "doing" ? (
                      <Clock className="w-4 h-4 text-[#38BDF8] shrink-0" />
                    ) : (
                      <Circle className="w-4 h-4 text-[#8B92A5] shrink-0" />
                    )}
                    <span
                      className={clsx(
                        "text-xs truncate",
                        t.status === "done"
                          ? "line-through text-[#8B92A5]"
                          : "text-[#F3F4F6]"
                      )}
                    >
                      {t.title}
                    </span>
                  </button>

                  <div className="flex items-center gap-2 shrink-0">
                    <span
                      className={clsx(
                        "text-[10px] font-mono-tabular px-1.5 py-0.5 rounded",
                        t.priority === 2
                          ? "bg-[#EF4444]/15 text-[#FCA5A5]"
                          : t.priority === 1
                            ? "bg-[#F59E0B]/15 text-[#FCD34D]"
                            : "bg-white/5 text-[#8B92A5]"
                      )}
                    >
                      {t.priority === 2 ? "HIGH" : t.priority === 1 ? "MED" : "LOW"}
                    </span>
                    <button
                      type="button"
                      onClick={() => handleDeleteTask(t.id)}
                      title="Delete task"
                      className="p-1 rounded text-[#8B92A5] hover:text-[#EF4444] hover:bg-white/5 transition-colors cursor-pointer"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              ))
            ))}
          {tab === "ai" && (
            <AiMcpPanel
              onNotify={(tone, text) => setBanner({ tone, text })}
            />
          )}
        </div>

        {/* Footer */}
        <div className="px-4 py-2 border-t border-white/[0.07] bg-black/25 flex items-center justify-between text-[10px] font-mono-tabular text-[#8B92A5]">
          <div className="flex items-center gap-1.5">
            <Zap
              className={clsx(
                "w-3 h-3",
                mcpOnline ? "text-[#10B981]" : "text-[#8B92A5]/50"
              )}
            />
            <span>
              MCP {mcpOnline ? "LIVE" : "OFFLINE"} · {mcpUrl}
            </span>
          </div>
          <span>↑↓ Nav · ↵ Run · Esc Close</span>
        </div>
      </div>
    </div>
  );
}

function EmptyState({ text }: { text: string }) {
  return (
    <div className="py-12 text-center text-xs text-[#8B92A5] font-mono-tabular">
      {text}
    </div>
  );
}
