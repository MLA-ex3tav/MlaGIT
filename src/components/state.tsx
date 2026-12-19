import { AlertTriangleIcon, Loader2Icon, RefreshCwIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { toAppError } from "@/lib/api";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

export function LoadingState({
  label,
  className,
}: {
  label?: string;
  className?: string;
}) {
  return (
    <div
      role="status"
      className={cn(
        "flex items-center gap-2 p-4 text-[12.5px] text-muted-foreground",
        className,
      )}
    >
      <Loader2Icon className="size-3.5 animate-spin text-ring" />
      {label ?? strings.common.loading}
    </div>
  );
}

export function ErrorState({
  error,
  onRetry,
  className,
}: {
  error: unknown;
  onRetry?: () => void;
  className?: string;
}) {
  const parsed = toAppError(error);
  return (
    <div
      role="alert"
      className={cn(
        "flex flex-wrap items-center gap-2 rounded-md border border-destructive/25 bg-destructive/8 p-3 text-[12.5px] text-destructive",
        className,
      )}
    >
      <AlertTriangleIcon className="size-4 shrink-0" />
      <span className="min-w-0 flex-1">{parsed.message}</span>
      {onRetry ? (
        <Button size="xs" variant="outline" onClick={onRetry}>
          <RefreshCwIcon />
          {strings.common.retry}
        </Button>
      ) : null}
    </div>
  );
}
