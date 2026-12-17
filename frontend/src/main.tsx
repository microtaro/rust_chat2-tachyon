import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./index.css";

// タブ・タスクバーでの PJ 識別用（VITE_PJ_NAME は bootstrap が .env に同期する）
const pjName = import.meta.env.VITE_PJ_NAME as string | undefined;
if (pjName) document.title = pjName;

const rootEl = document.getElementById("root");
if (!rootEl) throw new Error("#root not found");
createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
