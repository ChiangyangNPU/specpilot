import { describe, expect, it } from "vitest";
import { HOTKEY_TABLE, formatCombo, hotkeyOf, matchHotkey } from "./hotkeys";

describe("hotkeys registry", () => {
  it("covers the SRS 3.2 shortcut table", () => {
    const ids = HOTKEY_TABLE.map((h) => h.id);
    for (const id of ["send", "stop", "save", "closeTab", "quickOpen", "terminal", "settings", "help", "escape"]) {
      expect(ids).toContain(id);
    }
  });

  it("matches Mod+key on both platforms", () => {
    expect(matchHotkey({ key: "k", metaKey: true }, "Mod+K")).toBe(true);
    expect(matchHotkey({ key: "k", ctrlKey: true }, "Mod+K")).toBe(true);
    expect(matchHotkey({ key: "k" }, "Mod+K")).toBe(false);
  });

  it("distinguishes plain Escape and shifted keys", () => {
    expect(matchHotkey({ key: "Escape" }, "Escape")).toBe(true);
    expect(matchHotkey({ key: "Escape", metaKey: true }, "Escape")).toBe(false);
    expect(matchHotkey({ key: "K", metaKey: true, shiftKey: true }, "Mod+K")).toBe(false);
  });

  it("maps a keyboard event to a hotkey id", () => {
    expect(hotkeyOf({ key: "Enter", metaKey: true })).toBe("send");
    expect(hotkeyOf({ key: ".", ctrlKey: true })).toBe("stop");
    expect(hotkeyOf({ key: "x" })).toBeNull();
  });

  it("formats combos per platform", () => {
    expect(formatCombo("Mod+Shift+K", true)).toEqual(["⌘", "⇧", "K"]);
    expect(formatCombo("Mod+Enter", false)).toEqual(["Ctrl", "Enter"]);
    expect(hotkeyOf({ key: "/", metaKey: true })).toBe("help");
    expect(hotkeyOf({ key: "/", ctrlKey: true })).toBe("help");
  });
});
