export function relativeTime(iso?: string | null): string {
  if (!iso) return "";
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return "";
  const diff = Date.now() - then;
  const abs = Math.abs(diff);
  const min = 60_000;
  const hour = 60 * min;
  const day = 24 * hour;
  if (abs < min) return "刚刚";
  if (abs < hour) return `${Math.floor(abs / min)} 分钟${diff > 0 ? "前" : "后"}`;
  if (abs < day) return `${Math.floor(abs / hour)} 小时${diff > 0 ? "前" : "后"}`;
  return `${Math.floor(abs / day)} 天${diff > 0 ? "前" : "后"}`;
}

export function clock(iso?: string | null): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function duration(fromIso?: string | null, toIso?: string | null): string {
  if (!fromIso) return "";
  const start = new Date(fromIso).getTime();
  const end = toIso ? new Date(toIso).getTime() : Date.now();
  if (Number.isNaN(start) || Number.isNaN(end)) return "";
  const seconds = Math.max(0, Math.floor((end - start) / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m${seconds % 60}s`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h${minutes % 60}m`;
}

export function compactNumber(value?: number | null): string {
  if (value === undefined || value === null) return "—";
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}k`;
  return String(value);
}

export function money(value?: number | null): string {
  if (value === undefined || value === null) return "—";
  if (value === 0) return "$0";
  if (value < 0.01) return `$${value.toFixed(4)}`;
  return `$${value.toFixed(2)}`;
}

export function runStatusLabel(status: string): { text: string; tone: string } {
  switch (status) {
    case "succeeded":
      return { text: "成功", tone: "ok" };
    case "failed":
      return { text: "失败", tone: "err" };
    case "cancelled":
      return { text: "已取消", tone: "muted" };
    case "ci_failed":
      return { text: "CI 失败", tone: "err" };
    case "needs_person":
      return { text: "需要人工", tone: "warn" };
    case "budget_stopped":
      return { text: "预算停止", tone: "warn" };
    case "usage_limited":
      return { text: "额度受限", tone: "warn" };
    default:
      return { text: status, tone: "muted" };
  }
}

export function severityTone(severity?: string): string {
  switch (severity) {
    case "critical":
      return "err";
    case "warning":
      return "warn";
    default:
      return "muted";
  }
}

export function attentionTitle(item: {
  kind: string;
  issue_identifier?: string;
  reason_text?: string;
}): string {
  const prefix = item.issue_identifier ? `${item.issue_identifier} · ` : "";
  return `${prefix}${item.reason_text || item.kind}`;
}
