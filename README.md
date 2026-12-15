# AgentDeck

把 agent 任务编排器的进度看板、进程管理和钉钉通知装进一个桌面 App。目标是：不用同时开终端和浏览器，任务完成、失败或需要人工时，钉钉群里直接收到一条消息。

- 菜单栏常驻，点一下回到窗口
- 一个窗口里启动 / 停止 / 重启任务引擎，选项目、看端口和 PID
- 引擎已经在终端或其他进程里跑着时，自动识别成「外部运行中」，只做显示、不重复启动
- 实时显示运行中的会话、重试队列、需要处理的事项和最近完成的运行
- 需要完整界面时，一键打开内嵌的原生看板窗口（不用再开浏览器）
- 本地 webhook 转发：引擎 → 桌面版 → 钉钉机器人（支持加签）+ macOS 系统通知
- 开机自启、单实例、关闭窗口不退出

## 新建项目

桌面版内置了一份默认 WORKFLOW.md，新建项目只需要：

- GitHub 仓库（`owner/repo`）
- 项目目录（默认 `~/AgentDeck/<repo>`）
- GitHub Token（写入项目 `.env`，用于拉代码、推送、建 PR、建标签）

填过一次的 token 会记在 `~/Library/Application Support/agentdeck/config.json`（权限 600），下次新建项目自动带出；粘贴新的会覆盖旧的。

默认状态用标签表达：`status:to` → `status:doing` → `status:review` → `status:done`。引擎只领取 `status:to` 的 issue，跑完自动提交、推送分支、创建 PR，并把 PR 坐标写进 `.agentdeck/scm.json`；标签不存在时桌面版会通过 GitHub API 自动创建。创建 PR 用的是工作区里生成的 `create-pr.sh`（curl + token），不需要安装 `gh`，也不需要终端登录。

生成后会立刻用 `agentdeck validate` 校验，结果直接显示。已经有 WORKFLOW.md 的项目走「导入已有」即可。

## 通知链路

引擎支持在 `WORKFLOW.md` 里配置 webhook 通知。桌面版在本机监听一个端口（默认 `7679`），接收引擎推来的 JSON，再转成钉钉的 markdown 消息。

```yaml
notifications:
  - kind: webhook
    url: http://127.0.0.1:7679/notify/<project-id>
    events:
      - session.completed
      - session.stopped
      - session.failed
```

`session.stopped` 覆盖 agent 主动停下的情况（blocked / needs-human-review / no-change-needed），所以「需要人工」不会漏。

设置页里的「推送哪些事件」同时决定钉钉消息和 macOS 系统通知，两边不会各有一套开关。`agent.message` 需要显式勾选，默认不发。

## 开发

需要 Node 18+、Rust stable、Xcode Command Line Tools。

```bash
npm install
npm run tauri:dev      # 开发模式
npm run tauri:build    # 产出 .app / .dmg
```

产物在 `src-tauri/target/release/bundle/`。

## 改品牌

产品名和图标都可以换，不需要动业务代码：

- 界面里的名字、首字母、标语：`src/branding.ts`
- App 名、窗口标题、bundle id、安装包名：`src-tauri/tauri.conf.json`
- 二进制名（可选）：`src-tauri/Cargo.toml` 的 `name` 和 `package.json` 的 `name`
- 图标：替换 `src-tauri/icons/app-icon.png` 后运行
  `npx tauri icon src-tauri/icons/app-icon.png -o src-tauri/icons`

## 配置

设置存在 `~/Library/Application Support/agentdeck/config.json`（从 `agent-console` 或 `sortie-desktop` 旧目录首次启动时会自动迁移），包括：

- 项目列表（WORKFLOW.md 路径、端口、.env、是否自动启动）
- 钉钉 Webhook、加签密钥、@ 手机号、订阅的事件
- 本地转发端口、系统通知开关、开机自启、引擎路径

## 结构

```
src/                   React + TypeScript 界面
  branding.ts          产品名/标语，改品牌先改这里
  App.tsx              轮询、事件订阅、整体布局
  components/          侧栏、概览、日志、设置、添加项目
src-tauri/src/
  supervisor.rs        启动/停止引擎，抓 stdout/stderr，监控退出
  relay.rs             axum 本地 webhook 服务（/notify/:project_id）
  dingtalk.rs          钉钉加签与消息格式
  engine_api.rs        读取 /api/v1/state 和 /api/v1/runs
  commands.rs          Tauri IPC 命令
  tray.rs              菜单栏图标和菜单
```

## 说明

- 底层调度器是 AgentDeck 引擎（[xiaoguang126/agentdeck](https://github.com/xiaoguang126/agentdeck)，基于 Apache-2.0 的 sortie fork）。本应用只调用它的 HTTP API 和 webhook，不修改引擎代码。
- 钉钉只负责「发消息」，不负责重试；引擎发送失败本身也不重试，桌面版会把失败写进项目日志。
- 桌面版退出时会向它启动的引擎进程发送 SIGTERM；手动在终端里跑的实例不受影响。
- 看板窗口直接加载 `http://127.0.0.1:<port>/ui/`。
