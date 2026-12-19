import { act, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { TaskProgress } from "./task-progress";

describe("TaskProgress", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("muestra el tiempo transcurrido", () => {
    vi.useFakeTimers();
    render(<TaskProgress label="Compilando" detail="npm run build" />);

    expect(screen.getByText("0s")).toBeInTheDocument();
    expect(screen.getByText("npm run build")).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(2000);
    });

    expect(screen.getByText("2s")).toBeInTheDocument();
  });

  it("formatea minutos", () => {
    vi.useFakeTimers();
    render(<TaskProgress label="Publicando" />);

    act(() => {
      vi.advanceTimersByTime(65_000);
    });

    expect(screen.getByText("1:05")).toBeInTheDocument();
  });

  it("muestra barra determinada con porcentaje cuando se indica percent", () => {
    render(<TaskProgress label="Actualizando vite" detail="Descargando…" percent={64} />);

    expect(screen.getByText("64%")).toBeInTheDocument();
    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "64");
  });
});
