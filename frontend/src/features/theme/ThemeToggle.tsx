import { Moon, Sun } from "lucide-react";
import { useTheme } from "next-themes";
import { Button } from "@/components/ui/button";
import { getThemeTogglePresentation } from "./theme";

export function ThemeToggle() {
  const { resolvedTheme, setTheme } = useTheme();
  const presentation = getThemeTogglePresentation(resolvedTheme);

  return (
    <Button
      type="button"
      variant="ghost"
      size="icon"
      aria-label={presentation.label}
      title={presentation.label}
      onClick={() => setTheme(presentation.nextTheme)}
    >
      {presentation.icon === "sun" ? <Sun aria-hidden="true" /> : <Moon aria-hidden="true" />}
    </Button>
  );
}
