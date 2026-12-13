import { useEffect, useState } from "react";

import { cn } from "@/lib/utils";

function formatElapsed(seconds: number) {
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  return `${minutes}:${String(rest).padStart(2, "0")}`;
}

export function TaskProgress({
  label,
  detail,
  className,
}: {
  label: string;
  detail?: string | null;
  className?: string;
}) {
  const [seconds, setSeconds] = useState(0);

  useEffect(() => {
    const timer = window.setInterval(
      () => setSeconds((value) => value + 1),
      1000,
    );
    return () => window.clearInterval(timer);
  }, []);

  return (
    <div
      role="status"
      className={cn(
        "rounded-lg border border-border/70 bg-card/40 px-3 py-2.5",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-3">
        <span className="min-w-0 truncate text-[12px] font-medium">
          {label}
        </span>
        <span aria-hidden="true" className="shrink-0 font-mono text-[10.5px] tabular-nums text-muted-foreground">
          {formatElapsed(seconds)}
        </span>
      </div>

      {detail ? (
        <p className="mt-1 truncate font-mono text-[10.5px] text-muted-foreground">
          {detail}
        </p>
      ) : null}

      <div className="mt-2 h-1 overflow-hidden rounded-full bg-muted">
        <div className="h-full w-1/3 animate-[mlagit-progress_1.1s_ease-in-out_infinite] rounded-full bg-ring motion-reduce:animate-none" />
      </div>
    </div>
  );
}
