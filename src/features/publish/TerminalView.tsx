import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";

import { api } from "@/lib/api";

type TerminalOutputEvent = {
  projectId: string;
  data: string;
};

type TerminalExitEvent = {
  projectId: string;
};

function decodeBase64(value: string): Uint8Array {
  const binary = atob(value);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

export default function TerminalView({
  projectId,
  active,
}: {
  projectId: string;
  active: boolean;
}) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const fitRef = useRef<(() => void) | null>(null);
  const focusRef = useRef<(() => void) | null>(null);
  const activeRef = useRef(active);
  activeRef.current = active;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const term = new Terminal({
      fontFamily:
        "'Geist Mono Variable', ui-monospace, SFMono-Regular, monospace",
      fontSize: 12,
      lineHeight: 1.25,
      cursorBlink: true,
      allowTransparency: false,
      scrollback: 5000,
      theme: {
        background: "#0f1014",
        foreground: "#cfd2de",
        cursor: "#b3adff",
        cursorAccent: "#0f1014",
        selectionBackground: "rgba(179, 173, 255, 0.3)",
        black: "#0f1014",
        red: "#ff818e",
        green: "#68d5ad",
        yellow: "#efbc70",
        blue: "#85baff",
        magenta: "#b3adff",
        cyan: "#7ad6e6",
        white: "#cfd2de",
        brightBlack: "#5c6070",
        brightRed: "#ff9aa5",
        brightGreen: "#8be3c2",
        brightYellow: "#f5cd8f",
        brightBlue: "#a3c9ff",
        brightMagenta: "#c9c5ff",
        brightCyan: "#a4e4ef",
        brightWhite: "#f0f1f5",
      },
    });
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(container);

    const fit = () => {
      if (container.clientWidth < 2 || container.clientHeight < 2) return;
      try {
        fitAddon.fit();
      } catch {
        // Container hidden or not measurable yet.
      }
    };
    fitRef.current = fit;
    focusRef.current = () => term.focus();

    let disposed = false;
    let ready = false;
    const pending: Uint8Array[] = [];
    let unlistenOutput: (() => void) | null = null;
    let unlistenExit: (() => void) | null = null;

    const dataSubscription = term.onData((data) => {
      void api.terminalWrite(projectId, data).catch(() => undefined);
    });
    const resizeSubscription = term.onResize(({ cols, rows }) => {
      void api.terminalResize(projectId, cols, rows).catch(() => undefined);
    });

    const connect = async () => {
      try {
        unlistenOutput = await listen<TerminalOutputEvent>(
          "terminal://output",
          (event) => {
            if (disposed || event.payload.projectId !== projectId) return;
            const bytes = decodeBase64(event.payload.data);
            if (ready) term.write(bytes);
            else pending.push(bytes);
          },
        );
        unlistenExit = await listen<TerminalExitEvent>(
          "terminal://exit",
          (event) => {
            if (disposed || event.payload.projectId !== projectId) return;
            term.writeln(
              "\r\n\x1b[38;2;143;147;166m[sesión terminada]\x1b[0m",
            );
          },
        );
      } catch {
        // Outside Tauri (tests): commands below will report the error.
      }
      if (disposed) return;
      fit();
      try {
        const info = await api.terminalOpen(projectId, term.cols, term.rows);
        if (disposed) return;
        if (info.buffer) term.write(decodeBase64(info.buffer));
        ready = true;
        for (const chunk of pending.splice(0)) term.write(chunk);
        if (activeRef.current) term.focus();
      } catch {
        if (disposed) return;
        ready = true;
        term.writeln(
          "\x1b[38;2;255;129;142mNo se pudo abrir la terminal.\x1b[0m",
        );
      }
    };
    void connect();

    const observer =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(fit)
        : null;
    observer?.observe(container);
    window.addEventListener("resize", fit);

    return () => {
      disposed = true;
      observer?.disconnect();
      window.removeEventListener("resize", fit);
      dataSubscription.dispose();
      resizeSubscription.dispose();
      unlistenOutput?.();
      unlistenExit?.();
      fitRef.current = null;
      focusRef.current = null;
      term.dispose();
    };
  }, [projectId]);

  useEffect(() => {
    if (!active) return;
    const frame = requestAnimationFrame(() => {
      fitRef.current?.();
      focusRef.current?.();
    });
    return () => cancelAnimationFrame(frame);
  }, [active]);

  return <div ref={containerRef} className="h-full w-full px-2 py-1" />;
}
