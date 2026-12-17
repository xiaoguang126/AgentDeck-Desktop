import { useState } from "react";
import { api } from "../api";
import type { ProjectStates } from "../types";

type Props = {
  projectId: string;
  identifier: string;
  states: ProjectStates | null;
  current?: string;
  onToast: (text: string, kind?: "ok" | "err") => void;
  onChanged: (label: string) => void;
};

export function IssueStatusSelect({
  projectId,
  identifier,
  states,
  current,
  onToast,
  onChanged,
}: Props) {
  const [busy, setBusy] = useState(false);
  if (!states) return null;

  const options = [
    { label: "待办", value: states.todo },
    { label: "进行中", value: states.doing },
    { label: "待评审", value: states.review },
    { label: "已完成", value: states.done },
    { label: "阻塞", value: states.blocked },
  ];
  const value = options.some((item) => item.value === current) ? current : "";

  const change = async (target: string) => {
    if (!target) return;
    const label = options.find((item) => item.value === target)?.label || target;
    setBusy(true);
    try {
      await api.setIssueState(projectId, identifier, target);
      onChanged(target);
      onToast(`#${identifier} 已改为「${label}」`, "ok");
    } catch (e) {
      onToast(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  return (
    <select
      className="state-select"
      value={value ?? ""}
      disabled={busy}
      title="修改 issue 状态"
      onChange={(e) => change(e.target.value)}
    >
      {!value && (
        <option value="" disabled>
          未设置
        </option>
      )}
      {options.map((item) => (
        <option key={item.value} value={item.value}>
          {item.label}
        </option>
      ))}
    </select>
  );
}
