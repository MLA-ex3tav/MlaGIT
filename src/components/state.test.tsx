import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ErrorState, LoadingState } from "./state";

describe("estados de carga y error", () => {
  it("muestra el texto de carga", () => {
    render(<LoadingState label="Cargando repositorios…" />);
    expect(screen.getByRole("status")).toHaveTextContent(
      /cargando repositorios/i,
    );
  });

  it("muestra el error y permite reintentar", async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    render(
      <ErrorState
        error={{ code: "NETWORK", message: "Sin conexión", retryable: true }}
        onRetry={onRetry}
      />,
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/sin conexión/i);
    await user.click(screen.getByRole("button", { name: /reintentar/i }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});
