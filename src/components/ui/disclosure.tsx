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
}: {
  title: string;
  summary?: string;
  icon?: LucideIcon;
  children: ReactNode;
  defaultOpen?: boolean;
  className?: string;
  contentClassName?: string;
}) {
  return (
    <details
      open={defaultOpen}
      className={cn(
        "disclosure rounded-lg border border-border/70 bg-card/30",
        className,
      )}
    >
      <summary className="flex cursor-pointer items-center gap-2 rounded-lg px-3 py-3 text-[13px] text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring">
        <ChevronRightIcon aria-hidden="true" className="disclosure-chevron size-3.5 shrink-0" />
        {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0" /> : null}
        <span className="font-medium text-foreground">{title}</span>
        {summary ? (
          <span className="ml-auto truncate font-mono text-[10.5px] text-muted-foreground">
            {summary}
          </span>
        ) : null}
      </summary>
      <div
        className={cn(
          "disclosure-body border-t border-border/60 px-3 py-3",
          contentClassName,
        )}
      >
        {children}
      </div>
    </details>
  );
}
