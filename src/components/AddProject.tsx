import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { homeDir } from "@tauri-apps/api/path";
import { api } from "../api";
import type { CreateProjectResult, NewProjectInput, Project } from "../types";
import { CloseIcon, CopyIcon } from "./Icons";
import { ModelSelect } from "./ModelSelect";

type Props = {
  defaultPort: number;
  defaultToken: string;
  onClose: () => void;
  onCreated: (project: Project) => void;
  onToast: (text: string, kind?: "ok" | "err") => void;
};

const DEFAULTS = {
  status_todo: "status:todo",
  status_doing: "status:doing",
  status_review: "status:review",
  status_done: "status:done",
};

export function AddProject({ defaultPort, defaultToken, onClose, onCreated, onToast }: Props) {
  const [mode, setMode] = useState<"new" | "import">("new");
  const [home, setHome] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<CreateProjectResult | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  const [dirTouched, setDirTouched] = useState(false);

  const [repo, setRepo] = useState("");
  const [directory, setDirectory] = useState("");
  const [baseBranch, setBaseBranch] = useState("main");
  const [token, setToken] = useState(defaultToken);
  const [agentKind, setAgentKind] = useState("opencode");
  const [model, setModel] = useState("openrouter/deepseek/deepseek-v4.1-flash-1017");
  const [models, setModels] = useState<string[]>([]);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [concurrency, setConcurrency] = useState(2);
  const [port, setPort] = useState(defaultPort);
  const [todo, setTodo] = useState(DEFAULTS.status_todo);
  const [doing, setDoing] = useState(DEFAULTS.status_doing);
  const [review, setReview] = useState(DEFAULTS.status_review);
  const [done, setDone] = useState(DEFAULTS.status_done);
  const [createLabels, setCreateLabels] = useState(true);
  const [showAdvanced, setShowAdvanced] = useState(false);

  // Import mode state
  const [importPath, setImportPath] = useState("");
  const [importName, setImportName] = useState("");
  const [importPort, setImportPort] = useState(defaultPort);

  useEffect(() => {
    homeDir()
      .then(setHome)
      .catch(() => setHome(""));
  }, []);

  useEffect(() => {
    api
      .listModels()
      .then((info) => {
        setModels(info.models);
        setModelsError(info.error);
      })
      .catch((e) => setModelsError(String(e)));
  }, []);

  const input = (): NewProjectInput => ({
    name: "",
    repo: repo.trim(),
    directory,
    base_branch: baseBranch.trim() || "main",
    agent_kind: agentKind,
    model: model.trim(),
    max_concurrent: concurrency,
    port,
    status_todo: todo.trim(),
    status_doing: doing.trim(),
    status_review: review.trim(),
    status_done: done.trim(),
    token: token.trim() || null,
    create_labels: createLabels,
  });

  const applyRepo = (value: string) => {
    setRepo(value);
    const repoName = value.split("/")[1]?.trim();
    if (!dirTouched && home) {
      setDirectory(repoName ? `${home}/AgentDeck/${repoName}` : `${home}/AgentDeck`);
    }
  };

  const submit = async () => {
    if (!repo.includes("/")) {
      onToast("仓库要写成 owner/repo", "err");
      return;
    }
    if (!directory) {
      onToast("请填写项目目录", "err");
      return;
    }
    setBusy(true);
    try {
      const created = await api.createProject(input());
      setResult(created);
      if (!created.valid) {
        onToast("项目已创建，但 WORKFLOW.md 校验没通过，请看下面的提示", "err");
      }
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  const doPreview = async () => {
    try {
      setPreview(await api.previewProject(input()));
    } catch (e) {
      onToast(String(e), "err");
    }
  };

  const submitImport = async () => {
    if (!importPath) {
      onToast("请选择 WORKFLOW.md", "err");
      return;
    }
    setBusy(true);
    try {
      const project = await api.addProject(importName, importPath, importPort);
      onCreated(project);
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  const pickDirectory = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") {
      setDirectory(picked);
      setDirTouched(true);
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal" style={{ width: "min(720px, 100%)" }}>
        <div className="modal-head">
          <div className="modal-title">新建项目</div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </div>

        <div className="modal-body">
          {result ? (
            <div>
              <div className={`pill ${result.valid ? "ok" : "warn"}`} style={{ marginBottom: 12 }}>
                {result.valid ? "WORKFLOW.md 校验通过" : "WORKFLOW.md 校验有警告"}
              </div>
              {result.validation && (
                <pre className="code-block" style={{ marginBottom: 12, whiteSpace: "pre-wrap" }}>
                  {result.validation}
                </pre>
              )}
              {result.warnings.length > 0 && (
                <div className="field-group">
                  <div className="field-group-title">需要注意</div>
                  {result.warnings.map((warning, index) => (
                    <div className="field-hint" key={index} style={{ marginBottom: 6 }}>
                      · {warning}
                    </div>
                  ))}
                </div>
              )}
              <div className="row" style={{ justifyContent: "flex-end" }}>
                <button className="btn primary" onClick={() => onCreated(result.project)}>
                  完成
                </button>
              </div>
            </div>
          ) : (
            <>
              <div className="mode-switch">
                <button
                  className={`mode ${mode === "new" ? "active" : ""}`}
                  onClick={() => setMode("new")}
                >
                  新建项目
                </button>
                <button
                  className={`mode ${mode === "import" ? "active" : ""}`}
                  onClick={() => setMode("import")}
                >
                  导入已有 WORKFLOW.md
                </button>
              </div>

              {mode === "new" ? (
                <>
                  <div className="field-group-desc" style={{ marginBottom: 12 }}>
                    填仓库和目录，桌面版会生成一份可直接用的 WORKFLOW.md：标签
                    <code> {DEFAULTS.status_todo} → {DEFAULTS.status_doing} → {DEFAULTS.status_review} </code>
                    流转，跑完自动提交、推送并创建 PR。
                  </div>

                  <div className="field">
                    <label>GitHub 仓库</label>
                    <input
                      type="text"
                      placeholder="owner/repo"
                      value={repo}
                      onChange={(e) => applyRepo(e.target.value)}
                    />
                    <div className="field-hint">项目名直接用 owner/repo。</div>
                  </div>

                  <div className="field">
                    <label>项目目录</label>
                    <div className="row">
                      <input
                        type="text"
                        style={{ flex: 1 }}
                        value={directory}
                        placeholder={home ? `${home}/AgentDeck/repo` : "/path/to/project"}
                        onChange={(e) => {
                          setDirectory(e.target.value);
                          setDirTouched(true);
                        }}
                      />
                      <button className="btn sm" onClick={pickDirectory}>
                        选择
                      </button>
                    </div>
                    <div className="field-hint">
                      WORKFLOW.md 和 .agentdeck.db 会放在这里，目录不存在会自动创建。
                    </div>
                  </div>

                  <div className="field-row">
                    <div className="field">
                      <label>基础分支</label>
                      <input
                        type="text"
                        value={baseBranch}
                        onChange={(e) => setBaseBranch(e.target.value)}
                      />
                    </div>
                    <div className="field">
                      <label>端口</label>
                      <input
                        type="number"
                        value={port}
                        onChange={(e) => setPort(Number(e.target.value))}
                      />
                    </div>
                  </div>

                  <div className="field">
                    <label>GitHub Token</label>
                    <input
                      type="password"
                      placeholder="ghp_... / github_pat_..."
                      value={token}
                      onChange={(e) => setToken(e.target.value)}
                    />
                    <div className="field-hint">
                      需要 repo 权限（读代码、写分支、建 PR、建标签）。会写入项目目录的 .env
                      （AGENTDECK_GITHUB_TOKEN 和 GH_TOKEN），文件权限 600。
                    </div>
                  </div>

                  <label className="toggle-row">
                    <input
                      type="checkbox"
                      checked={createLabels}
                      onChange={(e) => setCreateLabels(e.target.checked)}
                      style={{ accentColor: "var(--accent)" }}
                    />
                    <span className="toggle-text">
                      <div className="toggle-title">自动创建状态标签</div>
                      <div className="toggle-desc">
                        仓库里没有 {todo} / {doing} / {review} / {done} 时自动创建。
                      </div>
                    </span>
                  </label>

                  <div className="field-row">
                    <div className="field">
                      <label>Agent</label>
                      <select value={agentKind} onChange={(e) => setAgentKind(e.target.value)}>
                        <option value="opencode">opencode</option>
                        <option value="claude-code">claude-code</option>
                        <option value="codex">codex</option>
                      </select>
                    </div>
                    <div className="field">
                      <label>并发数</label>
                      <input
                        type="number"
                        value={concurrency}
                        onChange={(e) => setConcurrency(Number(e.target.value))}
                      />
                    </div>
                  </div>

                  <div className="field">
                    <label>模型</label>
                    <ModelSelect value={model} models={models} onChange={setModel} />
                    <div className="field-hint">
                      {modelsError
                        ? `读取模型列表失败：${modelsError}`
                        : "opencode 的免费模型有每小时额度，用完后会一直重试到重置。建议选 OpenRouter 模型，走你自己的额度。"}
                    </div>
                  </div>

                  <button
                    className="btn sm ghost"
                    style={{ marginBottom: 10 }}
                    onClick={() => setShowAdvanced((v) => !v)}
                  >
                    {showAdvanced ? "收起状态标签" : "自定义状态标签"}
                  </button>

                  {showAdvanced && (
                    <div className="field-row">
                      <div className="field">
                        <label>待办</label>
                        <input type="text" value={todo} onChange={(e) => setTodo(e.target.value)} />
                      </div>
                      <div className="field">
                        <label>进行中</label>
                        <input type="text" value={doing} onChange={(e) => setDoing(e.target.value)} />
                      </div>
                      <div className="field">
                        <label>待评审</label>
                        <input type="text" value={review} onChange={(e) => setReview(e.target.value)} />
                      </div>
                      <div className="field">
                        <label>完成</label>
                        <input type="text" value={done} onChange={(e) => setDone(e.target.value)} />
                      </div>
                    </div>
                  )}

                  <div className="row" style={{ justifyContent: "space-between", marginTop: 6 }}>
                    <button className="btn sm ghost" onClick={doPreview}>
                      <CopyIcon size={13} />
                      预览 WORKFLOW.md
                    </button>
                    <div className="row" style={{ gap: 8 }}>
                      <button className="btn" onClick={onClose}>
                        取消
                      </button>
                      <button className="btn primary" onClick={submit} disabled={busy}>
                        {busy ? "创建中…" : "创建项目"}
                      </button>
                    </div>
                  </div>

                  {preview && (
                    <pre
                      className="code-block"
                      style={{ marginTop: 12, maxHeight: 320, overflow: "auto", whiteSpace: "pre" }}
                    >
                      {preview}
                    </pre>
                  )}
                </>
              ) : (
                <>
                  <div className="field">
                    <label>WORKFLOW.md</label>
                    <div className="row">
                      <input
                        type="text"
                        style={{ flex: 1 }}
                        placeholder="/path/to/project/WORKFLOW.md"
                        value={importPath}
                        onChange={(e) => setImportPath(e.target.value)}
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
                            setImportPath(picked);
                            if (!importName) {
                              const parts = picked.split("/");
                              setImportName(parts[parts.length - 2] || "");
                            }
                          }
                        }}
                      >
                        选择文件
                      </button>
                    </div>
                  </div>
                  <div className="field-row">
                    <div className="field">
                      <label>名称</label>
                      <input
                        type="text"
                        value={importName}
                        onChange={(e) => setImportName(e.target.value)}
                      />
                    </div>
                    <div className="field">
                      <label>端口</label>
                      <input
                        type="number"
                        value={importPort}
                        onChange={(e) => setImportPort(Number(e.target.value))}
                      />
                    </div>
                  </div>
                  <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
                    <button className="btn" onClick={onClose}>
                      取消
                    </button>
                    <button className="btn primary" onClick={submitImport} disabled={busy}>
                      {busy ? "添加中…" : "添加"}
                    </button>
                  </div>
                </>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
