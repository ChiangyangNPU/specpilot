import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { useUpdateStore } from "./update-store";

beforeEach(() => {
  invokeMock.mockReset();
  useUpdateStore.setState({ status: { status: "idle" } });
});

describe("update-store", () => {
  it("tracks status transitions and resets", () => {
    const s = useUpdateStore.getState();
    s.setStatus({ status: "checking" });
    expect(useUpdateStore.getState().status).toEqual({ status: "checking" });
    s.setStatus({ status: "available", version: "0.2.0" });
    expect(useUpdateStore.getState().status).toMatchObject({
      status: "available",
      version: "0.2.0",
    });
    s.reset();
    expect(useUpdateStore.getState().status).toEqual({ status: "idle" });
  });

  it("records an error status when the check command rejects", async () => {
    invokeMock.mockRejectedValueOnce({ code: "INTERNAL_ERROR", message: "check failed" });
    await useUpdateStore.getState().check();
    expect(useUpdateStore.getState().status).toEqual({
      status: "error",
      message: "check failed",
    });
  });

  it("invokes download and install commands", async () => {
    invokeMock.mockResolvedValue(undefined);
    await useUpdateStore.getState().download();
    await useUpdateStore.getState().install();
    expect(invokeMock.mock.calls.map((c) => c[0])).toEqual(["update_download", "update_install"]);
  });
});
