import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "@/lib/api";
import type { Project, WirelessStatus } from "@/lib/bindings";

import { WirelessPanel } from "./WirelessPanel";
import { useWirelessStore } from "./wireless-store";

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
      wirelessQrStart: vi.fn(),
      wirelessQrPoll: vi.fn(),
      wirelessQrCancel: vi.fn(),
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
    useWirelessStore.getState().reset();
    localStorage.removeItem("mlagit.wireless.pendingHost.p1");
    vi.mocked(api.wirelessStatus).mockReset();
    vi.mocked(api.wirelessPair).mockReset();
    vi.mocked(api.wirelessConnect).mockReset();
    vi.mocked(api.wirelessRun).mockReset();
    vi.mocked(api.wirelessStop).mockReset();
    vi.mocked(api.wirelessQrStart).mockReset();
    vi.mocked(api.wirelessQrPoll).mockReset();
    vi.mocked(api.wirelessQrCancel).mockReset().mockResolvedValue(null);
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

  it("evita conectar con el puerto de vinculación o mientras se escribe el código", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue({
      ...baseStatus,
      pairingServices: [],
      connectServices: [],
      devices: ["34031", "38535"].map((port) => ({
        serial: `192.168.3.107:${port}`, state: "offline", model: null, wireless: true,
      })),
    });
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    expect(await screen.findByText(/Conectados · 0/)).toBeInTheDocument();
    const connect = screen.getByRole("button", { name: /^conectar$/i });
    await user.type(screen.getByLabelText(/^IP:puerto$/i), "192.168.3.107:34031");
    expect(connect).toBeEnabled();
    await user.type(screen.getByLabelText(/código de 6 dígitos/i), "123456");
    expect(connect).toBeDisabled();
    expect(screen.getByText(/copia aquí la IP/i)).toBeInTheDocument();
    await user.type(screen.getByLabelText(/IP:puerto de emparejamiento/i), "192.168.3.107:38535");
    expect(screen.getByRole("button", { name: /^emparejar$/i })).toBeEnabled();
  });

  it("conserva la IP vinculada y permite escribir solo el puerto sin mDNS", async () => {
    const user = userEvent.setup();
    const pending = { ...baseStatus, connectServices: [], pendingHost: "192.168.3.50" };
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessPair).mockResolvedValue(pending);
    vi.mocked(api.wirelessConnect).mockResolvedValue(connectedStatus);
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.type(await screen.findByLabelText(/código de 6 dígitos/i), "123456");
    await user.click(screen.getByRole("button", { name: /^emparejar$/i }));
    await user.type(await screen.findByLabelText("Puerto de conexión"), "41235");
    await user.click(screen.getByRole("button", { name: /^conectar$/i }));
    expect(api.wirelessConnect).toHaveBeenCalledWith("p1", "192.168.3.50:41235");
    expect(await screen.findByText("Pixel 7")).toBeInTheDocument();
  });

  it("conecta una vez cuando Android anuncia el puerto después de vincular", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessPair).mockResolvedValue({ ...baseStatus, pendingHost: "192.168.3.50" });
    vi.mocked(api.wirelessConnect).mockResolvedValue(connectedStatus);
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.type(await screen.findByLabelText(/código de 6 dígitos/i), "123456");
    await user.click(screen.getByRole("button", { name: /^emparejar$/i }));
    expect(await screen.findByText("Pixel 7")).toBeInTheDocument();
    expect(api.wirelessConnect).toHaveBeenCalledTimes(1);
  });

  it("conserva el puerto escrito cuando falla la conexión y permite reintentar", async () => {
    const user = userEvent.setup();
    localStorage.setItem("mlagit.wireless.pendingHost.p1", "192.168.3.50");
    vi.mocked(api.wirelessStatus).mockResolvedValue({ ...baseStatus, connectServices: [] });
    vi.mocked(api.wirelessConnect)
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce(connectedStatus);
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.type(await screen.findByLabelText("Puerto de conexión"), "41235");
    await user.click(screen.getByRole("button", { name: /^conectar$/i }));
    expect(await screen.findByText(/No se pudo conectar a 192.168.3.50:41235/)).toBeInTheDocument();
    expect(screen.getByLabelText("Puerto de conexión")).toHaveValue("41235");
    await user.click(screen.getByRole("button", { name: /^conectar$/i }));
    expect(await screen.findByText("Pixel 7")).toBeInTheDocument();
    expect(screen.queryByLabelText(/código de 6 dígitos/i)).not.toBeInTheDocument();
    expect(localStorage.getItem("mlagit.wireless.pendingHost.p1")).toBeNull();
  });

  it("mantiene la dirección al desaparecer el anuncio y recuerda el vínculo tras reabrir", async () => {
    const user = userEvent.setup();
    const empty = { ...baseStatus, pairingServices: [], connectServices: [] };
    vi.mocked(api.wirelessStatus).mockResolvedValueOnce(baseStatus).mockResolvedValue(empty);
    let finish!: (value: WirelessStatus) => void;
    vi.mocked(api.wirelessPair).mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
    const panel = renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.type(await screen.findByLabelText(/código de 6 dígitos/i), "012345");
    await user.click(screen.getByRole("button", { name: /^emparejar$/i }));
    await user.click(screen.getByRole("button", { name: /actualizar/i }));
    expect(await screen.findByLabelText(/IP:puerto de emparejamiento/i)).toHaveValue("192.168.3.50:37123");
    expect(screen.getByLabelText(/código de 6 dígitos/i)).toHaveValue("012345");
    expect(screen.queryByText(/copia aquí la IP/i)).not.toBeInTheDocument();
    finish({ ...empty, pendingHost: "192.168.3.50" });
    expect(await screen.findByLabelText("Puerto de conexión")).toBeInTheDocument();
    expect(screen.queryByLabelText(/código de 6 dígitos/i)).not.toBeInTheDocument();
    panel.unmount();
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    expect(await screen.findByText("Vinculado · 192.168.3.50")).toBeInTheDocument();
    expect(screen.queryByLabelText(/código de 6 dígitos/i)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /probar app en modo dev/i })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: /vincular otro móvil/i }));
    expect(screen.getByLabelText(/código de 6 dígitos/i)).toHaveValue("");
  });

  it("conserva el error de Gradle cuando termina el proceso de Live View", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValueOnce({
      ...connectedStatus,
      session: { running: false, mode: "failed", detail: "Gradle build failed" },
    }).mockResolvedValue(connectedStatus);
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Gradle build failed");
    await user.click(screen.getByRole("button", { name: /actualizar/i }));
    expect(screen.getByRole("alert")).toHaveTextContent("Gradle build failed");
  });

  it("muestra el motivo del fallo del servidor en el panel", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessRun).mockRejectedValue({
      code: "CONFIG", message: "El servidor terminó", details: "error: unknown option '--strictPort'",
    });
    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /mostrar qr web/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent("unknown option");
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

  it("al cerrar el diálogo la sesión sigue activa en segundo plano", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(connectedStatus);
    const running: WirelessStatus = {
      ...connectedStatus,
      session: {
        running: true,
        mode: "capacitor",
        device: "192.168.3.50:41235",
        url: "http://localhost:5173",
        logPath: "C:/demo/MlaGIT/logs/wireless.log",
        detail: "Live View abierto. Los cambios se actualizan desde Vite.",
      },
    };
    vi.mocked(api.wirelessRun).mockResolvedValue(running);

    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /probar app en modo dev/i }));
    expect(await screen.findByText(/puedes cerrar esta ventana/i)).toBeInTheDocument();
    expect(useWirelessStore.getState().sessions.p1?.session.running).toBe(true);

    const closeButtons = screen.getAllByRole("button", { name: /^cerrar$/i });
    await user.click(closeButtons[closeButtons.length - 1]!);
    expect(
      screen.queryByRole("dialog", { name: /conexión por wi-fi/i }),
    ).not.toBeInTheDocument();
    expect(api.wirelessStop).not.toHaveBeenCalled();
    expect(useWirelessStore.getState().sessions.p1?.session.running).toBe(true);
  });

  it("se abre automáticamente cuando se pulsa Abrir en la barra de Live View", async () => {
    vi.mocked(api.wirelessStatus).mockResolvedValue(connectedStatus);
    useWirelessStore.getState().requestOpen("p1");
    renderPanel("mobile");
    expect(
      await screen.findByRole("dialog", { name: /conexión por wi-fi/i }),
    ).toBeInTheDocument();
    expect(useWirelessStore.getState().openRequest).toBeNull();
  });

  it("muestra el QR de emparejamiento de Android al cambiar a Código QR", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessQrStart).mockResolvedValue({
      serviceName: "studio-abc1234567",
      qrPayload: "WIFI:T:ADB;S:studio-abc1234567;P:pass98765432;;",
    });
    vi.mocked(api.wirelessQrPoll).mockResolvedValue({
      state: "waiting",
      status: null,
      error: null,
    });

    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /qr de android/i }));

    expect(api.wirelessQrStart).toHaveBeenCalledTimes(1);
    expect(
      await screen.findByRole("img", {
        name: /código qr para emparejar depuración inalámbrica/i,
      }),
    ).toBeInTheDocument();
  });

  it("permite abrir una web con QR en red local sin móvil conectado por adb", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessRun).mockResolvedValue({
      ...baseStatus,
      session: {
        running: true,
        mode: "web-qr",
        device: null,
        url: "http://192.168.3.103:3000",
        lanUrl: "http://192.168.3.103:3000",
        logPath: "C:/demo/MlaGIT/logs/wireless.log",
        detail:
          "Escanea el QR o abre http://192.168.3.103:3000 desde un móvil en el mismo Wi-Fi.",
      },
    });

    renderPanel("web");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /mostrar qr web/i }));

    expect(api.wirelessRun).toHaveBeenCalledWith("p1", null);
    expect(
      await screen.findByRole("img", { name: /código qr para abrir la web en el móvil/i }),
    ).toBeInTheDocument();
    expect(screen.getByText("http://192.168.3.103:3000")).toBeInTheDocument();
  });

  it("en app móvil Capacitor también permite abrir vista previa con QR sin adb", async () => {
    const user = userEvent.setup();
    vi.mocked(api.wirelessStatus).mockResolvedValue(baseStatus);
    vi.mocked(api.wirelessRun).mockResolvedValue({
      ...baseStatus,
      session: {
        running: true,
        mode: "web-qr",
        device: null,
        url: "http://192.168.3.103:5173",
        lanUrl: "http://192.168.3.103:5173",
        logPath: "C:/demo/MlaGIT/logs/wireless.log",
        detail:
          "Escanea el QR o abre http://192.168.3.103:5173 desde un móvil en el mismo Wi-Fi.",
      },
    });

    renderPanel("mobile");
    await user.click(screen.getByRole("button", { name: /móvil por wi-fi/i }));
    await user.click(await screen.findByRole("button", { name: /mostrar qr web/i }));

    expect(api.wirelessRun).toHaveBeenCalledWith("p1", null);
    expect(
      await screen.findByRole("img", { name: /código qr para abrir la web en el móvil/i }),
    ).toBeInTheDocument();
  });
});
