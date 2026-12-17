import type { AppConfig, ProjectStatus } from "../types";
import { ChevronIcon, CloseIcon, IdeaIcon, PlusIcon, SettingsIcon, TerminalIcon } from "./Icons";
import { BRAND } from "../branding";

type Props = {
  config: AppConfig;
  selectedId: string | null;
  statuses: Record<string, ProjectStatus>;
  collapsed: boolean;
  onToggle: () => void;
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
  collapsed,
  onToggle,
  onSelect,
  onRequestRemove,
  onAdd,
  onSettings,
  onOpenDashboard,
  canOpenDashboard,
  onCompose,
}: Props) {
  return (
    <aside className={`sidebar ${collapsed ? "collapsed" : ""}`}>
      <div className="brand">
        <div className="brand-mark">{BRAND.initial}</div>
        {!collapsed && (
          <div className="brand-text">
            <div className="brand-name">{BRAND.name}</div>
            <div className="brand-sub">{BRAND.tagline}</div>
          </div>
        )}
        <button
          className="icon-btn sidebar-toggle"
          title={collapsed ? "展开侧边栏" : "收起侧边栏"}
          onClick={onToggle}
        >
          <ChevronIcon size={14} dir={collapsed ? "right" : "left"} />
        </button>
      </div>

      <div className="sidebar-label">
        {!collapsed && <span>项目</span>}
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
            <button
              className="project-item"
              title={collapsed ? project.name : undefined}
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
            <button
              className="project-delete"
              title="移除项目"
              onClick={() => onRequestRemove({ id: project.id, name: project.name })}
            >
              <CloseIcon size={13} />
            </button>
          </div>
        ))}
        {config.projects.length === 0 && !collapsed && (
          <div className="project-item-meta" style={{ padding: "10px 9px" }}>
            还没有项目，点右上角 + 新建
          </div>
        )}
      </div>

      <div className="sidebar-footer">
        <button
          className="sidebar-action"
          title="提想法"
          onClick={onCompose}
          disabled={config.projects.length === 0}
        >
          <IdeaIcon size={15} />
          {!collapsed && "提想法"}
        </button>
        {canOpenDashboard && (
          <button className="sidebar-action" title="打开完整看板" onClick={onOpenDashboard}>
            <TerminalIcon size={15} />
            {!collapsed && "打开完整看板"}
          </button>
        )}
        <button className="sidebar-action" title="设置" onClick={onSettings}>
          <SettingsIcon size={15} />
          {!collapsed && "设置"}
        </button>
      </div>
    </aside>
  );
}
