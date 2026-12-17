export type AppTheme = "light" | "dark";

export type ThemeTogglePresentation = {
  label: string;
  icon: "sun" | "moon";
  nextTheme: AppTheme;
};

export const themeProviderProps = {
  attribute: "class",
  defaultTheme: "dark",
  enableSystem: false,
  storageKey: "rust-chat-theme",
} as const;

export function getNextTheme(theme: string | undefined): AppTheme {
  if (theme === "dark") return "light";
  if (theme === "light") return "dark";
  return "dark";
}

export function getThemeTogglePresentation(
  resolvedTheme: string | undefined,
): ThemeTogglePresentation {
  const currentTheme = resolvedTheme ?? "dark";

  if (currentTheme === "dark") {
    return {
      label: "ライトテーマに切り替え",
      icon: "sun",
      nextTheme: getNextTheme(currentTheme),
    };
  }

  return {
    label: "ダークテーマに切り替え",
    icon: "moon",
    nextTheme: getNextTheme(currentTheme),
  };
}
