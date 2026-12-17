import type { HeldIssue, Run, EngineState, ProjectStates } from "../types";
import { clock, compactNumber, duration, money, relativeTime, runStatusLabel, severityTone } from "../format";
import { ExternalIcon, TerminalIcon } from "./Icons";
import { IssueStatusSelect } from "./IssueStatusSelect";

type Props = {
  state: EngineState | null;
  runs: Run[];
  running: boolean;
  graceUntil: number;
  statusLoaded: boolean;
  stateLoaded: boolean;
  runsLoaded: boolean;
  projectId: string;
  states: ProjectStates | null;
  issueStates: Record<string, string>;
  onOpenUrl: (url: string) => void;
  onOpenDashboard: () => void;
  onOpenInOpenCode: (identifier: string, sessionId?: string | null, exact?: boolean) => void;
  onCommit: (identifier: string, title?: string) => void;
  onStateChanged: (identifier: string, label: string) => void;
  onToast: (text: string, kind?: "ok" | "err") => void;
};

export function Overview({
  state,
  runs,
  running,
  graceUntil,
  statusLoaded,
  stateLoaded,
  runsLoaded,
  projectId,
  states,
  issueStates,
  onOpenUrl,
  onOpenDashboard,
  onOpenInOpenCode,
  onCommit,
  onStateChanged,
  onToast,
}: Props) {
  if (!statusLoaded) {
    return (
      <div className="empty">
        <div className="empty-card">
          <h2>正在读取项目状态…</h2>
        </div>
      </div>
    );
  }

  if (!running) {
    return (
      <div className="empty">
        <div className="empty-card">
          <h2>服务未运行</h2>
          <p>点击右上角的「启动」后，这里会显示运行中的会话、重试队列和需要人工处理的事项。</p>
        </div>
      </div>
    );
  }

  if (!state) {
    const starting = Date.now() < graceUntil;
    return (
      <div className="empty">
        <div className="empty-card">
          <h2>
            {starting
              ? "正在启动引擎…"
              : stateLoaded
                ? "正在连接引擎…"
                : "正在读取运行状态…"}
          </h2>
          <p>
            {starting
              ? "正在加载配置、打开数据库并启动 HTTP 服务，通常几秒钟。"
              : stateLoaded
                ? "暂时连不上引擎，正在重试…"
                : "正在获取会话、重试队列和最近完成的运行。"}
          </p>
        </div>
      </div>
    );
  }

  const counts = state.counts || {};
  const runningList = state.running || [];
  const retrying = state.retrying || [];
  const attention = state.attention || [];
  const blocked = (counts.parked || 0) + (counts.budget_exhausted || 0);
  const held = state.held || [];
  const stateText = (label?: string) => {
    if (!label) return "";
    if (!states) return label;
    if (label === states.todo) return "待办";
    if (label === states.doing) return "进行中";
    if (label === states.review) return "待评审";
    if (label === states.done) return "已完成";
    if (label === states.blocked) return "阻塞";
    return label;
  };
  const stateTone = (label?: string) => {
    if (!label || !states) return "muted";
    if (label === states.done) return "ok";
    if (label === states.blocked) return "warn";
    if (label === states.review) return "muted";
    return "muted";
  };
  const heldText = (item: HeldIssue) => {
    const text = item.hold?.reason_text || item.status_text_full || item.status_text || "等待调度";
    if (text.includes("free agent slot") || text.includes("no available orchestrator slots")) {
      return "等待空闲的 agent 槽位";
    }
    if (text.startsWith("Blocked by ")) {
      return "被阻塞：" + text.slice("Blocked by ".length);
    }
    if (text.includes("session budget")) return "会话预算已达上限";
    if (text.includes("token budget")) return "Token 预算已达上限";
    if (text.includes("money budget")) return "费用预算已达上限";
    if (text.toLowerCase().includes("spend ceiling")) return "等待费用上限重置";
    return text;
  };

  return (
    <div>
      <div className="stat-grid">
        <div className="stat accent">
          <div className="stat-label">运行中</div>
          <div className="stat-value">{counts.running ?? runningList.length}</div>
          <div className="stat-foot">并发 agent 会话</div>
        </div>
        <div className={`stat ${(counts.held || 0) > 0 ? "warn" : ""}`}>
          <div className="stat-label">等待领取</div>
          <div className="stat-value">{counts.held ?? held.length}</div>
          <div className="stat-foot">并发已满或被阻塞</div>
        </div>
        <div className="stat">
          <div className="stat-label">排队重试</div>
          <div className="stat-value">{counts.retrying ?? retrying.length}</div>
          <div className="stat-foot">等待下一次尝试</div>
        </div>
        <div className={`stat ${blocked > 0 ? "err" : ""}`}>
          <div className="stat-label">挂起 / 预算</div>
          <div className="stat-value">{blocked}</div>
          <div className="stat-foot">被预算或人工标记拦下</div>
        </div>
        <div className={`stat ${(counts.attention || 0) > 0 ? "warn" : ""}`}>
          <div className="stat-label">需要处理</div>
          <div className="stat-value">{counts.attention ?? attention.length}</div>
          <div className="stat-foot">失败、升级或人工确认</div>
        </div>
      </div>

      <div className="section">
        <div className="section-head">
          <span className="section-title">运行中的会话</span>
          <span className="field-hint">
            {state.workflow?.project ? `${state.workflow.project} · ` : ""}
            引擎 v{state.version || ""}
          </span>
        </div>
        <div className="card">
          {runningList.length === 0 && (
            <div className="session-card field-hint">当前没有运行中的会话。</div>
          )}
          {runningList.map((session) => (
            <div className="session-card" key={session.dispatch_id || session.issue_identifier}>
              <div className="session-top">
                <span className="session-ident">{session.issue_identifier}</span>
                <span className="session-title">{session.issue_title}</span>
                {session.issue_url && (
                  <button
                    className="icon-btn"
                    title="在浏览器中打开 issue"
                    onClick={() => onOpenUrl(session.issue_url!)}
                  >
                    <ExternalIcon size={13} />
                  </button>
                )}
              </div>
              <div className="session-status">
                <span>{session.status_text_full || session.status_text || session.last_event}</span>
                <span className="mono">turn {session.turn_count ?? 0}</span>
                <span className="mono">{compactNumber(session.tokens?.total_tokens)} tokens</span>
                <span className="mono">{money(session.estimated_cost_usd)}</span>
                <span className="mono">{duration(session.started_at)}</span>
                {session.agent_kind && <span className="mono">{session.agent_kind}</span>}
              </div>
            </div>
          ))}
        </div>
      </div>

      {held.length > 0 && (
        <div className="section">
          <div className="section-head">
            <span className="section-title">等待领取的 issue</span>
            <span className="field-hint">并发已满、被阻塞或等待预算重置</span>
          </div>
          <div className="card">
            {held.map((item) => (
              <div className="session-card" key={item.issue_identifier}>
                <div className="session-top">
                  <span className="session-ident">{item.issue_identifier}</span>
                  <span className="session-title">{item.issue_title}</span>
                  {item.issue_url && (
                    <button
                      className="icon-btn"
                      title="在浏览器中打开 issue"
                      onClick={() => onOpenUrl(item.issue_url!)}
                    >
                      <ExternalIcon size={13} />
                    </button>
                  )}
                </div>
                <div className="session-status">
                  <span>{heldText(item)}</span>
                  {item.hold?.held_since && (
                    <span className="mono">自 {relativeTime(item.hold.held_since)}</span>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {retrying.length > 0 && (
        <div className="section">
          <div className="section-head">
            <span className="section-title">重试队列</span>
          </div>
          <div className="card">
            {retrying.map((entry) => (
              <div className="session-card" key={entry.issue_identifier}>
                <div className="session-top">
                  <span className="session-ident">{entry.issue_identifier}</span>
                  <span className="session-title">{entry.issue_title}</span>
                  <span className="tag warn">第 {entry.attempt ?? 1} 次</span>
                </div>
                <div className="session-status">
                  <span>{entry.status_text_full || entry.status_text || entry.error}</span>
                  {entry.due_at && <span className="mono">约 {relativeTime(entry.due_at)}</span>}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {attention.length > 0 && (
        <div className="section">
          <div className="section-head">
            <span className="section-title">需要处理</span>
            <button className="btn sm ghost" onClick={onOpenDashboard}>
              在完整看板中处理
            </button>
          </div>
          <div className="card">
            {attention.map((item) => {
              const tone = severityTone(item.severity);
              return (
                <div className="attention-item" key={item.id}>
                  <div className={`attention-bar ${tone === "err" ? "err" : ""}`} />
                  <div className="attention-body">
                    <div className="attention-title">
                      {item.issue_identifier && <span className="session-ident">{item.issue_identifier}</span>}
                      <span>{item.reason_text || item.kind}</span>
                      <span className={`tag ${tone}`}>{item.severity}</span>
                    </div>
                    {item.why_text && <div className="attention-why">{item.why_text}</div>}
                    <div className="attention-meta">
                      自 {clock(item.since)}
                      {item.issue_title ? ` · ${item.issue_title}` : ""}
                    </div>
                  </div>
                  <div className="row">
                    {item.issue_identifier && (
                      <button
                        className="btn sm"
                        title="在 OpenCode 中打开这个 issue 的工作区"
                        onClick={() => onOpenInOpenCode(item.issue_identifier!)}
                      >
                        <TerminalIcon size={12} />
                        OpenCode
                      </button>
                    )}
                    {item.issue_identifier && (
                      <button
                        className="btn sm"
                        title="提交工作区的改动并推送"
                        onClick={() =>
                          onCommit(item.issue_identifier!, item.issue_title)
                        }
                      >
                        提交
                      </button>
                    )}
                    {item.issue_identifier && (
                      <IssueStatusSelect
                        projectId={projectId}
                        identifier={item.issue_identifier}
                        states={states}
                        current={issueStates[item.issue_identifier]}
                        onToast={onToast}
                        onChanged={(label) => onStateChanged(item.issue_identifier!, label)}
                      />
                    )}
                    {item.action?.kind === "open_issue" && item.action.url && (
                      <button
                        className="btn sm"
                        onClick={() => onOpenUrl(item.action!.url!)}
                      >
                        打开 issue
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      <div className="section">
        <div className="section-head">
          <span className="section-title">最近完成的运行</span>
        </div>
        <div className="card">
          <table className="runs">
            <thead>
              <tr>
                <th>Issue</th>
                <th>结果</th>
                <th>状态</th>
                <th>用时</th>
                <th>Token</th>
                <th>花费</th>
                <th>操作</th>
              </tr>
            </thead>
            <tbody>
              {runs.length === 0 && (
                <tr>
                  <td colSpan={7} className="field-hint">
                    {runsLoaded ? "还没有运行记录。" : "正在加载运行记录…"}
                  </td>
                </tr>
              )}
              {runs.map((run) => {
                const status = runStatusLabel(run.status);
                return (
                  <tr key={run.run_id}>
                    <td>
                      <div className="session-ident">{run.issue_identifier}</div>
                      <div className="field-hint" style={{ maxWidth: 280, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {run.issue_title}
                      </div>
                    </td>
                    <td>
                      <span className={`tag ${status.tone}`}>{status.text}</span>
                      {run.attempt && run.attempt > 1 ? (
                        <span className="field-hint"> #{run.attempt}</span>
                      ) : null}
                    </td>
                    <td>
                      {issueStates[run.issue_identifier] ? (
                        <span
                          className={`tag ${stateTone(issueStates[run.issue_identifier])}`}
                        >
                          {stateText(issueStates[run.issue_identifier])}
                        </span>
                      ) : (
                        <span className="field-hint">—</span>
                      )}
                    </td>
                    <td className="mono">{duration(run.started_at, run.completed_at)}</td>
                    <td className="mono">{compactNumber(run.tokens?.total_tokens)}</td>
                    <td className="mono">{money(run.estimated_cost_usd)}</td>
                    <td>
                      <div className="runs-actions">
                        <button
                          className="btn sm ghost"
                          title="在 OpenCode 中打开这个 issue 的工作区"
                          onClick={() =>
                            onOpenInOpenCode(run.issue_identifier, run.session_id, true)
                          }
                        >
                          <TerminalIcon size={12} />
                          OpenCode
                        </button>
                        <button
                          className="btn sm ghost"
                          title="提交工作区的改动并推送"
                          onClick={() => onCommit(run.issue_identifier, run.issue_title)}
                        >
                          提交
                        </button>
                        <IssueStatusSelect
                          projectId={projectId}
                          identifier={run.issue_identifier}
                          states={states}
                          current={issueStates[run.issue_identifier]}
                          onToast={onToast}
                          onChanged={(label) => onStateChanged(run.issue_identifier, label)}
                        />
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
