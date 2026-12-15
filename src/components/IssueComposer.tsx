import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { CreatedIssue, IssueDraft, IssueKind, Project } from "../types";
import { CloseIcon, IdeaIcon } from "./Icons";

type Props = {
  projects: Project[];
  defaultProjectId: string | null;
  onClose: () => void;
  onToast: (text: string, kind?: "ok" | "err") => void;
  onCreated: (issue: CreatedIssue) => void;
};

const KINDS: { value: IssueKind; label: string; hint: string }[] = [
  { value: "bug", label: "Bug", hint: "现有功能出错，agent 会先复现再修" },
  { value: "requirement", label: "需求", hint: "目标明确，agent 会直接实现" },
  { value: "idea", label: "想法", hint: "方案还没定，先讨论，agent 不会动手" },
];

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "gif", "webp", "heic"];

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

type DraftState = { draft: IssueDraft; title: string; body: string };

export function IssueComposer({
  projects,
  defaultProjectId,
  onClose,
  onToast,
  onCreated,
}: Props) {
  const [projectId, setProjectId] = useState(
    defaultProjectId || projects[0]?.id || "",
  );
  const [text, setText] = useState("");
  const [drafts, setDrafts] = useState<Partial<Record<IssueKind, DraftState>>>({});
  const [kind, setKind] = useState<IssueKind>("bug");
  const [images, setImages] = useState<string[]>([]);
  const [busy, setBusy] = useState<"draft" | "create" | null>(null);

  const project = projects.find((item) => item.id === projectId) || null;
  const current = drafts[kind] ?? null;

  useEffect(() => {
    setDrafts({});
  }, [projectId]);

  const updateDraft = (patch: Partial<Pick<DraftState, "title" | "body">>) => {
    setDrafts((prev) => {
      const entry = prev[kind];
      if (!entry) return prev;
      return { ...prev, [kind]: { ...entry, ...patch } };
    });
  };

  const pickImages = async () => {
    try {
      const picked = await open({
        multiple: true,
        directory: false,
        filters: [{ name: "图片", extensions: IMAGE_EXTENSIONS }],
      });
      if (!picked) return;
      const paths = typeof picked === "string" ? [picked] : picked;
      setImages((prev) => [...prev, ...paths.filter((path) => !prev.includes(path))]);
    } catch (e) {
      onToast(String(e), "err");
    }
  };

  const organize = async () => {
    if (!projectId) {
      onToast("先选一个项目", "err");
      return;
    }
    if (!text.trim()) {
      onToast("先写点内容", "err");
      return;
    }
    setBusy("draft");
    try {
      const next = await api.draftIssue(projectId, text, kind);
      setDrafts((prev) => ({
        ...prev,
        [kind]: { draft: next, title: next.title, body: next.body },
      }));
      if (next.source === "fallback") {
        onToast("没找到可用的 agent CLI，先按原文整理，可以手动改", "err");
      }
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(null);
    }
  };

  const create = async () => {
    if (!projectId) {
      onToast("先选一个项目", "err");
      return;
    }
    if (!current) {
      onToast("先点「整理成 issue」生成草稿", "err");
      return;
    }
    if (!current.title.trim()) {
      onToast("标题不能为空", "err");
      return;
    }
    setBusy("create");
    try {
      const created = await api.createIssue(
        projectId,
        current.title,
        current.body,
        kind,
        images,
      );
      if (created.warnings.length > 0) {
        onToast(`issue 已创建，但有附件没传上去：${created.warnings.join("；")}`, "err");
      }
      onCreated(created);
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(null);
    }
  };

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div className="modal" style={{ width: "min(760px, 100%)" }}>
        <div className="modal-head">
          <div className="modal-title">
            <IdeaIcon size={16} /> 提想法 / 需求 / Bug
          </div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </div>

        <div className="modal-body">
          <div className="field">
            <label>项目</label>
            <select value={projectId} onChange={(e) => setProjectId(e.target.value)}>
              {projects.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}
                  {item.repo ? ` · ${item.repo}` : ""}
                </option>
              ))}
            </select>
            {project && !project.repo && (
              <div className="field-hint">
                这个项目没有记录仓库地址，创建 issue 时会在 WORKFLOW.md 里找。
              </div>
            )}
          </div>

          <div className="field">
            <label>类型</label>
            <div className="mode-switch">
              {KINDS.map((item) => (
                <button
                  key={item.value}
                  className={`mode ${kind === item.value ? "active" : ""}`}
                  onClick={() => setKind(item.value)}
                  title={item.hint}
                  disabled={busy !== null}
                >
                  {item.label}
                </button>
              ))}
            </div>
            <div className="field-hint">{KINDS.find((item) => item.value === kind)?.hint}</div>
          </div>

          <div className="field">
            <label>描述</label>
            <textarea
              className="composer-text"
              rows={5}
              placeholder="例如：登录页的提交按钮点击后没有反应，控制台返回 500；设计稿里按钮是蓝色，hover 时颜色加深。"
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
            <div className="field-hint">
              写清楚现象或期望的效果即可，整理成 issue 由本机 agent 完成，不会直接改代码。
            </div>
          </div>

          <div className="field">
            <label>附件</label>
            <div className="row" style={{ gap: 8 }}>
              <button className="btn sm" onClick={pickImages} disabled={busy !== null}>
                选择图片
              </button>
              {images.length === 0 && (
                <span className="field-hint">截图会传到仓库的 agentdeck-assets 分支</span>
              )}
            </div>
            {images.length > 0 && (
              <div className="composer-files">
                {images.map((path) => (
                  <span className="composer-file" key={path} title={path}>
                    {baseName(path)}
                    <button
                      className="composer-file-x"
                      onClick={() => setImages((prev) => prev.filter((item) => item !== path))}
                    >
                      <CloseIcon size={11} />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          {current ? (
            <>
              <div className="field">
                <label>标题</label>
                <input
                  type="text"
                  value={current.title}
                  onChange={(e) => updateDraft({ title: e.target.value })}
                />
              </div>

              <div className="field">
                <label>正文</label>
                <textarea
                  className="composer-text"
                  rows={10}
                  value={current.body}
                  onChange={(e) => updateDraft({ body: e.target.value })}
                />
              </div>

              {current.draft.questions.length > 0 && (
                <div className="field">
                  <label>建议补充</label>
                  {current.draft.questions.map((question, index) => (
                    <div className="field-hint" key={index} style={{ marginBottom: 4 }}>
                      · {question}
                    </div>
                  ))}
                </div>
              )}
            </>
          ) : (
            <div className="composer-empty">
              {`还没有${KINDS.find((item) => item.value === kind)?.label}草稿，点「整理成 issue」生成。`}
            </div>
          )}

          <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
            <button className="btn ghost" onClick={onClose}>
              取消
            </button>
            <button className="btn" onClick={organize} disabled={busy !== null}>
              {busy === "draft" ? "整理中…" : current ? "重新整理" : "整理成 issue"}
            </button>
            <button
              className="btn primary"
              onClick={create}
              disabled={busy !== null || !current || !current.title.trim()}
            >
              {busy === "create" ? "创建中…" : "创建 issue"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
