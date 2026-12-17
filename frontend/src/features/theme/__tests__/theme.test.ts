import { describe, expect, it } from "vitest";
import { getNextTheme, getThemeTogglePresentation, themeProviderProps } from "../theme";

describe("getNextTheme", () => {
  it("switches dark to light", () => expect(getNextTheme("dark")).toBe("light"));
  it("switches light to dark", () => expect(getNextTheme("light")).toBe("dark"));
  it("falls back to dark for an unresolved theme", () =>
    expect(getNextTheme(undefined)).toBe("dark"));
});

describe("getThemeTogglePresentation", () => {
  it.each([
    {
      theme: "dark",
      expected: {
        label: "ライトテーマに切り替え",
        icon: "sun",
        nextTheme: "light",
      },
    },
    {
      theme: "light",
      expected: {
        label: "ダークテーマに切り替え",
        icon: "moon",
        nextTheme: "dark",
      },
    },
    {
      theme: undefined,
      expected: {
        label: "ライトテーマに切り替え",
        icon: "sun",
        nextTheme: "light",
      },
    },
  ])("returns the presentation for $theme", ({ theme, expected }) => {
    expect(getThemeTogglePresentation(theme)).toEqual(expected);
  });
});

describe("themeProviderProps", () => {
  it("uses the application theme contract", () => {
    expect(themeProviderProps).toEqual({
      attribute: "class",
      defaultTheme: "dark",
      enableSystem: false,
      storageKey: "rust-chat-theme",
    });
  });
});
