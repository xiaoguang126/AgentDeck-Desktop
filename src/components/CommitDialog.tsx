import { useEffect, useState } from "react";
import { api } from "../api";
import type { CommitResult, WorkspaceChanges } from "../types";
import { CloseIcon } from "./Icons";

type Props = {
  projectId: string;
  identifier: string;
  issueTitle?: string;
  onClose: () => void;
  onToast: (text: string, kind?: "ok" | "err") => void;
  onDone: (result: CommitResult) => void;
};

export function CommitDialog({
  projectId,
  identifier,
  issueTitle,
  onClose,
  onToast,
  onDone,
}: Props) {
  const [changes, setChanges] = useState<WorkspaceChanges | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState(
    `agentdeck(#${identifier}): ${issueTitle || "手动修改"}`,
  );
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<CommitResult | null>(null);

  useEffect(() => {
    let alive = true;
    api
      .workspaceChanges(projectId, identifier)
      .then((next) => {
        if (alive) setChanges(next);
      })
      .catch((e) => {
        if (alive) setError(String(e));
      });
    return () => {
      alive = false;
    };
  }, [projectId, identifier]);

  const submit = async () => {
    setBusy(true);
    try {
      const done = await api.commitAndPush(projectId, identifier, message);
      setResult(done);
      if (done.warnings.length > 0) {
        onToast(done.warnings.join("；"), "err");
      }
      onToast(`已提交并推送 ${done.commit}`, "ok");
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div className="modal" style={{ width: "min(640px, 100%)" }}>
        <div className="modal-head">
          <div className="modal-title">提交并推送 #{identifier}</div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </div>

        <div className="modal-body">
          {result ? (
            <>
              <div className="pill ok" style={{ marginBottom: 12 }}>
                已推送到 {result.branch} · {result.commit}
              </div>
              {result.pr && <pre className="code-block">{result.pr}</pre>}
              {result.warnings.length > 0 && (
                <div className="field-hint" style={{ marginBottom: 12 }}>
                  {result.warnings.map((warning, index) => (
                    <div key={index}>· {warning}</div>
                  ))}
                </div>
              )}
              <div className="row" style={{ justifyContent: "flex-end" }}>
                <button
                  className="btn primary"
                  onClick={() => {
                    onDone(result);
                    onClose();
                  }}
                >
                  完成
                </button>
              </div>
            </>
          ) : error ? (
            <>
              <div className="field-hint" style={{ marginBottom: 12 }}>
                {error}
              </div>
              <div className="row" style={{ justifyContent: "flex-end" }}>
                <button className="btn" onClick={onClose}>
                  关闭
                </button>
              </div>
            </>
          ) : !changes ? (
            <div className="field-hint">正在读取工作区…</div>
          ) : (
            <>
              <div className="field">
                <label>分支</label>
                <div className="mono">{changes.branch}</div>
              </div>

              <div className="field">
                <label>改动（{changes.files.length}）</label>
                {changes.files.length === 0 ? (
                  <div className="field-hint">工作区没有未提交的改动。</div>
                ) : (
                  <div className="commit-files">
                    {changes.files.map((file) => (
                      <div className="mono" key={file}>
                        {file}
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="field">
                <label>提交信息</label>
                <input
                  type="text"
                  value={message}
                  onChange={(e) => setMessage(e.target.value)}
                />
                <div className="field-hint">
                  会执行 git add -A、commit、push；没有 PR 时自动运行 .agentdeck/create-pr.sh。
                </div>
              </div>

              <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
                <button className="btn ghost" onClick={onClose}>
                  取消
                </button>
                <button
                  className="btn primary"
                  disabled={busy || changes.files.length === 0}
                  onClick={submit}
                >
                  {busy ? "提交中…" : "提交并推送"}
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
