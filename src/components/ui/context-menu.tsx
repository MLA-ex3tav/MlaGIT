import type { ReactElement, ReactNode } from "react";
import { ContextMenu } from "@base-ui/react/context-menu";

export function ContextActions({
  trigger,
  label,
  children,
}: {
  trigger: ReactElement;
  label: string;
  children: ReactNode;
}) {
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger
        render={trigger}
        onContextMenu={(event) => {
          if (event.target instanceof Element && event.target.closest("input, textarea, [contenteditable=true]")) {
            event.preventBaseUIHandler();
          }
        }}
      />
      <ContextMenu.Portal>
        <ContextMenu.Positioner className="z-50" sideOffset={4}>
          <ContextMenu.Popup
            aria-label={label}
            className="min-w-48 max-w-[calc(100vw-1rem)] rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-lg outline-none"
          >
            {children}
          </ContextMenu.Popup>
        </ContextMenu.Positioner>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}

export function ContextAction(props: ContextMenu.Item.Props) {
  return (
    <ContextMenu.Item
      {...props}
      className="flex cursor-default items-center gap-2 rounded-md px-2.5 py-1.5 text-[13px] outline-none data-disabled:opacity-50 data-highlighted:bg-accent [&_svg]:size-4 [&_svg]:shrink-0"
    />
  );
}
