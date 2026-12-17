import { defineConfig, loadEnv } from "vite";
import path from "node:path";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

function parsePort(value: string | undefined, source: string): number {
  const port = Number(value);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new Error(`${source} must be a valid port`);
  }
  return port;
}

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, __dirname, "");
  const backendEnv = loadEnv(mode, path.resolve(__dirname, "../backend"), "");
  const port = Number(env.VITE_PORT ?? 5173);
  const backendPort = parsePort(backendEnv.PORT ?? "3109", "backend/.env PORT");
  const backendTarget = `http://127.0.0.1:${backendPort}`;
  return {
    plugins: [react(), tailwindcss()],
    resolve: {
      alias: {
        "@": path.resolve(import.meta.dirname, "./src"),
      },
    },
    server: {
      port,
      strictPort: true,
      proxy: {
        "/api": backendTarget,
        "/health": backendTarget,
      },
    },
  };
});
