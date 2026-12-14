import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  LogLine,
  Project,
  ProjectStatus,
  RunsResponse,
  SortieInfo,
  SortieState,
} from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  detectSortie: () => invoke<SortieInfo>("detect_sortie"),
  addProject: (name: string, workflowPath: string, port: number) =>
    invoke<Project>("add_project", { name, workflowPath, port }),
  updateProject: (project: Project) => invoke<void>("update_project", { project }),
  removeProject: (projectId: string) => invoke<void>("remove_project", { projectId }),
  startProject: (projectId: string) => invoke<number>("start_project", { projectId }),
  stopProject: (projectId: string) => invoke<void>("stop_project", { projectId }),
  restartProject: (projectId: string) => invoke<number>("restart_project", { projectId }),
  getStatus: (projectId: string) => invoke<ProjectStatus>("get_status", { projectId }),
  getState: (projectId: string) => invoke<SortieState>("get_state", { projectId }),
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
