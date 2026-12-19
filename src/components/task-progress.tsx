import * as m from "motion/react-m";
import { useEffect, useState } from "react";
import { XIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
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
  percent,
  startedAt,
  className,
  cancel,
}: {
  label: string;
  detail?: string | null;
  percent?: number;
  startedAt?: number;
  className?: string;
  cancel?: { label: string; onClick: () => void; pending: boolean };
}) {
  const [seconds, setSeconds] = useState(() =>
    startedAt ? Math.max(0, Math.floor((Date.now() - startedAt) / 1000)) : 0,
  );
  const clamped =
    typeof percent === "number"
      ? Math.max(0, Math.min(100, Math.round(percent)))
      : null;

  useEffect(() => {
    const compute = () =>
      startedAt
        ? Math.max(0, Math.floor((Date.now() - startedAt) / 1000))
        : null;
    const initial = compute();
    if (initial !== null) setSeconds(initial);
    const timer = window.setInterval(
      () =>
        setSeconds((value) => {
          const next = compute();
          return next !== null ? next : value + 1;
        }),
      1000,
    );
    return () => window.clearInterval(timer);
  }, [startedAt]);

  return (
    <div
      role="status"
      className={cn(
        "animate-enter rounded-xl bg-primary/5 px-4 py-3",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-3">
        <span className="min-w-0 truncate text-[12px] font-medium">
          {label}
        </span>
        <div className="flex shrink-0 items-center gap-2">
          {clamped !== null ? (
            <span className="font-mono text-[11px] font-medium tabular-nums text-foreground">
              {clamped}%
            </span>
          ) : null}
          <span aria-hidden="true" className="font-mono text-[10.5px] tabular-nums text-muted-foreground">
            {formatElapsed(seconds)}
          </span>
          {cancel ? (
            <Button
              size="icon-xs"
              variant="ghost"
              aria-label={cancel.label}
              title={cancel.label}
              disabled={cancel.pending}
              onClick={cancel.onClick}
            >
              <XIcon aria-hidden="true" />
            </Button>
          ) : null}
        </div>
      </div>

      {detail ? (
        <p className="mt-1 truncate font-mono text-[10.5px] text-muted-foreground">
          {detail}
        </p>
      ) : null}

      <div
        role={clamped !== null ? "progressbar" : undefined}
        aria-valuenow={clamped ?? undefined}
        aria-valuemin={clamped !== null ? 0 : undefined}
        aria-valuemax={clamped !== null ? 100 : undefined}
        className="mt-2 h-1.5 overflow-hidden rounded-full bg-primary/15"
      >
        {clamped !== null ? (
          <m.div
            className="h-full origin-left rounded-full bg-primary"
            initial={false}
            animate={{ scaleX: clamped / 100 }}
          />
        ) : (
          <div className="h-full w-1/3 animate-[mlagit-progress_1.1s_ease-in-out_infinite] rounded-full bg-ring motion-reduce:animate-none" />
        )}
      </div>
    </div>
  );
}
