import type { ReactNode } from "react";
import { ChevronRightIcon } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import { cn } from "@/lib/utils";

export function Disclosure({
  title,
  summary,
  icon: Icon,
  children,
  defaultOpen = false,
  className,
  contentClassName,
  onOpenChange,
}: {
  title: string;
  summary?: string;
  icon?: LucideIcon;
  children: ReactNode;
  defaultOpen?: boolean;
  className?: string;
  contentClassName?: string;
  onOpenChange?: (open: boolean) => void;
}) {
  return (
    <details
      open={defaultOpen}
      onToggle={onOpenChange ? (event) => onOpenChange(event.currentTarget.open) : undefined}
      className={cn(
        "disclosure rounded-xl border border-border/70 bg-card",
        className,
      )}
    >
      <summary className="flex cursor-pointer items-center gap-3 rounded-xl px-4 py-3.5 text-[13px] text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring">
        {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0" /> : null}
        <span className="mr-auto shrink-0 font-semibold text-foreground">{title}</span>
        {summary ? (
          <span className="ml-auto truncate font-mono text-[10.5px] text-muted-foreground">
            {summary}
          </span>
        ) : null}
        <ChevronRightIcon aria-hidden="true" className="disclosure-chevron size-4 shrink-0" />
      </summary>
      <div
        className={cn(
          "disclosure-body border-t border-border/60 p-4",
          contentClassName,
        )}
      >
        {children}
      </div>
    </details>
  );
}
