import { useCallback, useEffect, useRef, useState } from "react";
import {
  Bot,
  Check,
  Copy,
  Eye,
  EyeOff,
  Loader2,
  Play,
  RefreshCw,
  Send,
  ShieldAlert,
  Sparkles,
  Zap,
} from "lucide-react";
import clsx from "clsx";
import { api } from "../api";
import type {
  AuditEntry,
  LocalAiReply,
  McpSetupInfo,
  OllamaStatus,
} from "../types";

interface AiMcpPanelProps {
  onNotify: (tone: "ok" | "err", text: string) => void;
}

export function AiMcpPanel({ onNotify }: AiMcpPanelProps) {
  const [setup, setSetup] = useState<McpSetupInfo | null>(null);
  const [ollama, setOllama] = useState<OllamaStatus | null>(null);
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [prompt, setPrompt] = useState("");
  const [asking, setAsking] = useState(false);
  const [reply, setReply] = useState<LocalAiReply | null>(null);
  const [audit, setAudit] = useState<AuditEntry[]>([]);

  const [revealToken, setRevealToken] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [testingToast, setTestingToast] = useState(false);

  const promptRef = useRef<HTMLInputElement>(null);

  const refreshAll = useCallback(async () => {
    const [mcpInfo, ollamaInfo, auditRows] = await Promise.all([
      api.getMcpSetup(),
      api.getOllamaStatus(),
      api.listAudit(15),
    ]);
    setSetup(mcpInfo);
    setOllama(ollamaInfo);
    setAudit(auditRows);
    if (ollamaInfo.models.length > 0) {
      setSelectedModel((prev) =>
        prev && ollamaInfo.models.includes(prev) ? prev : ollamaInfo.models[0]
      );
    }
  }, []);

  useEffect(() => {
    refreshAll();
    let mounted = true;
    let unlisten: (() => void) | null = null;
    api.onAuditUpdated(() => {
      if (mounted) {
        api.listAudit(15).then((rows) => mounted && setAudit(rows));
      }
    }).then((fn) => {
      if (mounted) unlisten = fn;
      else fn();
    });
    return () => {
      mounted = false;
      unlisten?.();
    };
  }, [refreshAll]);

  const copyText = async (key: string, value: string, label: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedKey(key);
      onNotify("ok", `Copied ${label} to clipboard`);
      setTimeout(() => setCopiedKey((c) => (c === key ? null : c)), 1800);
    } catch {
      onNotify("err", `Clipboard write failed for ${label}`);
    }
  };

  const handleStartOllama = async () => {
    try {
      const msg = await api.startOllama();
      onNotify("ok", msg);
      setTimeout(() => {
        api.getOllamaStatus().then((st) => {
          setOllama(st);
          if (st.models.length > 0) setSelectedModel(st.models[0]);
        });
      }, 1800);
    } catch (err) {
      onNotify("err", String(err));
    }
  };

  const handleAsk = async () => {
    const clean = prompt.trim();
    if (!clean || !selectedModel || asking) return;
    setAsking(true);
    try {
      const res = await api.askLocalAi(selectedModel, clean);
      setReply(res);
      setPrompt("");
      if (res.action?.executed) {
        onNotify("ok", res.action.summary);
        setAudit(await api.listAudit(15));
      }
    } catch (err) {
      onNotify("err", String(err));
    } finally {
      setAsking(false);
    }
  };

  const handleConfirmSuggestedAction = async () => {
    if (!reply?.action) return;
    const act = reply.action;
    try {
      if (act.action_type === "kill_port") {
        const pid = Number(act.payload.pid);
        const startTime = Number(act.payload.start_time ?? 0);
        const res = await api.killProcess(pid, startTime);
        onNotify(res.killed ? "ok" : "err", res.message);
      } else if (act.action_type === "run_shortcut") {
        const id = String(act.payload.id ?? "");
        const msg = await api.runShortcut(id);
        onNotify("ok", msg);
      }
      setReply((cur) =>
        cur && cur.action
          ? {
              ...cur,
              action: { ...cur.action, executed: true, requires_confirm: false },
            }
          : cur
      );
      setAudit(await api.listAudit(15));
    } catch (err) {
      onNotify("err", String(err));
    }
  };

  const handleTestApproval = async () => {
    if (testingToast) return;
    setTestingToast(true);
    onNotify("ok", "Check your floating pill — click Allow or Deny (15s)");
    try {
      const res = await api.testApprovalToast();
      onNotify("ok", res);
      setAudit(await api.listAudit(15));
    } catch (err) {
      onNotify("err", String(err));
    } finally {
      setTestingToast(false);
    }
  };

  return (
    <div className="space-y-3 p-1">
      {/* Section 1: In-Palette Local AI (Ollama) */}
      <div className="rounded-xl bg-[#161922]/90 border border-white/[0.08] p-3 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sparkles className="w-3.5 h-3.5 text-[#38BDF8]" />
            <span className="text-xs font-semibold text-[#F3F4F6]">
              Local AI Bar (Ollama · $0 Offline)
            </span>
          </div>

          <div className="flex items-center gap-1.5">
            {ollama?.running && ollama.models.length > 0 ? (
              <select
                value={selectedModel}
                onChange={(e) => setSelectedModel(e.target.value)}
                className="bg-[#0F1115] border border-white/10 rounded-md px-2 py-0.5 text-[11px] font-mono-tabular text-[#D1D5DB] focus:outline-none"
              >
                {ollama.models.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
            ) : ollama?.installed && !ollama.running ? (
              <button
                type="button"
                onClick={handleStartOllama}
                className="px-2 py-0.5 rounded-md bg-[#38BDF8]/15 hover:bg-[#38BDF8]/25 text-[#38BDF8] text-[11px] font-medium flex items-center gap-1 cursor-pointer"
              >
                <Play className="w-3 h-3" />
                Start Ollama
              </button>
            ) : (
              <span className="text-[10px] font-mono-tabular text-[#8B92A5]">
                {ollama?.running ? "No models pulled" : "Ollama offline"}
              </span>
            )}
            <button
              type="button"
              onClick={refreshAll}
              title="Refresh Ollama & MCP status"
              className="p-1 rounded text-[#8B92A5] hover:text-[#F3F4F6] hover:bg-white/5 cursor-pointer"
            >
              <RefreshCw className="w-3 h-3" />
            </button>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <input
            ref={promptRef}
            data-local-ai-input="true"
            type="text"
            value={prompt}
            disabled={!ollama?.running || ollama.models.length === 0 || asking}
            onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                handleAsk();
              }
            }}
            placeholder={
              ollama?.running && ollama.models.length > 0
                ? 'Ask e.g. "what is using port 3000?" or "add high priority task fix auth"'
                : ollama?.installed && !ollama.running
                  ? "Click 'Start Ollama' above to enable local offline AI"
                  : "Run `ollama pull qwen2.5:7b` (or llama3.2) to chat locally"
            }
            className="flex-1 bg-[#0F1115] border border-white/10 rounded-lg px-2.5 py-1.5 text-xs text-[#F3F4F6] placeholder-[#8B92A5]/60 focus:outline-none focus:border-[#38BDF8]/50 disabled:opacity-50"
          />
          <button
            type="button"
            disabled={!ollama?.running || ollama.models.length === 0 || asking || !prompt.trim()}
            onClick={handleAsk}
            className="px-2.5 py-1.5 rounded-lg bg-[#38BDF8] hover:bg-[#0EA5E9] disabled:opacity-40 text-[#0F1115] text-xs font-semibold flex items-center gap-1 cursor-pointer transition-colors"
          >
            {asking ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <Send className="w-3.5 h-3.5" />
            )}
            Ask
          </button>
        </div>

        {reply && (
          <div className="rounded-lg bg-[#0F1115]/90 border border-white/[0.07] p-2.5 space-y-2">
            <div className="flex items-start gap-2">
              <Bot className="w-3.5 h-3.5 text-[#38BDF8] shrink-0 mt-0.5" />
              <div className="text-xs text-[#E5E7EB] leading-relaxed whitespace-pre-wrap">
                {reply.reply}
              </div>
            </div>

            {reply.action && (
              <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-white/[0.06]">
                <span className="text-[11px] font-mono-tabular text-[#9CA3AF] truncate">
                  {reply.action.summary}
                </span>
                {reply.action.requires_confirm && !reply.action.executed ? (
                  <button
                    type="button"
                    onClick={handleConfirmSuggestedAction}
                    className="px-2 py-0.5 rounded bg-[#EF4444] hover:bg-[#DC2626] text-white text-[11px] font-medium shrink-0 cursor-pointer"
                  >
                    Confirm & Run
                  </button>
                ) : (
                  <span className="text-[10px] font-mono-tabular text-[#10B981] shrink-0">
                    EXECUTED
                  </span>
                )}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Section 2: Connect Official Subscription Clients (MCP Bridge) */}
      <div className="rounded-xl bg-[#161922]/90 border border-white/[0.08] p-3 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Zap
              className={clsx(
                "w-3.5 h-3.5",
                setup?.online ? "text-[#10B981]" : "text-[#8B92A5]"
              )}
            />
            <span className="text-xs font-semibold text-[#F3F4F6]">
              Connect Paid AI Subs (Local MCP Server)
            </span>
          </div>

          <button
            type="button"
            disabled={testingToast}
            onClick={handleTestApproval}
            className="px-2 py-0.5 rounded-md bg-[#EF4444]/15 hover:bg-[#EF4444]/25 text-[#FCA5A5] border border-[#EF4444]/30 text-[11px] font-medium flex items-center gap-1 cursor-pointer disabled:opacity-50"
          >
            <ShieldAlert className="w-3 h-3" />
            Test Pill Toast
          </button>
        </div>

        {/* One-Click Client Setup Copy Row */}
        {setup && (
          <>
            <div className="grid grid-cols-4 gap-1.5">
              {[
                { key: "claude-code", label: "Claude Code", val: setup.claude_code_cmd },
                { key: "codex", label: "Codex CLI", val: setup.codex_toml },
                { key: "claude-desk", label: "Claude Desk", val: setup.claude_desktop_json },
                { key: "gemini", label: "Gemini CLI", val: setup.gemini_cli_json },
              ].map((item) => (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => copyText(item.key, item.val, `${item.label} MCP config`)}
                  className="px-2 py-1.5 rounded-lg bg-[#0F1115] hover:bg-white/[0.07] border border-white/[0.08] text-[11px] text-[#D1D5DB] flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
                >
                  {copiedKey === item.key ? (
                    <Check className="w-3 h-3 text-[#10B981]" />
                  ) : (
                    <Copy className="w-3 h-3 text-[#8B92A5]" />
                  )}
                  <span className="truncate">{item.label}</span>
                </button>
              ))}
            </div>

            {/* Endpoint + Masked Token */}
            <div className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-[#0F1115] border border-white/[0.06] text-[11px] font-mono-tabular">
              <div className="truncate text-[#8B92A5]">
                <span className="text-[#10B981] mr-2">{setup.url}</span>
                <span>
                  {revealToken
                    ? setup.token
                    : `${setup.token.slice(0, 8)}••••••••••••••••`}
                </span>
              </div>
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  onClick={() => setRevealToken((v) => !v)}
                  title={revealToken ? "Hide token" : "Reveal token"}
                  className="p-1 rounded text-[#8B92A5] hover:text-[#F3F4F6] cursor-pointer"
                >
                  {revealToken ? <EyeOff className="w-3 h-3" /> : <Eye className="w-3 h-3" />}
                </button>
                <button
                  type="button"
                  onClick={() => copyText("token", setup.token, "MCP Bearer token")}
                  title="Copy Bearer token"
                  className="p-1 rounded text-[#8B92A5] hover:text-[#F3F4F6] cursor-pointer"
                >
                  {copiedKey === "token" ? (
                    <Check className="w-3 h-3 text-[#10B981]" />
                  ) : (
                    <Copy className="w-3 h-3" />
                  )}
                </button>
              </div>
            </div>
          </>
        )}
      </div>

      {/* Section 3: Live Action Audit Feed */}
      <div className="rounded-xl bg-[#161922]/90 border border-white/[0.08] p-3 space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold text-[#F3F4F6]">
            Recent AI & HUD Audit Log
          </span>
          <span className="text-[10px] font-mono-tabular text-[#8B92A5]">
            {audit.length} events
          </span>
        </div>

        {audit.length === 0 ? (
          <div className="text-[11px] font-mono-tabular text-[#8B92A5] py-2 text-center">
            No MCP or HUD actions logged yet.
          </div>
        ) : (
          <div className="space-y-1 max-h-28 overflow-y-auto hud-scroll pr-1">
            {audit.map((entry) => (
              <div
                key={entry.id}
                className="flex items-center justify-between gap-2 text-[11px] font-mono-tabular py-1 px-2 rounded-md bg-[#0F1115]/70"
              >
                <div className="flex items-center gap-2 min-w-0">
                  <span
                    className={clsx(
                      "px-1.5 py-0.2 rounded text-[9px] uppercase shrink-0",
                      entry.source === "mcp"
                        ? "bg-[#10B981]/15 text-[#6EE7B7]"
                        : "bg-[#38BDF8]/15 text-[#7DD3FC]"
                    )}
                  >
                    {entry.source}
                  </span>
                  <span className="text-[#E5E7EB] truncate">{entry.action_name}</span>
                  {entry.payload && (
                    <span className="text-[#8B92A5] truncate">{entry.payload}</span>
                  )}
                </div>
                <span
                  className={clsx(
                    "text-[10px] shrink-0",
                    entry.outcome === "ok" || entry.outcome === "approved"
                      ? "text-[#10B981]"
                      : "text-[#FCA5A5]"
                  )}
                >
                  {entry.outcome}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
