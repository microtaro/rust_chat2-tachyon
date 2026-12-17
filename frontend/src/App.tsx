import { Toaster } from "@/components/ui/sonner";
import { ChatPage } from "@/features/chat/ChatPage";
import { themeProviderProps } from "@/features/theme/theme";
import { ThemeProvider } from "next-themes";

export default function App() {
  return (
    <ThemeProvider {...themeProviderProps}>
      <ChatPage />
      <Toaster position="bottom-right" />
    </ThemeProvider>
  );
}
