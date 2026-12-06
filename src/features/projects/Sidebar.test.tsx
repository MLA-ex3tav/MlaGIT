import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Sidebar } from "./Sidebar";
import { EmptyState } from "./EmptyState";

const base = {
  remoteUrl: null,
  defaultBranch: "main",
  createdAt: "2026-12-06T00:00:00Z",
  lastOpenedAt: null,
};

describe("Sidebar", () => {
  it("lista proyectos y marca el activo", () => {
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: "mla", githubRepo: "uno" },
          { ...base, id: "p2", name: "dos", path: "C:/dos", githubOwner: "mla", githubRepo: "dos" },
        ]}
        selectedId="p2"
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    expect(screen.getByText("dos").closest("button")).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(screen.getByText("uno").closest("button")).not.toHaveAttribute(
      "aria-current",
    );
  });

  it("selecciona un proyecto al hacer clic", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: null, githubRepo: null },
        ]}
        selectedId={null}
        onSelect={onSelect}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    await user.click(screen.getByText("uno"));
    expect(onSelect).toHaveBeenCalledWith("p1");
  });

  it("muestra el estado vacío", () => {
    render(
      <Sidebar
        projects={[]}
        selectedId={null}
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );
    expect(screen.getByText(/sin proyectos/i)).toBeInTheDocument();
  });
});

describe("EmptyState", () => {
  it("invita a añadir un proyecto", async () => {
    const user = userEvent.setup();
    const onAdd = vi.fn();
    render(<EmptyState onAdd={onAdd} />);

    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));
    expect(onAdd).toHaveBeenCalledTimes(1);
  });
});
