import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "@/lib/api";
import type { WirelessStatus } from "@/lib/bindings";

import { WirelessDock } from "./WirelessDock";
import { useWirelessStore } from "./wireless-store";

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      wirelessStatus: vi.fn(),
      wirelessStop: vi.fn(),
      openProjectPath: vi.fn(),
    },
  };
});

const runningStatus: WirelessStatus = {
  adbAvailable: true,
  adbPath: "C:/Android/platform-tools/adb.exe",
  devices: [],
  pairingServices: [],
  connectServices: [],
  lanIp: "192.168.3.103",
  session: {
    running: true,
    mode: "capacitor",
    device: "192.168.3.107:38145",
    url: "http://localhost:5173",
    logPath: "C:/demo/MlaGIT/logs/wireless.log",
    detail: "Live View abierto. Los cambios se actualizan desde Vite.",
  },
};

function renderDock(onOpenProject = vi.fn()) {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <WirelessDock onOpenProject={onOpenProject} />
    </QueryClientProvider>,
  );
}

describe("WirelessDock", () => {
  beforeEach(() => {
    useWirelessStore.getState().reset();
    vi.mocked(api.wirelessStatus).mockReset();
    vi.mocked(api.wirelessStop).mockReset();
    vi.mocked(api.openProjectPath).mockReset();
  });

  it("muestra Live View activo en segundo plano y permite detenerlo desde la barra", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(runningStatus);
    vi.mocked(api.wirelessStop).mockResolvedValue({
      ...runningStatus,
      session: { running: false },
    });
    useWirelessStore
      .getState()
      .setSession("p1", "Fica Tostadores", "mobile", runningStatus.session);

    renderDock();
    const dock = screen.getByRole("region", {
      name: /live view en segundo plano/i,
    });
    expect(dock).toHaveTextContent("Fica Tostadores");
    expect(dock).toHaveTextContent("http://localhost:5173");

    await user.click(screen.getByRole("button", { name: /^detener$/i }));
    expect(api.wirelessStop).toHaveBeenCalledWith("p1");
    await waitFor(() =>
      expect(
        screen.queryByRole("region", { name: /live view en segundo plano/i }),
      ).not.toBeInTheDocument(),
    );
  });

  it("abre el panel del proyecto activo desde la barra", async () => {
    const user = userEvent.setup();
    const onOpenProject = vi.fn();
    vi.mocked(api.wirelessStatus).mockResolvedValue(runningStatus);
    useWirelessStore
      .getState()
      .setSession("p1", "Fica Tostadores", "mobile", runningStatus.session);

    renderDock(onOpenProject);
    await user.click(await screen.findByRole("button", { name: /^abrir$/i }));
    expect(onOpenProject).toHaveBeenCalledWith("p1");
    expect(useWirelessStore.getState().openRequest).toBe("p1");
  });

  it("quita la barra si la sesión en segundo plano termina con error", async () => {
    vi.mocked(api.wirelessStatus).mockResolvedValue({
      ...runningStatus,
      session: {
        running: false,
        mode: "failed",
        detail: "Gradle build failed",
      },
    });
    useWirelessStore
      .getState()
      .setSession("p1", "Fica Tostadores", "mobile", runningStatus.session);

    renderDock();
    await waitFor(() =>
      expect(
        screen.queryByRole("region", { name: /live view en segundo plano/i }),
      ).not.toBeInTheDocument(),
    );
    expect(useWirelessStore.getState().sessions).toEqual({});
  });
});
