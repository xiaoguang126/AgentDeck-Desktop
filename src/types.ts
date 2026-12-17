export type Project = {
  id: string;
  name: string;
  workflow_path: string;
  port: number;
  env_file: string | null;
  auto_start: boolean;
  repo: string;
  base_branch: string;
};

export type DingTalkConfig = {
  enabled: boolean;
  webhook_url: string;
  secret: string;
  at_mobiles: string[];
  events: string[];
};

export type AppConfig = {
  projects: Project[];
  dingtalk: DingTalkConfig;
  relay_port: number;
  notify_os: boolean;
  engine_path: string;
  autostart: boolean;
  github_token: string;
};

export type ProjectStatus = {
  running: boolean;
  attached: boolean;
  pid: number | null;
  port: number;
  started_at: number | null;
  workflow_path: string;
  workflow_dir: string;
  workflow_exists: boolean;
};

export type LogLine = {
  at: string;
  stream: string;
  line: string;
};

export type EngineInfo = {
  found: boolean;
  path: string;
  version: string;
  bundled: boolean;
  error: string | null;
};

export type RunningSession = {
  issue_identifier: string;
  issue_title: string;
  issue_url?: string;
  state?: string;
  session_id?: string;
  turn_count?: number;
  status_text?: string;
  status_text_full?: string;
  last_event?: string;
  last_event_at?: string;
  started_at?: string;
  agent_kind?: string;
  model_name?: string;
  configured_model?: string;
  tokens?: { total_tokens?: number };
  estimated_cost_usd?: number;
  dispatch_id?: string;
  rule_name?: string;
  stall_text?: string | null;
};

export type RetryEntry = {
  issue_identifier: string;
  issue_title: string;
  attempt?: number;
  due_at?: string;
  error?: string;
  status_text?: string;
  status_text_full?: string;
  issue_url?: string;
};

export type AttentionItem = {
  id: string;
  kind: string;
  severity: string;
  since?: string;
  reason_text?: string;
  why_text?: string;
  clears_text?: string;
  issue_identifier?: string;
  issue_title?: string;
  issue_url?: string;
  action?: { kind: string; url?: string };
  acknowledged_at?: string | null;
};

export type HeldIssue = {
  issue_identifier: string;
  issue_title?: string;
  issue_url?: string;
  status_text?: string;
  status_text_full?: string;
  hold?: {
    reason?: string;
    reason_text?: string;
    held_since?: string;
    release_text?: string;
  };
};

export type Counts = {
  running?: number;
  retrying?: number;
  budget_exhausted?: number;
  parked?: number;
  pending_reactions?: number;
  between_stages?: number;
  held?: number;
  attention?: number;
};

export type EngineState = {
  generated_at?: string;
  version?: string;
  started_at?: string;
  counts?: Counts;
  running?: RunningSession[];
  retrying?: RetryEntry[];
  held?: HeldIssue[];
  attention?: AttentionItem[];
  workflow?: { kind?: string; project?: string };
  totals?: Record<string, number>;
  health?: unknown;
};

export type Run = {
  run_id: number;
  issue_identifier: string;
  issue_title?: string;
  issue_url?: string;
  session_id?: string;
  attempt?: number;
  status: string;
  error?: string | null;
  agent_text?: string | null;
  rule_name?: string;
  agent_kind?: string;
  model_name?: string;
  started_at?: string;
  completed_at?: string;
  turns_completed?: number;
  tokens?: { total_tokens?: number };
  estimated_cost_usd?: number;
};

export type RunsResponse = {
  runs?: Run[];
  next_cursor?: number | null;
};

export type NewProjectInput = {
  name: string;
  repo: string;
  directory: string;
  base_branch: string;
  agent_kind: string;
  model: string;
  max_concurrent: number;
  port: number;
  status_todo: string;
  status_doing: string;
  status_review: string;
  status_done: string;
  token?: string | null;
  create_labels: boolean;
};

export type CreateProjectResult = {
  project: Project;
  warnings: string[];
  validation: string;
  valid: boolean;
};

export type ModelsInfo = {
  models: string[];
  error: string | null;
};

export type IssueKind = "bug" | "requirement" | "idea";

export type IssueDraft = {
  kind: IssueKind;
  title: string;
  body: string;
  questions: string[];
  source: "agent" | "fallback" | string;
};

export type CreatedIssue = {
  number: number;
  url: string;
  warnings: string[];
};

export type ProjectStates = {
  todo: string;
  doing: string;
  review: string;
  done: string;
  blocked: string;
};

export type IssueStates = Record<string, string>;

export type WorkspaceChanges = {
  branch: string;
  files: string[];
  has_pr: boolean;
};

export type CommitResult = {
  branch: string;
  commit: string;
  pr: string | null;
  warnings: string[];
};

export type WorkflowSettings = {
  poll_interval_ms: number | null;
  review_poll_interval_ms: number | null;
  label_poll_interval_ms: number | null;
  debounce_ms: number | null;
  max_continuation_turns: number | null;
  max_concurrent_agents: number | null;
  max_daily_cost_usd: number | null;
};

export type OpenInOpenCodeResult = {
  target: string;
  session_id: string | null;
  workspace: string;
};
