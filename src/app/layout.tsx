import type { ReactNode } from "react";

export function AppLayout({
  sidebar,
  children,
}: {
  sidebar: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex h-screen overflow-hidden bg-background text-foreground">
      {sidebar}
      <main className="flex-1 overflow-hidden">{children}</main>
    </div>
  );
}
