import { useEffect, useState } from "react";
import {
  ArrowDown,
  Battery,
  BatteryCharging,
  CheckSquare,
  Command,
  Minus,
  Music,
  Pause,
  Play,
  ShieldAlert,
  SkipBack,
  SkipForward,
  Zap,
} from "lucide-react";
import clsx from "clsx";
import { api } from "../api";
import type { ApprovalRequest, NowPlaying, SystemMetrics } from "../types";
import {
  formatPercent,
  formatSpeedCompact,
  loadSeverity,
  memoryPercent,
  type Severity,
} from "../utils/format";

function severityColor(sev: Severity): string {
  if (sev === "crit") return "text-[#EF4444]";
  if (sev === "warn") return "text-[#F59E0B]";
  return "text-[#F3F4F6]";
}

function severityDot(sev: Severity): string {
  if (sev === "crit") return "bg-[#EF4444]";
  if (sev === "warn") return "bg-[#F59E0B]";
  return "bg-[#38BDF8]";
}

export function FloatingPill() {
  const [metrics, setMetrics] = useState<SystemMetrics>({
    cpu_usage: 0,
    total_memory: 0,
    used_memory: 0,
    total_rx: 0,
    total_tx: 0,
    rx_speed: 0,
    tx_speed: 0,
    battery_available: false,
    battery_level: 0,
    is_charging: false,
  });
  const [activeTasks, setActiveTasks] = useState<number>(0);
  const [mcpOnline, setMcpOnline] = useState<boolean>(false);
  const [approval, setApproval] = useState<ApprovalRequest | null>(null);
  const [nowPlaying, setNowPlaying] = useState<NowPlaying | null>(null);
  const [remainingMs, setRemainingMs] = useState<number>(0);

  useEffect(() => {
    let mounted = true;
    const unlisteners: Array<() => void> = [];

    api.getHudOverview().then((ov) => {
      if (!mounted) return;
      setMetrics(ov.metrics);
      setActiveTasks(ov.active_tasks);
      setMcpOnline(ov.mcp_online);
    });
    api.getNowPlaying().then((np) => mounted && setNowPlaying(np));

    Promise.all([
      api.onMetrics((m) => mounted && setMetrics(m)),
      api.onTasksUpdated((count) => mounted && setActiveTasks(count)),
      api.onMcpStatus((online) => mounted && setMcpOnline(online)),
      api.onMediaUpdated((np) => mounted && setNowPlaying(np)),
      api.onApprovalRequest((req) => {
        if (!mounted) return;
        setApproval(req);
        setRemainingMs(Math.max(0, req.expires_at_ms - Date.now()));
      }),
      api.onApprovalResolved((id) => {
        if (!mounted) return;
        setApproval((cur) => (cur && cur.id === id ? null : cur));
      }),
    ]).then((fns) => {
      if (mounted) {
        unlisteners.push(...fns);
      } else {
        fns.forEach((fn) => fn());
      }
    });

    return () => {
      mounted = false;
      unlisteners.forEach((u) => u());
    };
  }, []);

  useEffect(() => {
    if (!approval) return;
    const timer = window.setInterval(() => {
      const left = Math.max(0, approval.expires_at_ms - Date.now());
      setRemainingMs(left);
      if (left <= 0) {
        setApproval(null);
      }
    }, 100);
    return () => window.clearInterval(timer);
  }, [approval]);

  const ramPct = memoryPercent(metrics.used_memory, metrics.total_memory);
  const cpuSev = loadSeverity(metrics.cpu_usage);
  const ramSev = loadSeverity(ramPct);
  const peakSev: Severity =
    cpuSev === "crit" || ramSev === "crit"
      ? "crit"
      : cpuSev === "warn" || ramSev === "warn"
        ? "warn"
        : "normal";

  const handleDecision = async (approved: boolean) => {
    if (!approval) return;
    const id = approval.id;
    setApproval(null);
    await api.resolveApproval(id, approved);
  };

  const pctLeft = approval
    ? Math.min(100, Math.max(0, (remainingMs / (approval.ttl_secs * 1000)) * 100))
    : 0;

  return (
    <div className="flex flex-col w-full h-full p-1 gap-1.5">
      {/* Main Floating Telemetry Pill */}
      <div
        data-tauri-drag-region
        className={clsx(
          "hud-pill-surface h-10 w-full rounded-full px-3 flex items-center justify-between gap-2 transition-opacity duration-150 cursor-grab active:cursor-grabbing",
          peakSev === "normal" && !approval ? "opacity-80 hover:opacity-100" : "opacity-100"
        )}
      >
        {/* Left: Telemetry Readouts */}
        <div
          data-tauri-drag-region
          className="flex items-center gap-2.5 text-[11px] font-mono-tabular"
        >
          <span
            data-tauri-drag-region
            className="flex items-center gap-1.5"
            title={`CPU ${metrics.cpu_usage.toFixed(1)}%`}
          >
            <span className={clsx("w-1.5 h-1.5 rounded-full shrink-0", severityDot(cpuSev))} />
            <span className="text-[#8B92A5] text-[10px]">CPU</span>
            <span className={clsx("font-medium w-7 text-right", severityColor(cpuSev))}>
              {formatPercent(metrics.cpu_usage)}
            </span>
          </span>

          <span
            data-tauri-drag-region
            className="flex items-center gap-1"
            title={`RAM ${ramPct.toFixed(1)}%`}
          >
            <span className="text-[#8B92A5] text-[10px]">RAM</span>
            <span className={clsx("font-medium w-7 text-right", severityColor(ramSev))}>
              {formatPercent(ramPct)}
            </span>
          </span>

          <span
            data-tauri-drag-region
            className="flex items-center gap-0.5 text-[#8B92A5]"
            title="Physical download speed"
          >
            <ArrowDown className="w-3 h-3 text-[#38BDF8]/80" />
            <span className="text-[#D1D5DB] w-10 text-right">
              {formatSpeedCompact(metrics.rx_speed)}
            </span>
          </span>

          {metrics.battery_available && (
            <span
              data-tauri-drag-region
              className="flex items-center gap-0.5 text-[#8B92A5]"
              title={
                metrics.is_charging
                  ? `Charging ${metrics.battery_level}%`
                  : `Battery ${metrics.battery_level}%`
              }
            >
              {metrics.is_charging ? (
                <BatteryCharging className="w-3 h-3 text-[#10B981]" />
              ) : (
                <Battery className="w-3 h-3 text-[#8B92A5]" />
              )}
              <span className="text-[#D1D5DB]">{metrics.battery_level}%</span>
            </span>
          )}
        </div>

        {/* Hairline Separator */}
        <div className="h-4 w-px bg-white/10 shrink-0" />

        {/* Right: Tasks Badge + MCP Dot + Palette Trigger */}
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              api.openPalette("tasks");
            }}
            title="Open Tasks (Alt+Shift+T)"
            className="h-6 px-1.5 rounded-full flex items-center gap-1 text-[11px] font-mono-tabular text-[#D1D5DB] hover:bg-white/10 transition-colors cursor-pointer"
          >
            <CheckSquare className="w-3 h-3 text-[#38BDF8]" />
            <span>{activeTasks}</span>
          </button>

          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              api.openPalette("ai");
            }}
            title={
              mcpOnline
                ? "AI & MCP Hub (Alt+5) · MCP Online"
                : "AI & MCP Hub (Alt+5) · MCP Offline"
            }
            className="h-6 px-1.5 rounded-full flex items-center hover:bg-white/10 transition-colors cursor-pointer"
          >
            <Zap
              className={clsx(
                "w-3 h-3",
                mcpOnline ? "text-[#10B981]" : "text-[#8B92A5]/50"
              )}
            />
          </button>

          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              api.openPalette("shortcuts");
            }}
            title="Command Palette (Alt+Shift+Space)"
            className="h-6 px-1.5 rounded-full flex items-center hover:bg-white/10 transition-colors cursor-pointer"
          >
            <Command className="w-3 h-3 text-[#8B92A5]" />
          </button>

          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              api.hidePill();
            }}
            title="Hide pill to tray (reopen from tray or Alt+Shift+Space)"
            className="h-6 px-1 rounded-full flex items-center text-[#8B92A5]/60 hover:text-[#F3F4F6] hover:bg-white/10 transition-colors cursor-pointer"
          >
            <Minus className="w-3 h-3" />
          </button>
        </div>
      </div>

      {/* Windows SMTC Now-Playing Strip (hidden while Tier-2 Approval Toast is active) */}
      {!approval && nowPlaying && (
        <div className="hud-pill-surface animate-toast-in h-8 w-full rounded-full px-3 flex items-center justify-between gap-2 text-[11px]">
          <div className="flex items-center gap-1.5 min-w-0">
            <Music
              className={clsx(
                "w-3 h-3 shrink-0",
                nowPlaying.is_playing ? "text-[#10B981]" : "text-[#8B92A5]"
              )}
            />
            <span className="text-[#F3F4F6] truncate font-medium">
              {nowPlaying.title}
            </span>
            {nowPlaying.artist && (
              <span className="text-[#8B92A5] truncate text-[10px]">
                · {nowPlaying.artist}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1 shrink-0">
            {nowPlaying.source_app && (
              <span className="text-[9px] font-mono-tabular px-1.5 py-0.5 rounded bg-white/5 text-[#8B92A5] mr-0.5">
                {nowPlaying.source_app}
              </span>
            )}
            <button
              type="button"
              onClick={() => api.mediaControl("prev").then((np) => setNowPlaying(np))}
              title="Previous track"
              className="p-1 rounded-full text-[#D1D5DB] hover:bg-white/10 transition-colors cursor-pointer"
            >
              <SkipBack className="w-3 h-3" />
            </button>
            <button
              type="button"
              onClick={() => api.mediaControl("toggle").then((np) => setNowPlaying(np))}
              title={nowPlaying.is_playing ? "Pause" : "Play"}
              className="p-1 rounded-full bg-white/10 hover:bg-white/20 text-[#F3F4F6] transition-colors cursor-pointer"
            >
              {nowPlaying.is_playing ? (
                <Pause className="w-3 h-3" />
              ) : (
                <Play className="w-3 h-3" />
              )}
            </button>
            <button
              type="button"
              onClick={() => api.mediaControl("next").then((np) => setNowPlaying(np))}
              title="Next track"
              className="p-1 rounded-full text-[#D1D5DB] hover:bg-white/10 transition-colors cursor-pointer"
            >
              <SkipForward className="w-3 h-3" />
            </button>
          </div>
        </div>
      )}

      {/* Tier-2 MCP Human-in-the-Loop Approval Toast */}
      {approval && (
        <div className="hud-palette-surface animate-toast-in rounded-xl p-2.5 border border-[#EF4444]/40 flex flex-col gap-2">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-start gap-2 min-w-0">
              <ShieldAlert className="w-4 h-4 text-[#EF4444] shrink-0 mt-0.5" />
              <div className="min-w-0">
                <div className="text-[10px] uppercase tracking-wider font-mono-tabular text-[#EF4444]">
                  MCP Approval · {Math.ceil(remainingMs / 1000)}s
                </div>
                <div className="text-xs font-medium text-[#F3F4F6] truncate">
                  {approval.title}
                </div>
                <div className="text-[11px] font-mono-tabular text-[#8B92A5] truncate">
                  {approval.detail}
                </div>
              </div>
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => handleDecision(false)}
                className="px-2 py-1 rounded-md text-[11px] font-medium bg-white/5 hover:bg-white/10 text-[#D1D5DB] border border-white/10 transition-colors cursor-pointer"
              >
                Deny
              </button>
              <button
                type="button"
                onClick={() => handleDecision(true)}
                className="px-2 py-1 rounded-md text-[11px] font-medium bg-[#EF4444] hover:bg-[#DC2626] text-white transition-colors cursor-pointer"
              >
                Allow
              </button>
            </div>
          </div>

          <div className="h-1 w-full rounded-full bg-white/10 overflow-hidden">
            <div
              className="h-full bg-[#EF4444] transition-all duration-100 ease-linear"
              style={{ width: `${pctLeft}%` }}
            />
          </div>
        </div>
      )}
    </div>
  );
}
