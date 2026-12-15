import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  CreateProjectResult,
  LogLine,
  ModelsInfo,
  NewProjectInput,
  Project,
  ProjectStatus,
  RunsResponse,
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
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  testDingTalk: () => invoke<string>("test_dingtalk"),
  relayInfo: () => invoke<{ port: number; running: boolean }>("relay_info"),
  setAutostart: (enabled: boolean) => invoke<void>("set_autostart", { enabled }),
};
