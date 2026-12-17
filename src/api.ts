import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  CommitResult,
  CreateProjectResult,
  CreatedIssue,
  IssueDraft,
  IssueStates,
  LogLine,
  ModelsInfo,
  NewProjectInput,
  OpenInOpenCodeResult,
  Project,
  ProjectStates,
  ProjectStatus,
  RunsResponse,
  WorkflowSettings,
  WorkspaceChanges,
  EngineInfo,
  EngineState,
} from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  detectEngine: () => invoke<EngineInfo>("detect_engine"),
  addProject: (name: string, workflowPath: string, port: number) =>
    invoke<Project>("add_project", { name, workflowPath, port }),
  createProject: (input: NewProjectInput) =>
    invoke<CreateProjectResult>("create_project", { input }),
  previewProject: (input: NewProjectInput) =>
    invoke<string>("preview_project", { input }),
  listModels: () => invoke<ModelsInfo>("list_models"),
  readWorkflowSettings: (projectId: string) =>
    invoke<WorkflowSettings>("read_workflow_settings", { projectId }),
  writeWorkflowSettings: (projectId: string, settings: WorkflowSettings) =>
    invoke<string>("write_workflow_settings", { projectId, settings }),
  readWorkspaceRoot: (projectId: string) =>
    invoke<string>("read_workspace_root", { projectId }),
  readProjectModel: (projectId: string) =>
    invoke<string>("read_project_model", { projectId }),
  writeProjectModel: (projectId: string, model: string) =>
    invoke<void>("write_project_model", { projectId, model }),
  updateProject: (project: Project) => invoke<void>("update_project", { project }),
  removeProject: (projectId: string) => invoke<void>("remove_project", { projectId }),
  startProject: (projectId: string) => invoke<number>("start_project", { projectId }),
  stopProject: (projectId: string) => invoke<void>("stop_project", { projectId }),
  restartProject: (projectId: string) => invoke<number>("restart_project", { projectId }),
  getStatus: (projectId: string) => invoke<ProjectStatus>("get_status", { projectId }),
  getState: (projectId: string) => invoke<EngineState>("get_state", { projectId }),
  getRuns: (projectId: string, limit = 30) =>
    invoke<RunsResponse>("get_runs", { projectId, limit }),
  getLogs: (projectId: string, limit = 800) =>
    invoke<LogLine[]>("get_logs", { projectId, limit }),
  openDashboard: (projectId: string) => invoke<void>("open_dashboard", { projectId }),
  openInOpenCode: (
    projectId: string,
    issueIdentifier: string,
    sessionId?: string | null,
    exact = false,
  ) =>
    invoke<OpenInOpenCodeResult>("open_in_opencode", {
      projectId,
      issueIdentifier,
      sessionId: sessionId ?? null,
      exact,
    }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  testDingTalk: () => invoke<string>("test_dingtalk"),
  relayInfo: () => invoke<{ port: number; running: boolean }>("relay_info"),
  setAutostart: (enabled: boolean) => invoke<void>("set_autostart", { enabled }),
  draftIssue: (projectId: string, text: string, kind: string) =>
    invoke<IssueDraft>("draft_issue", { projectId, text, kind }),
  createIssue: (
    projectId: string,
    title: string,
    body: string,
    kind: string,
    imagePaths: string[],
  ) =>
    invoke<CreatedIssue>("create_issue", {
      projectId,
      title,
      body,
      kind,
      imagePaths,
    }),
  projectStates: (projectId: string) =>
    invoke<ProjectStates>("project_states", { projectId }),
  setIssueState: (projectId: string, issueIdentifier: string, target: string) =>
    invoke<void>("set_issue_state", { projectId, issueIdentifier, target }),
  issueStates: (projectId: string, identifiers: string[]) =>
    invoke<IssueStates>("issue_states", { projectId, identifiers }),
  workspaceChanges: (projectId: string, issueIdentifier: string) =>
    invoke<WorkspaceChanges>("workspace_changes", { projectId, issueIdentifier }),
  commitAndPush: (projectId: string, issueIdentifier: string, message: string) =>
    invoke<CommitResult>("commit_and_push", {
      projectId,
      issueIdentifier,
      message,
    }),
};
