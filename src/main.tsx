import React, { Suspense, lazy } from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";

// 창마다 필요한 코드만 불러온다 (오버레이는 빠른 첫 렌더가 중요 — 차트 라이브러리 제외)
const Overlay = lazy(() => import("./windows/overlay/Overlay").then((m) => ({ default: m.Overlay })));
const Dashboard = lazy(() => import("./windows/dashboard/Dashboard").then((m) => ({ default: m.Dashboard })));
const Settings = lazy(() => import("./windows/settings/Settings").then((m) => ({ default: m.Settings })));

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function boot() {
  let label: string;
  if (inTauri) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    label = getCurrentWindow().label;
  } else {
    // 브라우저 미리보기: ?window=overlay|dashboard|settings (개발 서버에서만 가짜 백엔드 사용)
    label = new URLSearchParams(location.search).get("window") ?? "dashboard";
    if (import.meta.env.DEV) {
      const { setupMockBackend } = await import("./dev/mockBackend");
      await setupMockBackend(label);
    }
  }
  if (label === "overlay") document.body.classList.add("overlay-window");
  const App = label === "overlay" ? Overlay : label === "settings" ? Settings : Dashboard;
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <Suspense fallback={null}>
        <App />
      </Suspense>
    </React.StrictMode>,
  );
}

boot();
