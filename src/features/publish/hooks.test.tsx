import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "@/lib/api";

import { useLastVersion } from "./hooks";

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      publishLastVersion: vi.fn(),
    },
  };
});

function wrapper() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
  };
}

describe("useLastVersion", () => {
  beforeEach(() => {
    vi.mocked(api.publishLastVersion).mockReset();
  });

  it("reutiliza la última versión guardada al reiniciar sin volver a consultar", async () => {
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.2.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.2.3",
    });

    const first = renderHook(() => useLastVersion("p1"), {
      wrapper: wrapper(),
    });
    await waitFor(() =>
      expect(first.result.current.data?.version).toBe("v1.2.3"),
    );
    expect(api.publishLastVersion).toHaveBeenCalledTimes(1);
    first.unmount();

    // Nueva instancia de la app (QueryClient nuevo) con el mismo localStorage.
    const second = renderHook(() => useLastVersion("p1"), {
      wrapper: wrapper(),
    });
    expect(second.result.current.data?.version).toBe("v1.2.3");
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(api.publishLastVersion).toHaveBeenCalledTimes(1);
  });
});
