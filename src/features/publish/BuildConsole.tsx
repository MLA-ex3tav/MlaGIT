import { Suspense, lazy, useEffect, useRef, useState } from "react";
import {
  FolderOpenIcon,
  HammerIcon,
  RotateCcwIcon,
  TerminalIcon,
  XIcon,
} from "lucide-react";

import { api } from "@/lib/api";
import { fileName } from "@/lib/format";
import { notifyOpenError } from "@/lib/notify";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { useProjectTasksStore } from "./project-tasks-store";

const labels = strings.publish;

const TerminalView = lazy(() => import("./TerminalView"));

export function BuildConsole() {
  const consoleState = useProjectTasksStore((state) => state.console);
  const closeConsole = useProjectTasksStore((state) => state.closeConsole);
  const setConsoleTab = useProjectTasksStore((state) => state.setConsoleTab);
  const projectId = consoleState.projectId;
  const entry = useProjectTasksStore((state) =>
    projectId ? state.tasks[projectId] : undefined,
  );
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const [terminalMounted, setTerminalMounted] = useState(
    consoleState.tab === "terminal",
  );
  const [restartKey, setRestartKey] = useState(0);

  const tab = consoleState.tab;
  const buildResult = entry?.buildResult ?? null;
  const active = entry?.active ?? null;
  const running =
    active?.kind === "build" || active?.kind === "buildAndPublish";
  const lines = entry?.lines ?? [];
  const errorMessage = !buildResult && !running ? entry?.dock?.error : null;

  const lineCount = buildResult ? buildResult.output.length : lines.length;

  useEffect(() => {
    if (tab === "terminal") setTerminalMounted(true);
  }, [tab]);

  useEffect(() => {
    if (tab !== "output") return;
    const body = bodyRef.current;
    if (!body || !consoleState.open) return;
    body.scrollTop = body.scrollHeight;
  }, [
    consoleState.open,
    consoleState.projectId,
    tab,
    lineCount,
    buildResult,
  ]);

  if (!consoleState.open || !projectId) return null;

  const projectName = consoleState.projectName ?? "";
  const success = buildResult?.success ?? false;
  const failed =
    Boolean(buildResult && !buildResult.success) ||
    Boolean(!buildResult && !running && errorMessage);
  const statusLabel = buildResult
    ? `${success ? labels.buildOk : labels.buildFailed} · ${(
        buildResult.durationMs / 1000
      ).toFixed(1)}s · exit ${buildResult.exitCode ?? "?"}`
    : running && active
      ? `${active.label} · ${active.percent}%`
      : errorMessage ?? labels.consoleEmpty;

  const artifactsDir = buildResult?.artifactsDir ?? null;

  const restartTerminal = async () => {
    await api.terminalClose(projectId).catch(() => undefined);
    setRestartKey((value) => value + 1);
  };

  return (
    <section
      aria-label={labels.consoleTitle}
      className="animate-console-in flex h-[min(38vh,340px)] min-h-44 shrink-0 flex-col border-t border-border bg-[#0f1014] text-[#dfe1ea]"
    >
      <header className="flex h-9 shrink-0 items-center gap-2 border-b border-white/10 px-2 font-mono text-[11px]">
        <div
          role="tablist"
          aria-label={labels.consoleTitle}
          className="flex shrink-0 items-center gap-0.5"
        >
          <button
            type="button"
            role="tab"
            aria-selected={tab === "output"}
            onClick={() => setConsoleTab("output")}
            className={cn(
              "flex items-center gap-1.5 rounded px-2 py-1 transition-colors focus-visible:outline-2 focus-visible:outline-[#b3adff]",
              tab === "output"
                ? "bg-white/10 text-white"
                : "text-[#8f93a6] hover:bg-white/5 hover:text-[#cfd2de]",
            )}
          >
            <HammerIcon aria-hidden="true" className="size-3.5" />
            {labels.consoleTabOutput}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "terminal"}
            onClick={() => setConsoleTab("terminal")}
            className={cn(
              "flex items-center gap-1.5 rounded px-2 py-1 transition-colors focus-visible:outline-2 focus-visible:outline-[#b3adff]",
              tab === "terminal"
                ? "bg-white/10 text-white"
                : "text-[#8f93a6] hover:bg-white/5 hover:text-[#cfd2de]",
            )}
          >
            <TerminalIcon aria-hidden="true" className="size-3.5" />
            {labels.consoleTabTerminal}
          </button>
        </div>

        <span className="ml-1 min-w-0 flex-1 truncate text-[10.5px] text-[#8f93a6]">
          {projectName ? <span>{projectName}</span> : null}
          {tab === "output" ? (
            <>
              {projectName ? " · " : null}
              <span
                className={cn(
                  success
                    ? "text-[#68d5ad]"
                    : failed
                      ? "text-[#ff818e]"
                      : running
                        ? "text-[#b3adff]"
                        : "text-[#cfd2de]",
                )}
              >
                {statusLabel}
              </span>
            </>
          ) : null}
        </span>

        <div className="ml-auto flex shrink-0 items-center gap-1">
          {tab === "output" && artifactsDir ? (
            <button
              type="button"
              onClick={() =>
                void api
                  .openProjectPath(projectId, artifactsDir)
                  .catch(notifyOpenError)
              }
              className="flex items-center gap-1.5 rounded px-1.5 py-1 text-[10.5px] text-[#a3a7b6] transition-colors hover:bg-white/10 hover:text-white focus-visible:outline-2 focus-visible:outline-[#b3adff]"
            >
              <FolderOpenIcon aria-hidden="true" className="size-3.5" />
              {labels.openFolder}
            </button>
          ) : null}
          {tab === "terminal" ? (
            <button
              type="button"
              onClick={() => void restartTerminal()}
              aria-label={labels.consoleRestart}
              title={labels.consoleRestart}
              className="flex items-center gap-1.5 rounded px-1.5 py-1 text-[10.5px] text-[#a3a7b6] transition-colors hover:bg-white/10 hover:text-white focus-visible:outline-2 focus-visible:outline-[#b3adff]"
            >
              <RotateCcwIcon aria-hidden="true" className="size-3.5" />
              <span className="hidden sm:inline">{labels.consoleRestart}</span>
            </button>
          ) : null}
          <button
            type="button"
            onClick={closeConsole}
            aria-label={labels.consoleClose}
            title={labels.consoleClose}
            className="rounded p-1 text-[#8f93a6] transition-colors hover:bg-white/10 hover:text-white focus-visible:outline-2 focus-visible:outline-[#b3adff]"
          >
            <XIcon aria-hidden="true" className="size-3.5" />
          </button>
        </div>
      </header>

      <div
        ref={bodyRef}
        role="tabpanel"
        className={cn(
          "min-h-0 flex-1 overflow-auto px-3 py-2 [scrollbar-color:rgba(255,255,255,0.2)_transparent]",
          tab !== "output" && "hidden",
        )}
      >
        {buildResult ? (
          <pre className="whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-[#cfd2de]">
            {buildResult.output || "—"}
          </pre>
        ) : running ? (
          <div className="space-y-0.5 font-mono text-[11.5px] leading-relaxed text-[#cfd2de]">
            {lines.map((line, index) => (
              <p key={`${index}-${line}`} className="break-words">
                <span className="mr-2 select-none text-[#5c6070]">›</span>
                {line}
              </p>
            ))}
            {active ? (
              <p className="break-words text-[#b3adff]">
                <span className="mr-2 select-none text-[#5c6070]">›</span>
                {active.stage || active.detail || labels.compiling}…{" "}
                {active.percent}%
              </p>
            ) : null}
          </div>
        ) : (
          <pre className="whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-[#8f93a6]">
            {errorMessage || lines.join("\n") || labels.consoleEmpty}
          </pre>
        )}
      </div>

      {terminalMounted ? (
        <div
          className={cn(
            "min-h-0 flex-1 overflow-hidden",
            tab !== "terminal" && "hidden",
          )}
        >
          <Suspense
            fallback={
              <p className="px-3 py-2 font-mono text-[11px] text-[#8f93a6]">
                {labels.consoleLoading}
              </p>
            }
          >
            <TerminalView
              key={`${projectId}-${restartKey}`}
              projectId={projectId}
              active={tab === "terminal"}
            />
          </Suspense>
        </div>
      ) : null}

      {tab === "output" &&
      buildResult &&
      (buildResult.artifacts.length > 0 || buildResult.artifactsDir) ? (
        <footer className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-t border-white/10 px-3 py-1.5 font-mono text-[10.5px] text-[#8f93a6]">
          {buildResult.artifacts.length > 0 ? (
            <span className="min-w-0 truncate">
              {labels.artifacts}:{" "}
              <span className="text-[#cfd2de]">
                {buildResult.artifacts.map(fileName).join(", ")}
              </span>
            </span>
          ) : null}
          {buildResult.artifactsDir ? (
            <span className="min-w-0 truncate" title={buildResult.artifactsDir}>
              {labels.savedTo}{" "}
              <span className="text-[#cfd2de]">
                {buildResult.artifactsDir}
              </span>
            </span>
          ) : null}
        </footer>
      ) : null}
    </section>
  );
}
