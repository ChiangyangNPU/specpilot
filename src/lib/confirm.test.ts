import { describe, expect, it, vi, afterEach } from "vitest";
import { confirmDanger } from "./confirm";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("confirmDanger", () => {
  it("returns true when user confirms", () => {
    const spy = vi.spyOn(window, "confirm").mockReturnValue(true);
    expect(confirmDanger("sure?")).toBe(true);
    expect(spy).toHaveBeenCalledWith("sure?");
  });

  it("returns false when user cancels", () => {
    vi.spyOn(window, "confirm").mockReturnValue(false);
    expect(confirmDanger("sure?")).toBe(false);
  });
});
