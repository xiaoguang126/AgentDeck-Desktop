import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import type { AppConfig, LogLine, ProjectStatus, ProjectStates, Run, EngineState } from "./types";
import { BRAND } from "./branding";
import { Sidebar } from "./components/Sidebar";
import { Overview } from "./components/Overview";
import { Logs } from "./components/Logs";
import { Settings } from "./components/Settings";
import { AddProject } from "./components/AddProject";
import { IssueComposer } from "./components/IssueComposer";
import { CommitDialog } from "./components/CommitDialog";
import {
  CloseIcon,
  DashboardIcon,
  PlayIcon,
  PlusIcon,
  RestartIcon,
  StopIcon,
} from "./components/Icons";
import { duration } from "./format";

type ToastItem = { id: number; text: string; kind: "ok" | "err" };
type Tab = "overview" | "logs";

export default function App() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [statuses, setStatuses] = useState<Record<string, ProjectStatus>>({});
  const [state, setState] = useState<EngineState | null>(null);
  const [runs, setRuns] = useState<Run[]>([]);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [tab, setTab] = useState<Tab>("overview");
  const [busy, setBusy] = useState(false);
  const [graceUntil, setGraceUntil] = useState(0);
  const [statusLoaded, setStatusLoaded] = useState(false);
  const [stateLoaded, setStateLoaded] = useState(false);
  const [runsLoaded, setRunsLoaded] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [showAdd, setShowAdd] = useState(false);
  const [showCompose, setShowCompose] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(
    () => localStorage.getItem("agentdeck.sidebar.collapsed") === "1",
  );
  const [states, setStates] = useState<ProjectStates | null>(null);
  const [issueStates, setIssueStates] = useState<Record<string, string>>({});
  const [commitTarget, setCommitTarget] = useState<{
    identifier: string;
    title?: string;
  } | null>(null);
  const [pendingRemove, setPendingRemove] = useState<{ id: string; name: string } | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [loading, setLoading] = useState(true);

  const selectedIdRef = useRef<string | null>(null);
  useEffect(() => {
    selectedIdRef.current = selectedId;
  }, [selectedId]);

  const toast = useCallback((text: string, kind: "ok" | "err" = "ok") => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, text, kind }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4600);
  }, []);

  const loadConfig = useCallback(async () => {
    const cfg = await api.getConfig();
    setConfig(cfg);
    setSelectedId((prev) => {
      if (prev && cfg.projects.some((p) => p.id === prev)) return prev;
      return cfg.projects[0]?.id ?? null;
    });
    setLoading(false);
    return cfg;
  }, []);

  useEffect(() => {
    loadConfig().catch((e) => {
      toast(String(e), "err");
      setLoading(false);
    });
  }, [loadConfig, toast]);

  // Poll process status for every project (cheap local IPC).
  useEffect(() => {
    if (!config) return;
    let alive = true;
    const tick = async () => {
      const entries = await Promise.all(
        config.projects.map(async (project) => {
          try {
            return [project.id, await api.getStatus(project.id)] as const;
          } catch {
            return null;
          }
        }),
      );
      if (!alive) return;
      const next: Record<string, ProjectStatus> = {};
      for (const entry of entries) if (entry) next[entry[0]] = entry[1];
      setStatuses(next);
      setStatusLoaded(true);
    };
    tick();
    const handle = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(handle);
    };
  }, [config]);

  // State labels of the selected project, used by the issue status picker.
  useEffect(() => {
    if (!selectedId) {
      setStates(null);
      return;
    }
    let alive = true;
    api
      .projectStates(selectedId)
      .then((next) => {
        if (alive) setStates(next);
      })
      .catch(() => {
        if (alive) setStates(null);
      });
    return () => {
      alive = false;
    };
  }, [selectedId]);

  // Current workflow state of every issue on screen, read from GitHub.
  const trackedKey = Array.from(
    new Set([
      ...runs.map((run) => run.issue_identifier),
      ...(state?.attention ?? []).map((item) => item.issue_identifier || ""),
    ]),
  )
    .filter(Boolean)
    .sort()
    .join(",");

  useEffect(() => {
    if (!selectedId || !trackedKey) {
      setIssueStates({});
      return;
    }
    let alive = true;
    const identifiers = trackedKey.split(",");
    const load = async () => {
      try {
        const next = await api.issueStates(selectedId, identifiers);
        if (alive) setIssueStates(next);
      } catch {
        /* the status column stays as it was */
      }
    };
    load();
    const handle = window.setInterval(load, 20000);
    return () => {
      alive = false;
      window.clearInterval(handle);
    };
  }, [selectedId, trackedKey]);

  useEffect(() => {
    if (!selectedId) return;
    const startedAt = statuses[selectedId]?.started_at;
    if (startedAt && Date.now() - startedAt * 1000 < 15000) {
      setGraceUntil((prev) => Math.max(prev, startedAt * 1000 + 15000));
    }
  }, [selectedId, statuses]);

  const selectedProject = config?.projects.find((p) => p.id === selectedId) || null;
  const selectedStatus = selectedId ? statuses[selectedId] : undefined;
  const selectedRunning = Boolean(selectedStatus?.running);
  const selectedAttached = Boolean(selectedStatus?.attached);
  const selectedActive = selectedRunning || selectedAttached;

  // Poll engine state while the selected project runs.
  useEffect(() => {
    if (!selectedId) {
      setState(null);
      return;
    }
    let alive = true;
    const tick = async () => {
      if (!selectedActive) {
        if (alive) {
          setState(null);
        }
        return;
      }
      try {
        const next = await api.getState(selectedId);
        if (alive) {
          setState(next);
          setStateLoaded(true);
          setGraceUntil(0);
        }
      } catch (e) {
        // The overview shows a friendly starting/retrying message; the
        // engine log carries the detail.
      }
    };
    tick();
    const handle = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(handle);
    };
  }, [selectedId, selectedActive]);

  // Run history is slower moving.
  useEffect(() => {
    if (!selectedId || !selectedActive) {
      setRuns([]);
      return;
    }
    let alive = true;
    const tick = async () => {
      try {
        const response = await api.getRuns(selectedId, 30);
        if (alive) {
          setRuns(response.runs || []);
          setRunsLoaded(true);
        }
      } catch {
        if (alive) setRunsLoaded(true);
      }
    };
    tick();
    const handle = window.setInterval(tick, 8000);
    return () => {
      alive = false;
      window.clearInterval(handle);
    };
  }, [selectedId, selectedActive]);

  useEffect(() => {
    setState(null);
    setStateLoaded(false);
    setRuns([]);
    setRunsLoaded(false);
  }, [selectedId]);

  useEffect(() => {
    if (!selectedId) {
      setLogs([]);
      return;
    }
    api
      .getLogs(selectedId)
      .then(setLogs)
      .catch(() => setLogs([]));
  }, [selectedId]);

  useEffect(() => {
    const unlisteners = [
      listen<{ project_id: string; stream: string; line: string }>("engine-log", (event) => {
        const payload = event.payload;
        if (payload.project_id !== selectedIdRef.current) return;
        const at = new Date().toLocaleTimeString("zh-CN", { hour12: false });
        setLogs((prev) => {
          const next = [...prev, { at, stream: payload.stream, line: payload.line }];
          return next.length > 2000 ? next.slice(next.length - 2000) : next;
        });
      }),
      listen<{ project_id: string; code: number | null }>("engine-exit", (event) => {
        const code = event.payload.code;
        if (code !== null && code !== 0) {
          toast(`引擎异常退出（退出码 ${code}），详情见日志`, "err");
        }
      }),
      listen("config-changed", () => {
        loadConfig().catch(() => undefined);
      }),
      listen<{ ok: boolean; message: string }>("dingtalk-result", (event) => {
        if (!event.payload.ok) {
          toast(`钉钉推送失败：${event.payload.message}`, "err");
        }
      }),
      listen<{ project_id: string; message: string }>("startup-error", (event) => {
        toast(event.payload.message, "err");
      }),
    ];
    return () => {
      unlisteners.forEach((pending) => pending.then((unlisten) => unlisten()));
    };
  }, [loadConfig, toast]);

  const runAction = async (action: () => Promise<unknown>, success?: string) => {
    setBusy(true);
    try {
      await action();
      if (success) toast(success, "ok");
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  const pickWorkflow = async () => {
    if (!selectedProject) return;
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Workflow 文件", extensions: ["md"] }],
    });
    if (typeof picked !== "string") return;
    try {
      await api.updateProject({ ...selectedProject, workflow_path: picked });
      await loadConfig();
      toast("已更新 WORKFLOW.md 路径", "ok");
    } catch (e) {
      toast(String(e), "err");
    }
  };

  const openInOpenCode = async (
    identifier: string,
    sessionId?: string | null,
    exact = false,
  ) => {
    if (!selectedProject) return;
    try {
      const result = await api.openInOpenCode(
        selectedProject.id,
        identifier,
        sessionId,
        exact,
      );
      toast(
        result.target === "desktop"
          ? `已在 OpenCode 桌面版打开 #${identifier}`
          : `已在终端打开 #${identifier}`,
        "ok",
      );
    } catch (e) {
      toast(String(e), "err");
    }
  };

  const openDashboard = () => {
    const project = selectedProject || config?.projects[0];
    if (!project) {
      toast("请先添加一个项目", "err");
      return;
    }
    const status = statuses[project.id];
    if (!status?.running && !status?.attached) {
      toast("项目还没启动，看板在引擎运行后才有内容", "err");
      return;
    }
    runAction(() => api.openDashboard(project.id));
  };

  const removeProject = async () => {
    if (!pendingRemove) return;
    setBusy(true);
    try {
      await api.removeProject(pendingRemove.id);
      const name = pendingRemove.name;
      setPendingRemove(null);
      await loadConfig();
      toast(`已移除「${name}」`, "ok");
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  const saveConfig = async (next: AppConfig) => {
    try {
      await api.saveConfig(next);
      await loadConfig();
      toast("设置已保存", "ok");
      return true;
    } catch (e) {
      toast(String(e), "err");
      return false;
    }
  };

  if (loading) {
    return (
      <div className="empty">
        <div className="field-hint">正在加载…</div>
      </div>
    );
  }

  if (!config) {
    return (
      <div className="empty">
        <div className="empty-card">
          <h2>配置读取失败</h2>
          <p>请重新打开应用。</p>
        </div>
      </div>
    );
  }

  const runningCount = Object.values(statuses).filter((s) => s.running).length;
  const pid = selectedId ? statuses[selectedId]?.pid : null;
  const startedAt = selectedId ? statuses[selectedId]?.started_at : null;

  return (
    <div className="app">
      <Sidebar
        config={config}
        selectedId={selectedId}
        statuses={statuses}
        collapsed={sidebarCollapsed}
        onToggle={() =>
          setSidebarCollapsed((prev) => {
            localStorage.setItem("agentdeck.sidebar.collapsed", prev ? "0" : "1");
            return !prev;
          })
        }
        onSelect={setSelectedId}
        onRequestRemove={setPendingRemove}
        onAdd={() => setShowAdd(true)}
        onSettings={() => setShowSettings(true)}
        onOpenDashboard={openDashboard}
        canOpenDashboard={selectedActive}
        onCompose={() => setShowCompose(true)}
      />

      <main className="main">
        <div className="header">
          <div className="header-main">
            <div className="header-title">
              {selectedProject ? selectedProject.name : BRAND.name}
              {selectedProject && (
                <span className={`pill ${selectedRunning ? "ok" : selectedAttached ? "warn" : ""}`}>
                  <span
                    className={`dot ${selectedRunning ? "on" : selectedAttached ? "warn" : "idle"}`}
                  />
                  {selectedRunning ? "运行中" : selectedAttached ? "外部运行中" : "已停止"}
                </span>
              )}
            </div>
            <div className="header-meta">
              {selectedProject ? (
                <>
                  <span className="mono">{selectedProject.workflow_path}</span>
                  <span>端口 {selectedProject.port}</span>
                  {pid && <span>PID {pid}</span>}
                  {startedAt && <span>已运行 {duration(new Date(startedAt * 1000).toISOString())}</span>}
                  {selectedAttached && <span>由终端或其他进程启动，桌面版只负责显示</span>}
                  {runningCount > 0 && <span>{runningCount} 个项目在运行</span>}
                </>
              ) : (
                <span>用一个窗口看 {BRAND.engine} 的进度，并把完成消息推到钉钉</span>
              )}
            </div>
          </div>
          <div className="header-actions">
            {selectedProject && (
              <>
                {selectedRunning ? (
                  <>
                    <button
                      className="btn"
                      disabled={busy}
                      onClick={() =>
                        runAction(() => api.stopProject(selectedProject.id), "已停止")
                      }
                    >
                      <StopIcon size={13} />
                      停止
                    </button>
                    <button
                      className="btn"
                      disabled={busy}
                      onClick={() => {
                        setGraceUntil(Date.now() + 15000);
                        runAction(
                          () => api.restartProject(selectedProject.id),
                          "已重启",
                        );
                      }}
                    >
                      <RestartIcon size={13} />
                      重启
                    </button>
                  </>
                ) : selectedAttached ? null : (
                  <button
                    className="btn primary"
                    disabled={busy || selectedStatus?.workflow_exists === false}
                    title={
                      selectedStatus?.workflow_exists === false
                        ? "先选择存在的 WORKFLOW.md"
                        : undefined
                    }
                    onClick={() => {
                      setGraceUntil(Date.now() + 15000);
                      runAction(
                        () => api.startProject(selectedProject.id),
                        "已启动",
                      );
                    }}
                  >
                    <PlayIcon size={13} />
                    启动
                  </button>
                )}
                {selectedActive && (
                  <button className="btn" onClick={openDashboard}>
                    <DashboardIcon size={13} />
                    看板
                  </button>
                )}
              </>
            )}
            <button className="btn ghost" onClick={() => setShowAdd(true)}>
              <PlusIcon size={14} />
              新建项目
            </button>
          </div>
        </div>

        {selectedProject && selectedStatus && !selectedStatus.workflow_exists && (
          <div className="banner warn">
            <div className="banner-text">
              <strong>找不到 WORKFLOW.md</strong>
              <span className="mono">{selectedProject.workflow_path}</span>
            </div>
            <div className="row" style={{ gap: 8 }}>
              <button className="btn sm" onClick={pickWorkflow}>
                重新选择文件
              </button>
              <button className="btn sm ghost" onClick={() => setShowSettings(true)}>
                打开设置
              </button>
            </div>
          </div>
        )}

        {selectedProject ? (
          <>
            <div className="tabs">
              <button
                className={`tab ${tab === "overview" ? "active" : ""}`}
                onClick={() => setTab("overview")}
              >
                概览
              </button>
              <button
                className={`tab ${tab === "logs" ? "active" : ""}`}
                onClick={() => setTab("logs")}
              >
                日志
              </button>
            </div>
            <div className="content">
              {tab === "overview" ? (
                <Overview
                  state={state}
                  runs={runs}
                  running={selectedActive}
                  graceUntil={graceUntil}
                  statusLoaded={statusLoaded}
                  stateLoaded={stateLoaded}
                  runsLoaded={runsLoaded}
                  projectId={selectedProject.id}
                  states={states}
                  issueStates={issueStates}
                  onOpenUrl={(url) => runAction(() => api.openUrl(url))}
                  onOpenDashboard={openDashboard}
                  onOpenInOpenCode={openInOpenCode}
                  onCommit={(identifier, title) => setCommitTarget({ identifier, title })}
                  onStateChanged={(identifier, label) =>
                    setIssueStates((prev) => ({ ...prev, [identifier]: label }))
                  }
                  onToast={toast}
                />
              ) : (
                <Logs logs={logs} onCopy={(text) => {
                  navigator.clipboard
                    .writeText(text)
                    .then(() => toast("日志已复制", "ok"))
                    .catch(() => toast("复制失败", "err"));
                }} />
              )}
            </div>
          </>
        ) : (
          <div className="content" style={{ display: "grid", placeItems: "center" }}>
            <div className="empty-card">
              <h2>把{BRAND.engine}装进一个窗口</h2>
              <p>
                新建项目只要填 GitHub 仓库和目录，桌面版会生成 WORKFLOW.md、启动{BRAND.engine}、实时显示进度，并在任务完成、失败或需要人工时发钉钉消息。
              </p>
              <div className="row" style={{ justifyContent: "center", gap: 8 }}>
                <button className="btn primary" onClick={() => setShowAdd(true)}>
                  <PlusIcon size={14} />
                  新建项目
                </button>
                <button className="btn" onClick={() => setShowSettings(true)}>
                  先配置钉钉
                </button>
              </div>
            </div>
          </div>
        )}
      </main>

      {showSettings && (
        <Settings
          config={config}
          selectedProjectId={selectedId}
          runningIds={config.projects
            .filter((project) => statuses[project.id]?.running)
            .map((project) => project.id)}
          onClose={() => setShowSettings(false)}
          onSaved={saveConfig}
          onToast={toast}
        />
      )}

      {pendingRemove && (
        <div
          className="modal-backdrop"
          onMouseDown={(e) => e.target === e.currentTarget && setPendingRemove(null)}
        >
          <div className="modal" style={{ width: "min(460px, 100%)" }}>
            <div className="modal-head">
              <div className="modal-title">移除项目</div>
              <button className="icon-btn" onClick={() => setPendingRemove(null)}>
                <CloseIcon size={16} />
              </button>
            </div>
            <div className="modal-body">
              <div style={{ marginBottom: 8 }}>
                确定从桌面版移除「{pendingRemove.name}」？
              </div>
              <div className="field-hint">
                只删除桌面版里的记录，不会删除 WORKFLOW.md、.env、.agentdeck.db 或工作区。
              </div>
              <div className="row" style={{ justifyContent: "flex-end", gap: 8, marginTop: 18 }}>
                <button className="btn" onClick={() => setPendingRemove(null)}>
                  取消
                </button>
                <button className="btn danger" disabled={busy} onClick={removeProject}>
                  移除
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {showAdd && (
        <AddProject
          defaultPort={7678 + config.projects.length}
          defaultToken={config.github_token || ""}
          onClose={() => setShowAdd(false)}
          onCreated={async (project) => {
            setShowAdd(false);
            await loadConfig();
            setSelectedId(project.id);
            toast(`已添加「${project.name}」`, "ok");
          }}
          onToast={toast}
        />
      )}

      {showCompose && (
        <IssueComposer
          projects={config.projects}
          defaultProjectId={selectedId}
          onClose={() => setShowCompose(false)}
          onToast={toast}
          onCreated={(issue) => {
            setShowCompose(false);
            toast(`已创建 issue #${issue.number}`, "ok");
            if (issue.url) api.openUrl(issue.url).catch(() => undefined);
          }}
        />
      )}

      {commitTarget && selectedProject && (
        <CommitDialog
          projectId={selectedProject.id}
          identifier={commitTarget.identifier}
          issueTitle={commitTarget.title}
          onClose={() => setCommitTarget(null)}
          onToast={toast}
          onDone={() => {
            setCommitTarget(null);
          }}
        />
      )}

      <div className="toast-wrap">
        {toasts.map((item) => (
          <div key={item.id} className={`toast ${item.kind}`}>
            {item.text}
          </div>
        ))}
      </div>
    </div>
  );
}
