import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const checkMock = vi.fn();
const relaunchMock = vi.fn();
const appVersionMock = vi.fn();

vi.mock("@tauri-apps/plugin-updater", () => ({
  check: (...args: unknown[]) => checkMock(...args),
}));

vi.mock("@tauri-apps/plugin-process", () => ({
  relaunch: (...args: unknown[]) => relaunchMock(...args),
}));

vi.mock("@/lib/api", () => ({
  api: {
    appVersion: () => appVersionMock(),
  },
}));

import { UpdaterSection } from "../UpdaterSection";
import { useAppUpdaterStore } from "../updater-store";

describe("App updater", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    appVersionMock.mockResolvedValue("0.1.0");
    useAppUpdaterStore.getState().reset();
  });

  afterEach(() => {
    useAppUpdaterStore.getState().reset();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("checks silently without exposing an error when no release exists yet", async () => {
    checkMock.mockRejectedValue(
      new Error("Could not fetch a valid release JSON from the remote (404)"),
    );

    await useAppUpdaterStore.getState().checkForUpdates({ silent: true });

    const state = useAppUpdaterStore.getState();
    expect(state.status).toBe("idle");
    expect(state.error).toBeNull();
  });

  it("shows a friendly message on manual check when no release exists yet", async () => {
    checkMock.mockRejectedValue(
      new Error("Could not fetch a valid release JSON from the remote (404)"),
    );

    render(<UpdaterSection />);
    fireEvent.click(
      screen.getByRole("button", { name: /Buscar actualizaciones/i }),
    );

    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        /Todavía no hay releases publicadas en GitHub/i,
      );
    });
  });

  it("reports up-to-date when check returns null", async () => {
    checkMock.mockResolvedValue(null);

    render(<UpdaterSection />);
    fireEvent.click(
      screen.getByRole("button", { name: /Buscar actualizaciones/i }),
    );

    await waitFor(() => {
      expect(screen.getByRole("status")).toHaveTextContent(
        /MlaGIT está actualizado/i,
      );
    });
  });

  it("downloads with progress and relaunches when an update is available", async () => {
    const closeMock = vi.fn().mockResolvedValue(undefined);
    const downloadAndInstallMock = vi.fn(async (onEvent) => {
      onEvent({ event: "Started", data: { contentLength: 100 } });
      onEvent({ event: "Progress", data: { chunkLength: 60 } });
      onEvent({ event: "Progress", data: { chunkLength: 40 } });
      onEvent({ event: "Finished" });
    });

    checkMock.mockResolvedValue({
      currentVersion: "0.1.0",
      version: "0.2.0",
      body: "Correcciones de estabilidad",
      date: "2026-12-19",
      downloadAndInstall: downloadAndInstallMock,
      close: closeMock,
    });
    relaunchMock.mockResolvedValue(undefined);

    render(<UpdaterSection />);
    fireEvent.click(
      screen.getByRole("button", { name: /Buscar actualizaciones/i }),
    );

    await waitFor(() => {
      expect(screen.getByText(/v0\.2\.0/)).toBeInTheDocument();
      expect(
        screen.getByText(/Correcciones de estabilidad/),
      ).toBeInTheDocument();
    });

    fireEvent.click(
      screen.getByRole("button", { name: /Actualizar y reiniciar/i }),
    );

    await waitFor(() => {
      expect(downloadAndInstallMock).toHaveBeenCalledTimes(1);
      expect(relaunchMock).toHaveBeenCalledTimes(1);
    });
    expect(closeMock).toHaveBeenCalledTimes(1);
    expect(useAppUpdaterStore.getState().progress).toBe(100);
  });
});
