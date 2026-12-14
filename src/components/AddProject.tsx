import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { Project } from "../types";
import { CloseIcon } from "./Icons";

type Props = {
  defaultPort: number;
  onClose: () => void;
  onCreated: (project: Project) => void;
  onToast: (text: string, kind?: "ok" | "err") => void;
};

export function AddProject({ defaultPort, onClose, onCreated, onToast }: Props) {
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [port, setPort] = useState(defaultPort);
  const [busy, setBusy] = useState(false);

  const pick = async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Sortie workflow", extensions: ["md"] }],
    });
    if (typeof picked === "string") {
      setPath(picked);
      if (!name) {
        const parts = picked.split("/");
        setName(parts[parts.length - 2] || "项目");
      }
    }
  };

  const submit = async () => {
    if (!path) {
      onToast("请先选择 WORKFLOW.md", "err");
      return;
    }
    setBusy(true);
    try {
      const project = await api.addProject(name, path, port);
      onCreated(project);
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal" style={{ width: "min(560px, 100%)" }}>
        <div className="modal-head">
          <div className="modal-title">添加项目</div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </div>
        <div className="modal-body">
          <div className="field">
            <label>WORKFLOW.md</label>
            <div className="row">
              <input
                type="text"
                style={{ flex: 1 }}
                placeholder="/path/to/project/WORKFLOW.md"
                value={path}
                onChange={(e) => setPath(e.target.value)}
              />
              <button className="btn sm" onClick={pick}>
                选择文件
              </button>
            </div>
            <div className="field-hint">
              选择项目里已有的 WORKFLOW.md。桌面版会以它所在目录作为 sortie 的工作目录。
            </div>
          </div>

          <div className="field-row">
            <div className="field">
              <label>名称</label>
              <input type="text" value={name} onChange={(e) => setName(e.target.value)} />
            </div>
            <div className="field">
              <label>看板端口</label>
              <input
                type="number"
                value={port}
                onChange={(e) => setPort(Number(e.target.value))}
              />
              <div className="field-hint">每个项目需要独立端口，默认从 7678 起。</div>
            </div>
          </div>

          <div className="row" style={{ justifyContent: "flex-end", gap: 8, marginTop: 6 }}>
            <button className="btn" onClick={onClose}>
              取消
            </button>
            <button className="btn primary" onClick={submit} disabled={busy}>
              {busy ? "添加中…" : "添加"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
