import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppConfig, Project, WorkflowSettings } from "../types";
import { api } from "../api";
import { BellIcon, CloseIcon, CopyIcon } from "./Icons";
import { ModelSelect } from "./ModelSelect";
import { BRAND } from "../branding";

type Props = {
  config: AppConfig;
  selectedProjectId: string | null;
  runningIds: string[];
  onClose: () => void;
  onSaved: (config: AppConfig) => Promise<boolean>;
  onToast: (text: string, kind?: "ok" | "err") => void;
};

const EVENT_OPTIONS: { value: string; label: string }[] = [
  { value: "session.completed", label: "任务完成" },
  { value: "session.stopped", label: "需要人工（软停止）" },
  { value: "session.failed", label: "任务失败" },
  { value: "session.started", label: "开始执行" },
  { value: "escalation.ci_failure", label: "CI 失败升级" },
  { value: "escalation.merge_completion", label: "合并失败升级" },
  { value: "budget.held", label: "预算拦截" },
  { value: "auto_merge.merged", label: "自动合并完成" },
  { value: "agent.message", label: "Agent 主动消息" },
];

export function Settings({
  config,
  selectedProjectId,
  runningIds,
  onClose,
  onSaved,
  onToast,
}: Props) {
  const [draft, setDraft] = useState<AppConfig>(() => structuredClone(config));
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [relay, setRelay] = useState<{ port: number; running: boolean } | null>(null);
  const [modelsList, setModelsList] = useState<string[]>([]);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [models, setModels] = useState<Record<string, string>>({});
  const [initialModels, setInitialModels] = useState<Record<string, string>>({});
  const [workspaceRoots, setWorkspaceRoots] = useState<Record<string, string>>({});
  const [settings, setSettings] = useState<Record<string, WorkflowSettings>>({});
  const [initialSettings, setInitialSettings] = useState<Record<string, WorkflowSettings>>({});

  useEffect(() => {
    api
      .relayInfo()
      .then(setRelay)
      .catch(() => setRelay(null));
  }, []);

  useEffect(() => {
    api
      .listModels()
      .then((info) => {
        setModelsList(info.models);
        setModelsError(info.error);
      })
      .catch((e) => setModelsError(String(e)));
  }, []);

  useEffect(() => {
    let alive = true;
    (async () => {
      const entries = await Promise.all(
        config.projects.map(async (project) => {
          const [model, projectSettings, workspaceRoot] = await Promise.all([
            api.readProjectModel(project.id).catch(() => ""),
            api.readWorkflowSettings(project.id).catch(() => null),
            api.readWorkspaceRoot(project.id).catch(() => ""),
          ]);
          return [project.id, model, projectSettings, workspaceRoot] as const;
        }),
      );
      if (!alive) return;
      const modelMap: Record<string, string> = {};
      const settingsMap: Record<string, WorkflowSettings> = {};
      const rootMap: Record<string, string> = {};
      for (const [id, model, projectSettings, workspaceRoot] of entries) {
        modelMap[id] = model;
        if (projectSettings) settingsMap[id] = projectSettings;
        rootMap[id] = workspaceRoot;
      }
      setWorkspaceRoots(rootMap);
      setModels(modelMap);
      setInitialModels(modelMap);
      setSettings(settingsMap);
      setInitialSettings(settingsMap);
    })();
    return () => {
      alive = false;
    };
  }, [config.projects]);

  const selectedProject = useMemo(
    () => draft.projects.find((p) => p.id === selectedProjectId) || draft.projects[0] || null,
    [draft.projects, selectedProjectId],
  );

  const snippet = useMemo(() => {
    if (!selectedProject) return "";
    const events = draft.dingtalk.events.length
      ? draft.dingtalk.events
      : ["session.completed", "session.stopped", "session.failed"];
    return [
      "notifications:",
      "  - kind: webhook",
      `    url: http://127.0.0.1:${draft.relay_port}/notify/${selectedProject.id}`,
      "    events:",
      ...events.map((e) => `      - ${e}`),
    ].join("\n");
  }, [draft.relay_port, draft.dingtalk.events, selectedProject]);

  const updateProject = (id: string, patch: Partial<Project>) => {
    setDraft((prev) => ({
      ...prev,
      projects: prev.projects.map((p) => (p.id === id ? { ...p, ...patch } : p)),
    }));
  };

  const toggleEvent = (event: string) => {
    setDraft((prev) => {
      const has = prev.dingtalk.events.includes(event);
      return {
        ...prev,
        dingtalk: {
          ...prev.dingtalk,
          events: has
            ? prev.dingtalk.events.filter((e) => e !== event)
            : [...prev.dingtalk.events, event],
        },
      };
    });
  };

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onToast("已复制到剪贴板", "ok");
    } catch {
      onToast("复制失败，请手动选择文本", "err");
    }
  };

  const save = async (): Promise<boolean> => {
    setSaving(true);
    try {
      const changedSettings: string[] = [];
      for (const project of draft.projects) {
        const nextModel = models[project.id] ?? "";
        const previousModel = initialModels[project.id] ?? "";
        if (nextModel !== previousModel) {
          await api.writeProjectModel(project.id, nextModel);
        }

        const nextSettings = settings[project.id];
        const previousSettings = initialSettings[project.id];
        if (
          nextSettings &&
          previousSettings &&
          JSON.stringify(nextSettings) !== JSON.stringify(previousSettings)
        ) {
          await api.writeWorkflowSettings(project.id, nextSettings);
          changedSettings.push(project.id);
        }
      }
      const ok = await onSaved(draft);
      if (ok) {
        setInitialModels({ ...models });
        setInitialSettings({ ...settings });
        const needsRestart = changedSettings.some((id) => runningIds.includes(id));
        if (needsRestart) {
          onToast("已保存；轮询/并发配置需要重启项目后生效", "ok");
        }
      }
      return ok;
    } catch (e) {
      onToast(String(e), "err");
      return false;
    } finally {
      setSaving(false);
    }
  };

  const updateSettings = (id: string, patch: Partial<WorkflowSettings>) => {
    setSettings((prev) => {
      const base: WorkflowSettings = prev[id] ?? {
        poll_interval_ms: null,
        review_poll_interval_ms: null,
        label_poll_interval_ms: null,
        debounce_ms: null,
        max_continuation_turns: null,
        max_concurrent_agents: null,
        max_daily_cost_usd: null,
      };
      return { ...prev, [id]: { ...base, ...patch } };
    });
  };

  const seconds = (ms: number | null | undefined) =>
    ms === null || ms === undefined ? "" : Math.round(ms / 1000);
  const milliseconds = (value: string) =>
    value === "" ? null : Math.max(0, Math.round(Number(value) * 1000));

  const testDingTalk = async () => {
    setTesting(true);
    const ok = await save();
    if (!ok) {
      setTesting(false);
      return;
    }
    try {
      const message = await api.testDingTalk();
      onToast(message, "ok");
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setTesting(false);
    }
  };

  const removeProject = async (project: Project) => {
    if (confirmRemove !== project.id) {
      setConfirmRemove(project.id);
      return;
    }
    try {
      await api.removeProject(project.id);
      setConfirmRemove(null);
      const next = { ...draft, projects: draft.projects.filter((p) => p.id !== project.id) };
      setDraft(next);
      setModels((prev) => {
        const copy = { ...prev };
        delete copy[project.id];
        return copy;
      });
      onToast(`已移除项目「${project.name}」`, "ok");
    } catch (e) {
      onToast(String(e), "err");
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal">
        <div className="modal-head">
          <div className="modal-title">设置</div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </div>

        <div className="modal-body">
          <div className="field-group">
            <div className="field-group-title">运行</div>
            <div className="field-group-desc">
              引擎可执行文件、开机自启和本地通知服务。桌面版会用它来启动和停止项目。
            </div>

            <div className="field">
              <label>引擎路径（可选）</label>
              <div className="row">
                <input
                  type="text"
                  style={{ flex: 1 }}
                  value={draft.engine_path}
                  onChange={(e) => setDraft({ ...draft, engine_path: e.target.value })}
                />
                <button
                  className="btn sm"
                  onClick={async () => {
                    const info = await api.detectEngine();
                    if (info.found) {
                      const source = info.bundled ? "内置" : "系统";
                      onToast(
                        `已找到${source}引擎${info.version ? `（${info.version}）` : ""}`,
                        "ok",
                      );
                    } else {
                      onToast(info.error || "未找到引擎", "err");
                    }
                  }}
                >
                  检测
                </button>
              </div>
              <div className="field-hint">
                留空时使用 App 内置的引擎；填写后会优先使用指定路径，找不到时再依次在
                ~/.local/bin、/opt/homebrew/bin 等常见位置查找。
              </div>
            </div>

            <div className="field-row">
              <div className="field">
                <label>通知转发端口</label>
                <input
                  type="number"
                  value={draft.relay_port}
                  onChange={(e) => setDraft({ ...draft, relay_port: Number(e.target.value) })}
                />
                <div className="field-hint">本地 webhook 监听端口，默认 7679。</div>
              </div>
            </div>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={draft.notify_os}
                onChange={(e) => setDraft({ ...draft, notify_os: e.target.checked })}
              />
              <span className="toggle-text">
                <div className="toggle-title">macOS 系统通知</div>
                <div className="toggle-desc">任务完成、失败或需要人工时弹系统通知。</div>
              </span>
            </label>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={draft.autostart}
                onChange={(e) => setDraft({ ...draft, autostart: e.target.checked })}
              />
              <span className="toggle-text">
                <div className="toggle-title">登录时自动启动</div>
                <div className="toggle-desc">开机后自动打开 {BRAND.name}。</div>
              </span>
            </label>
          </div>

          <div className="field-group">
            <div className="field-group-title">
              <span className="row" style={{ gap: 7 }}>
                <BellIcon size={14} />
                钉钉机器人
              </span>
            </div>
            <div className="field-group-desc">
              在钉钉群「群设置 → 智能群助手 → 添加机器人 → 自定义」里拿到 Webhook；如果开启了「加签」，把密钥填到下面。
            </div>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={draft.dingtalk.enabled}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    dingtalk: { ...draft.dingtalk, enabled: e.target.checked },
                  })
                }
              />
              <span className="toggle-text">
                <div className="toggle-title">启用钉钉推送</div>
                <div className="toggle-desc">把下面勾选的事件转发到钉钉群。</div>
              </span>
            </label>

            <div className="field">
              <label>Webhook 地址</label>
              <input
                type="text"
                placeholder="https://oapi.dingtalk.com/robot/send?access_token=..."
                value={draft.dingtalk.webhook_url}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    dingtalk: { ...draft.dingtalk, webhook_url: e.target.value },
                  })
                }
              />
            </div>

            <div className="field">
              <label>加签密钥（可选）</label>
              <input
                type="password"
                placeholder="SEC..."
                value={draft.dingtalk.secret}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    dingtalk: { ...draft.dingtalk, secret: e.target.value },
                  })
                }
              />
              <div className="field-hint">机器人安全设置里选「加签」时填写；选「自定义关键词」时留空。</div>
            </div>

            <div className="field">
              <label>@ 手机号（可选，逗号分隔）</label>
              <input
                type="text"
                placeholder="13800000000, 13900000000"
                value={draft.dingtalk.at_mobiles.join(", ")}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    dingtalk: {
                      ...draft.dingtalk,
                      at_mobiles: e.target.value
                        .split(",")
                        .map((s) => s.trim())
                        .filter(Boolean),
                    },
                  })
                }
              />
            </div>

            <div className="field">
              <label>推送哪些事件</label>
              <div className="event-grid">
                {EVENT_OPTIONS.map((option) => (
                  <label key={option.value} className="row" style={{ gap: 7, padding: "3px 0" }}>
                    <input
                      type="checkbox"
                      checked={draft.dingtalk.events.includes(option.value)}
                      onChange={() => toggleEvent(option.value)}
                      style={{ accentColor: "var(--accent)" }}
                    />
                    <span>{option.label}</span>
                    <span className="field-hint mono">{option.value}</span>
                  </label>
                ))}
              </div>
            </div>

            <div className="row">
              <button className="btn sm" onClick={testDingTalk} disabled={testing || saving}>
                {testing ? "发送中…" : "发送测试消息"}
              </button>
              <span className="field-hint">会先保存设置，再发送一条测试消息。</span>
            </div>
          </div>

          <div className="field-group">
            <div className="field-group-title">接入到 WORKFLOW.md</div>
            <div className="field-group-desc">
              把下面这段加到 {selectedProject ? selectedProject.name : "项目"} 的 WORKFLOW.md 末尾（和 tracker、agent
              同级）。引擎会用它把事件推给桌面版，再由桌面版转成钉钉消息。
            </div>
            <div className="row" style={{ marginBottom: 10 }}>
              <span className={`pill ${relay?.running ? "ok" : "err"}`}>
                <span className={`dot ${relay?.running ? "on" : "err"}`} />
                {relay?.running
                  ? `本地转发监听中 · 127.0.0.1:${relay.port}`
                  : "本地转发未启动"}
              </span>
              <span className="field-hint">端口改动需要保存后生效。</span>
            </div>
            <div className="code-block">
              <button className="btn sm copy" onClick={() => copy(snippet)}>
                <CopyIcon size={12} />
                复制
              </button>
              {snippet || "先在左侧添加一个项目。"}
            </div>
          </div>

          <div className="field-group">
            <div className="field-group-title">项目</div>
            <div className="field-group-desc">
              修改端口后，如果项目正在运行，保存时会自动重启。移除项目只会删除桌面版的记录，不会动 WORKFLOW.md。
            </div>
            {draft.projects.length === 0 && <div className="field-hint">还没有项目。</div>}
            {draft.projects.map((project) => (
              <div className="project-edit" key={project.id}>
                <div className="project-edit-head">
                  <input
                    type="text"
                    value={project.name}
                    onChange={(e) => updateProject(project.id, { name: e.target.value })}
                    style={{ flex: 1 }}
                  />
                  <button
                    className="btn sm danger"
                    onClick={() => removeProject(project)}
                  >
                    {confirmRemove === project.id ? "确认移除" : "移除"}
                  </button>
                </div>
                <div className="field-row">
                  <div className="field">
                    <label>端口</label>
                    <input
                      type="number"
                      value={project.port}
                      onChange={(e) => updateProject(project.id, { port: Number(e.target.value) })}
                    />
                  </div>
                  <div className="field">
                    <label>.env 文件（可选）</label>
                    <input
                      type="text"
                      placeholder="留空则用默认 .env"
                      value={project.env_file || ""}
                      onChange={(e) => updateProject(project.id, { env_file: e.target.value || null })}
                    />
                  </div>
                </div>
                <div className="field-row">
                  <div className="field">
                    <label>GitHub 仓库</label>
                    <input
                      type="text"
                      placeholder="owner/repo"
                      value={project.repo}
                      onChange={(e) => updateProject(project.id, { repo: e.target.value })}
                    />
                    <div className="field-hint">提想法时往这个仓库建 issue。</div>
                  </div>
                  <div className="field">
                    <label>基础分支</label>
                    <input
                      type="text"
                      placeholder="main"
                      value={project.base_branch}
                      onChange={(e) => updateProject(project.id, { base_branch: e.target.value })}
                    />
                    <div className="field-hint">agentdeck-assets 分支从这里切出。</div>
                  </div>
                </div>
                <div className="field">
                  <label>模型</label>
                  <ModelSelect
                    value={models[project.id] ?? ""}
                    models={modelsList}
                    onChange={(value) => setModels({ ...models, [project.id]: value })}
                  />
                  <div className="field-hint">
                    {modelsError
                      ? `读取模型列表失败：${modelsError}`
                      : "写入 WORKFLOW.md 的 agent 设置块。opencode 的免费模型有小时额度，建议选 OpenRouter 模型。"}
                  </div>
                </div>

                <details className="project-advanced">
                  <summary>轮询与并发</summary>
                  <div className="field-row">
                    <div className="field">
                      <label>issue 轮询（秒）</label>
                      <input
                        type="number"
                        value={seconds(settings[project.id]?.poll_interval_ms)}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            poll_interval_ms: milliseconds(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div className="field">
                      <label>PR 评论轮询（秒）</label>
                      <input
                        type="number"
                        value={seconds(settings[project.id]?.review_poll_interval_ms)}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            review_poll_interval_ms: milliseconds(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                  <div className="field-row">
                    <div className="field">
                      <label>标签命令轮询（秒）</label>
                      <input
                        type="number"
                        value={seconds(settings[project.id]?.label_poll_interval_ms)}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            label_poll_interval_ms: milliseconds(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div className="field">
                      <label>评论防抖（秒）</label>
                      <input
                        type="number"
                        value={seconds(settings[project.id]?.debounce_ms)}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            debounce_ms: milliseconds(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                  <div className="field-row">
                    <div className="field">
                      <label>最多自动修复轮次</label>
                      <input
                        type="number"
                        value={settings[project.id]?.max_continuation_turns ?? ""}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            max_continuation_turns:
                              e.target.value === "" ? null : Number(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div className="field">
                      <label>并发数</label>
                      <input
                        type="number"
                        value={settings[project.id]?.max_concurrent_agents ?? ""}
                        onChange={(e) =>
                          updateSettings(project.id, {
                            max_concurrent_agents:
                              e.target.value === "" ? null : Number(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                  <div className="field">
                    <label>每日费用上限（美元，留空不限）</label>
                    <input
                      type="number"
                      value={settings[project.id]?.max_daily_cost_usd ?? ""}
                      onChange={(e) =>
                        updateSettings(project.id, {
                          max_daily_cost_usd:
                            e.target.value === "" ? null : Number(e.target.value),
                        })
                      }
                    />
                  </div>
                  <div className="field-hint">
                    保存后会自动校验；轮询、反馈和并发配置需要重启项目才生效。
                  </div>
                </details>

                <div className="field">
                  <label>工作区目录</label>
                  <input type="text" value={workspaceRoots[project.id] ?? ""} readOnly />
                  <div className="field-hint">引擎按 issue 编号在这里创建工作区。</div>
                </div>

                <div className="field">
                  <label>WORKFLOW.md</label>
                  <div className="row">
                    <input
                      type="text"
                      style={{ flex: 1 }}
                      value={project.workflow_path}
                      onChange={(e) => updateProject(project.id, { workflow_path: e.target.value })}
                    />
                    <button
                      className="btn sm"
                      onClick={async () => {
                        const picked = await open({
                          multiple: false,
                          directory: false,
                          filters: [{ name: "Workflow 文件", extensions: ["md"] }],
                        });
                        if (typeof picked === "string") {
                          updateProject(project.id, { workflow_path: picked });
                        }
                      }}
                    >
                      选择
                    </button>
                  </div>
                </div>
                <label className="row" style={{ gap: 7 }}>
                  <input
                    type="checkbox"
                    checked={project.auto_start}
                    onChange={(e) => updateProject(project.id, { auto_start: e.target.checked })}
                    style={{ accentColor: "var(--accent)" }}
                  />
                  <span className="field-hint">打开桌面版时自动启动这个项目</span>
                </label>
              </div>
            ))}
          </div>

          <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
            <button className="btn" onClick={onClose}>
              取消
            </button>
            <button
              className="btn primary"
              disabled={saving}
              onClick={async () => {
                const ok = await save();
                if (ok) onClose();
              }}
            >
              {saving ? "保存中…" : "保存"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
