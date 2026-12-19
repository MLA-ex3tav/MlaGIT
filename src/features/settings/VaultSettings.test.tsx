import { expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { VaultSettings } from "./VaultSettings";

it("valida la confirmación y pide la clave actual al cambiarla", async () => {
  const user = userEvent.setup();
  vi.spyOn(api, "vaultPassphraseStatus").mockResolvedValue(false);
  const save = vi.spyOn(api, "vaultSetPassphrase").mockResolvedValue(null);
  render(<QueryClientProvider client={new QueryClient()}><VaultSettings /></QueryClientProvider>);
  const next = await screen.findByLabelText("Nueva clave");
  const confirm = screen.getByLabelText("Confirmar nueva clave");
  const submit = screen.getByRole("button", { name: "Guardar clave" });
  await user.type(next, "demo1");
  await user.type(confirm, "demo");
  await user.click(submit);
  expect(save).not.toHaveBeenCalled();
  await user.type(confirm, "1");
  await user.click(submit);
  expect(save).toHaveBeenCalledWith(null, "demo1");
  await user.type(await screen.findByLabelText("Clave actual"), "demo1");
  await user.type(screen.getByLabelText("Nueva clave"), "demo2");
  await user.type(screen.getByLabelText("Confirmar nueva clave"), "demo2");
  await user.click(screen.getByRole("button", { name: "Guardar clave" }));
  expect(save).toHaveBeenLastCalledWith("demo1", "demo2");
  vi.restoreAllMocks();
});
