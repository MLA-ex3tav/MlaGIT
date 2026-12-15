import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "@/lib/api";
import type { Project, WirelessStatus } from "@/lib/bindings";

import { WirelessPanel } from "./WirelessPanel";

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      wirelessStatus: vi.fn(),
      wirelessPair: vi.fn(),
      wirelessConnect: vi.fn(),
      wirelessDisconnect: vi.fn(),
      wirelessRun: vi.fn(),
      wirelessStop: vi.fn(),
      openProjectPath: vi.fn(),
    },
  };
});

const project: Project = {
  id: "p1",
  name: "demo",
  path: "C:/demo",
  remoteUrl: null,
  defaultBranch: "main",
  githubOwner: null,
  githubRepo: null,
  createdAt: "2026-12-06T00:00:00Z",
  lastOpenedAt: null,
};

const baseStatus: WirelessStatus = {
  adbAvailable: true,
  adbPath: "C:/Android/platform-tools/adb.exe",
  devices: [],
  pairingServices: [
    {
      name: "adb-1",
      service: "_adb-tls-pairing._tcp",
      address: "192.168.3.50",
      port: 37123,
    },
  ],
  connectServices: [
    {
      name: "adb-1",
      service: "_adb-tls-connect._tcp",
      address: "192.168.3.50",
      port: 41235,
    },
  ],
  lanIp: "192.168.3.103",
  session: { running: false },
};

const connectedStatus: WirelessStatus = {
  ...baseStatus,
  devices: [
    {
      serial: "192.168.3.50:41235",
      state: "device",
      model: "Pixel 7",
      wireless: true,
    },
  ],
};

function renderPanel(mode: "web" | "mobile") {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <WirelessPanel project={project} mode={mode} />
    </QueryClientProvider>,
  );
}

describe("WirelessPanel", () => {
  beforeEach(() => {
    vi.mocked(api.wirelessStatus).mockReset();
    vi.mocked(api.wirelessPair).mockReset();
    vi.mocked(api.wirelessRun).mockReset();
    vi.mocked(api.wirelessStop).mockReset();
  });

  it("empareja el móvil y lanza la app en modo dev", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessPair).mockResolvedValue(connectedStatus);
    vi.mocked(api.wirelessRun).mockResolvedValue({
      ...connectedStatus,
      session: {
        running: true,
        mode: "capacitor",
        device: "192.168.3.50:41235",
        url: "http://localhost:5173",
        logPath: "C:/demo/MlaGIT/logs/wireless.log",
        detail: "Compilando e instalando la app en el móvil…",
      },
    });

    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    expect(await screen.findByRole("dialog", { name: /conexión por wi-fi/i })).toBeInTheDocument();
    expect(api.wirelessStatus).toHaveBeenCalledWith("p1");

    await user.type(await screen.findByLabelText(/código de 6 dígitos/i), "123456");
    await user.click(screen.getByRole("button", { name: /^emparejar$/i }));
    expect(api.wirelessPair).toHaveBeenCalledWith("p1", "192.168.3.50:37123", "123456");

    expect(await screen.findByText("Pixel 7")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /probar app en modo dev/i }));
    expect(api.wirelessRun).toHaveBeenCalledWith("p1", "192.168.3.50:41235");
    expect(
      await screen.findByText(/compilando e instalando la app en el móvil/i),
    ).toBeInTheDocument();
  });

  it("abre la web en el móvil y permite detener la sesión", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(connectedStatus);
    vi.mocked(api.wirelessRun).mockResolvedValue({
      ...connectedStatus,
      session: {
        running: true,
        mode: "web",
        device: "192.168.3.50:41235",
        url: "http://localhost:3000",
        logPath: "C:/demo/MlaGIT/logs/wireless.log",
        detail: "Web abierta en el navegador del móvil: http://localhost:3000",
      },
    });
    vi.mocked(api.wirelessStop).mockResolvedValue(connectedStatus);

    renderPanel("web");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /abrir web en el móvil/i }));
    expect(api.wirelessRun).toHaveBeenCalledWith("p1", "192.168.3.50:41235");
    expect(await screen.findByText("http://localhost:3000")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^detener$/i }));
    expect(api.wirelessStop).toHaveBeenCalledWith("p1");
  });
});
