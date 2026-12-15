import { useEffect, useRef, useState } from "react";
import type { LogLine } from "../types";
import { CopyIcon } from "./Icons";
import { translateLogLine } from "../logTranslate";

type Props = {
  logs: LogLine[];
  onCopy: (text: string) => void;
};

export function Logs({ logs, onCopy }: Props) {
  const [autoScroll, setAutoScroll] = useState(true);
  const [chinese, setChinese] = useState(() => localStorage.getItem("agentdeck.logs.chinese") !== "0");
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!autoScroll) return;
    const box = boxRef.current;
    if (box) box.scrollTop = box.scrollHeight;
  }, [logs, autoScroll]);

  return (
    <div>
      <div className="logs-toolbar">
        <label className="row" style={{ color: "var(--text-dim)", gap: 6 }}>
          <input
            type="checkbox"
            checked={autoScroll}
            onChange={(e) => setAutoScroll(e.target.checked)}
            style={{ accentColor: "var(--accent)" }}
          />
          自动滚动
        </label>
        <label className="row" style={{ color: "var(--text-dim)", gap: 6 }}>
          <input
            type="checkbox"
            checked={chinese}
            onChange={(e) => {
              setChinese(e.target.checked);
              localStorage.setItem("agentdeck.logs.chinese", e.target.checked ? "1" : "0");
            }}
            style={{ accentColor: "var(--accent)" }}
          />
          中文
        </label>
        <span className="field-hint">{logs.length} 行</span>
        <div style={{ flex: 1 }} />
        <button
          className="btn sm"
          onClick={() =>
            onCopy(
              logs
                .map((l) => `${l.at} ${chinese ? translateLogLine(l.line) : l.line}`)
                .join("\n"),
            )
          }
        >
          <CopyIcon size={13} />
          复制全部
        </button>
      </div>
      <div className="logs" ref={boxRef}>
        {logs.length === 0 && (
          <div className="field-hint">还没有日志。启动项目后，引擎的输出会实时出现在这里。</div>
        )}
        {logs.map((line, index) => (
          <div className={`log-line ${line.stream}`} key={index}>
            <span className="log-time">{line.at}</span>
            <span className="log-text">
              {chinese ? translateLogLine(line.line) : line.line}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
