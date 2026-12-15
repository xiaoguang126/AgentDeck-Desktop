import type { AppConfig, ProjectStatus } from "../types";
import { PlusIcon, SettingsIcon, TerminalIcon } from "./Icons";
import { BRAND } from "../branding";

type Props = {
  config: AppConfig;
  selectedId: string | null;
  statuses: Record<string, ProjectStatus>;
  onSelect: (id: string) => void;
  onAdd: () => void;
  onSettings: () => void;
  onOpenDashboard: () => void;
};

function dotClass(status?: ProjectStatus): string {
  if (!status) return "dot idle";
  if (!status.workflow_exists) return "dot err";
  if (status.running) return "dot on";
  if (status.attached) return "dot warn";
  return "dot idle";
}

export function Sidebar({
  config,
  selectedId,
  statuses,
  onSelect,
  onAdd,
  onSettings,
  onOpenDashboard,
}: Props) {
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">{BRAND.initial}</div>
        <div>
          <div className="brand-name">{BRAND.name}</div>
          <div className="brand-sub">{BRAND.tagline}</div>
        </div>
      </div>

      <div className="sidebar-label">
        <span>项目</span>
        <button className="icon-btn" title="添加项目" onClick={onAdd}>
          <PlusIcon size={14} />
        </button>
      </div>

      <div className="project-list">
        {config.projects.map((project) => (
          <button
            key={project.id}
            className={`project-item ${project.id === selectedId ? "active" : ""}`}
            onClick={() => onSelect(project.id)}
          >
            <span className={dotClass(statuses[project.id])} />
            <span className="project-item-text">
              <div className="project-item-name">{project.name}</div>
              <div className="project-item-meta">
                端口 {project.port}
                {statuses[project.id]?.running
                  ? " · 运行中"
                  : statuses[project.id]?.attached
                    ? " · 外部运行"
                    : " · 已停止"}
              </div>
            </span>
          </button>
        ))}
        {config.projects.length === 0 && (
          <div className="project-item-meta" style={{ padding: "10px 9px" }}>
            还没有项目，点右上角 + 添加 WORKFLOW.md
          </div>
        )}
      </div>

      <div className="sidebar-footer">
        <button className="sidebar-action" onClick={onOpenDashboard}>
          <TerminalIcon size={15} />
          打开完整看板
        </button>
        <button className="sidebar-action" onClick={onSettings}>
          <SettingsIcon size={15} />
          设置
        </button>
      </div>
    </aside>
  );
}
