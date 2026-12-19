import type { ReactNode } from "react";
import { ContextActions } from "@/components/ui/context-menu";

import { BuildConsole } from "@/features/publish/BuildConsole";
import { DependencyDock } from "@/features/publish/DependencyDock";
import { WirelessDock } from "@/features/publish/WirelessDock";

export function AppLayout({
  sidebar,
  children,
  onSelectProject,
  contextActions,
}: {
  sidebar: ReactNode;
  children: ReactNode;
  onSelectProject?: (projectId: string) => void;
  contextActions: ReactNode;
}) {
  return (
    <div className="flex h-screen overflow-hidden bg-background text-foreground">
      {sidebar}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <ContextActions
          label="MlaGIT"
          trigger={<main className="min-w-0 flex-1 overflow-hidden">{children}</main>}
        >
          {contextActions}
        </ContextActions>
        <WirelessDock onOpenProject={onSelectProject} />
        <BuildConsole />
        <DependencyDock />
      </div>
    </div>
  );
}
