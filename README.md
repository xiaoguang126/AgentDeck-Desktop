# Sortie Desktop

把 [Sortie](https://sortie-ai.com) 的进度看板、进程管理和钉钉通知装进一个桌面 App。目标是：不用同时开终端和浏览器，任务完成、失败或需要人工时，钉钉群里直接收到一条消息。

- 菜单栏常驻，点一下回到窗口
- 一个窗口里启动 / 停止 / 重启 sortie，选项目、看端口和 PID
- 如果 sortie 已经在终端或其他进程里跑着，桌面版会自动识别成「外部运行中」，只做显示、不重复启动
- 实时显示运行中的会话、重试队列、需要处理的事项和最近完成的运行
- 需要完整界面时，一键打开内嵌的 sortie 原生看板窗口（不用再开浏览器）
- 本地 webhook 转发：sortie → 桌面版 → 钉钉机器人（支持加签）+ macOS 系统通知
- 开机自启、单实例、关闭窗口不退出

## 它是怎么接上 sortie 的

sortie 本身支持 `notifications` 里的 `webhook` 类型。桌面版在本机监听一个端口（默认 `7679`），接收 sortie 推来的 JSON，再转成钉钉的 markdown 消息。

在项目的 `WORKFLOW.md` 里加一段（设置页会按当前项目生成可直接复制的版本）：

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

## 配置

设置存在 `~/Library/Application Support/sortie-desktop/config.json`，包括：

- 项目列表（WORKFLOW.md 路径、端口、.env、是否自动启动）
- 钉钉 Webhook、加签密钥、@ 手机号、订阅的事件
- 本地转发端口、系统通知开关、开机自启、sortie 二进制路径

## 结构

```
src/                   React + TypeScript 界面
  App.tsx              轮询、事件订阅、整体布局
  components/          侧栏、概览、日志、设置、添加项目
src-tauri/src/
  supervisor.rs        启动/停止 sortie，抓 stdout/stderr，监控退出
  relay.rs             axum 本地 webhook 服务（/notify/:project_id）
  dingtalk.rs          钉钉加签与消息格式
  sortie_api.rs        读取 /api/v1/state 和 /api/v1/runs
  commands.rs          Tauri IPC 命令
  tray.rs              菜单栏图标和菜单
```

## 说明

- 钉钉只负责「发消息」，不负责重试：sortie 发送失败本身也不重试，桌面版会把失败写进项目日志。
- 桌面版退出时会向它启动的 sortie 进程发送 SIGTERM；手动在终端里跑的 sortie 不受影响。
- 看板窗口直接加载 `http://127.0.0.1:<port>/ui/`，和浏览器里看到的一致。
