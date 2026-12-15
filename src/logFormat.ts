// Display formatting for engine logs: drop the duplicated time/level prefix,
// unwrap msg="...", translate common messages and colour by level.

export type LogLevel = "debug" | "info" | "warn" | "error" | "plain";

export type FormattedLog = {
  text: string;
  level: LogLevel;
};

const MESSAGES: Record<string, string> = {
  "agentdeck starting": "引擎启动",
  "agentdeck started": "引擎已启动",
  "agentdeck dry-run starting": "引擎预演启动",
  "database path resolved": "数据库路径已确定",
  "http server listening": "HTTP 服务已监听",
  "tick completed": "轮询完成",
  "issue dispatched": "已领取 issue",
  "retried issue dispatched": "已重试领取 issue",
  "dispatch in-progress transition succeeded": "已切换为进行中",
  "dispatch preflight failed": "调度预检失败",
  "workspace prepared": "工作区已就绪",
  "running hook": "执行 hook",
  "hook completed": "hook 完成",
  "before_run hook failed": "before_run hook 失败",
  "after_run hook failed": "after_run hook 失败",
  "worker run failed, scheduling retry": "会话失败，已安排重试",
  "worker exiting": "会话退出",
  "agent session started": "agent 会话开始",
  "turn started": "开始一轮",
  "turn completed": "一轮完成",
  "tool call completed": "工具调用完成",
  "handoff transition succeeded": "交接状态已更新",
  "tracker comment posted": "已发布 issue 评论",
  "pending reaction recovery completed": "待处理反馈已恢复",
  "reaction escalation restore completed": "反馈升级已恢复",
  "price table downloaded": "价格表已更新",
  "agent implementation": "agent 实现",
  "agent kind held by usage limit": "agent 额度受限",
  "worker run refused by usage limit": "会话因额度受限被拒绝",
  "workflow reloaded": "WORKFLOW.md 已热加载",
  "workflow reload failed": "WORKFLOW.md 热加载失败",
  "workflow reload rejected by validation": "WORKFLOW.md 热加载未通过校验",
  "signal received, initiating shutdown": "收到信号，开始关闭",
  "shutting down": "正在关闭",
  "request served": "请求处理完成",
  "agent stderr": "agent 标准错误",
  "agent exited during the graceful phase": "agent 已正常退出",
  "agent did not exit inside the graceful period and was force-terminated":
    "agent 未在宽限期内退出，已强制结束",
  "failed to delete credential verification session": "删除凭证校验会话失败",
  "credential verification": "凭证校验",
  "verification command completed": "校验命令完成",
  "verification command failed to start": "校验命令启动失败",
  "verification command timed out": "校验命令超时",
  "usage pull failed": "读取用量失败",
  "usage records read failed": "读取用量记录失败",
  "mcp config written": "MCP 配置已写入",
  "session deleted through the protocol": "会话已通过协议删除",
  "refreshed issue state": "刷新 issue 状态",
  "issue carries more than one state label": "issue 带有多个状态标签",
  "dry-run: complete": "预演完成",
  "dry-run: candidate": "预演候选",
  "unknown tracker kind": "未知的 tracker 类型",
  "unknown agent kind": "未知的 agent 类型",
  "unknown SCM adapter kind": "未知的 SCM 类型",
  "unknown CI provider kind": "未知的 CI 类型",
  "review comment routing enabled": "已启用 PR 评论反馈",
  "label review reaction enabled": "已启用评审标签反馈",
  "label fix reaction enabled": "已启用修复标签反馈",
  "label-fix scope preflight passed": "修复标签权限预检通过",
  "review fix dispatched": "已派发评审修复",
  "review continuation dispatched": "已派发评审修复",
  "ci fix dispatched": "已派发 CI 修复",
  "merge conflict fix dispatched": "已派发冲突修复",
  "notification delivered": "通知已发送",
  "notification delivery failed": "通知发送失败",
  "agent event processed": "agent 事件",
  "review comments fetched": "已获取评审评论",
  "pull request feedback": "PR 反馈",
};

// Fields that are configuration echoes and add noise to the default view.
const HIDDEN_FIELDS = new Set([
  "kind",
  "provider",
  "poll_interval_ms",
  "max_continuation_turns",
  "debounce_ms",
  "review_label",
  "fix_label",
  "scopes",
]);

// Messages whose zero-valued counters are noise in the default view.
const SUMMARY_MESSAGES = new Set([
  "tick completed",
  "pending reaction recovery completed",
  "reaction escalation restore completed",
  "dry-run: complete",
]);

function parseFields(input: string): Array<[string, string]> {
  const pattern = /([A-Za-z_][A-Za-z0-9_]*)=("(?:[^"\\]|\\.)*"|\S+)/g;
  const fields: Array<[string, string]> = [];
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(input)) !== null) {
    fields.push([match[1], match[2]]);
  }
  return fields;
}

function unescape(value: string): string {
  return value.replace(/\\"/g, '"').replace(/\\\\/g, "\\");
}

export function formatLogLine(
  raw: string,
  chinese: boolean,
  rawFields: boolean,
): FormattedLog {
  let rest = raw;
  let level: LogLevel = "plain";

  const time = rest.match(/^time=\S+\s+/);
  if (time) rest = rest.slice(time[0].length);

  const levelMatch = rest.match(/^level=(DEBUG|INFO|WARN|ERROR)\s+/i);
  if (levelMatch) {
    level = levelMatch[1].toLowerCase() as LogLevel;
    rest = rest.slice(levelMatch[0].length);
  }

  const msgMatch = rest.match(/^msg="((?:[^"\\]|\\.)*)"\s*/);
  if (!msgMatch) {
    return { text: rest, level };
  }

  const original = unescape(msgMatch[1]);
  const isSummary = SUMMARY_MESSAGES.has(original);
  const message = chinese ? (MESSAGES[original] ?? original) : original;
  const fieldsPart = rest.slice(msgMatch[0].length);

  let fields = parseFields(fieldsPart);
  if (!rawFields) {
    fields = fields.filter(([key, value]) => {
      if (HIDDEN_FIELDS.has(key)) return false;
      if (isSummary && (value === "0" || value === "false")) return false;
      return true;
    });
  }

  const suffix = fields.map(([key, value]) => `${key}=${value}`).join(" ");
  return { text: suffix ? `${message} ${suffix}` : message, level };
}
