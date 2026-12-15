import type { AppConfig, ProjectStatus } from "../types";
import { CloseIcon, IdeaIcon, PlusIcon, SettingsIcon, TerminalIcon } from "./Icons";
import { BRAND } from "../branding";

type Props = {
  config: AppConfig;
  selectedId: string | null;
  statuses: Record<string, ProjectStatus>;
  onSelect: (id: string) => void;
  onRequestRemove: (project: { id: string; name: string }) => void;
  onAdd: () => void;
  onSettings: () => void;
  onOpenDashboard: () => void;
  canOpenDashboard: boolean;
  onCompose: () => void;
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
  onRequestRemove,
  onAdd,
  onSettings,
  onOpenDashboard,
  canOpenDashboard,
  onCompose,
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
        <button className="icon-btn" title="新建项目" onClick={onAdd}>
          <PlusIcon size={14} />
        </button>
      </div>

      <div className="project-list">
        {config.projects.map((project) => (
          <div
            key={project.id}
            className={`project-row ${project.id === selectedId ? "active" : ""}`}
          >
            <button className="project-item" onClick={() => onSelect(project.id)}>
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
            <button
              className="project-delete"
              title="移除项目"
              onClick={() => onRequestRemove({ id: project.id, name: project.name })}
            >
              <CloseIcon size={13} />
            </button>
          </div>
        ))}
        {config.projects.length === 0 && (
          <div className="project-item-meta" style={{ padding: "10px 9px" }}>
            还没有项目，点右上角 + 新建
          </div>
        )}
      </div>

      <div className="sidebar-footer">
        <button className="sidebar-action" onClick={onCompose} disabled={config.projects.length === 0}>
          <IdeaIcon size={15} />
          提想法
        </button>
        <button
          className="sidebar-action"
          onClick={onOpenDashboard}
          disabled={!canOpenDashboard}
          title={canOpenDashboard ? undefined : "启动项目后才能打开看板"}
          style={canOpenDashboard ? undefined : { opacity: 0.5, cursor: "default" }}
        >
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
