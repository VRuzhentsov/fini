import { createApp } from "vue";
import { createPinia } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import router from "./router";
import i18n from "./i18n";
import App from "./App.vue";
import "./style.css";

type ThemeMode = "dark" | "light" | "system";
type ThemeSource = "bootstrap" | "native" | "portal";
type StartupRecovery = {
  kind: string;
  title: string;
  message: string;
};

const themeSourceRank: Record<ThemeSource, number> = {
  bootstrap: 0,
  native: 1,
  portal: 2,
};

let currentThemeSource: ThemeSource = "bootstrap";

// Limit each wait while JavaScript timers can run. The native call can answer
// later. Four startup calls come before the mount; record their times separately.
const STARTUP_CALL_TIMEOUT_MS = 1500;

const timedOut = Symbol("timed-out");

// Gives the result of the call, or `timedOut` if the call does not answer in
// time. An error of the call goes to the caller, as before.
async function withTimeout<T>(name: string, call: Promise<T>): Promise<T | typeof timedOut> {
  const start = performance.now();
  console.info(`[startup] ${name}: wait started`);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<typeof timedOut>((resolve) => {
    timer = setTimeout(() => resolve(timedOut), STARTUP_CALL_TIMEOUT_MS);
  });

  try {
    const result = await Promise.race([call, timeout]);
    const waitMs = Math.round(performance.now() - start);
    if (result === timedOut) {
      console.warn(`[startup] ${name}: time limit reached after ${waitMs} ms; continue without it`);
    } else {
      console.info(`[startup] ${name}: answered after ${waitMs} ms`);
    }
    return result;
  } catch (error) {
    console.warn(`[startup] ${name}: failed after ${Math.round(performance.now() - start)} ms`);
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

function themeFromHint(hint: string): ThemeMode | null {
  return hint === "dark" || hint === "light" || hint === "system" ? hint : null;
}

function resolveTheme(theme: ThemeMode): "dark" | "light" {
  if (theme === "system") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }

  return theme;
}

async function applyTheme(theme: ThemeMode, source: ThemeSource) {
  if (themeSourceRank[source] < themeSourceRank[currentThemeSource]) {
    return;
  }

  currentThemeSource = source;

  const resolved = resolveTheme(theme);
  document.documentElement.setAttribute("data-theme", resolved);
  document.documentElement.style.colorScheme = resolved;
  document.body?.setAttribute("data-theme", resolved);
  if (document.body) {
    document.body.style.colorScheme = resolved;
  }

  try {
    await withTimeout("setTheme", getCurrentWindow().setTheme(resolved));
  } catch {
    // Keep the DOM theme even if the native window theme call is unavailable.
  }

  try {
    await withTimeout("sync_native_theme", invoke("sync_native_theme", { theme: resolved }));
  } catch {
    // Keep the DOM theme even if the native sync call is unavailable.
  }
}

async function bootstrap() {
  console.info("[startup] bootstrap started");
  let startupRecovery: StartupRecovery | null;
  let theme: ThemeMode = window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";

  try {
    const recoveryCall = invoke<StartupRecovery | null>("startup_recovery");
    const recovery = await withTimeout("startup_recovery", recoveryCall);
    startupRecovery = recovery === timedOut ? null : recovery;
    if (recovery === timedOut) {
      // The app mounts without the recovery screen. If the late answer gives
      // a recovery, the database did not open: load the page again, so that
      // the mount shows the recovery screen and the stores do not start.
      void recoveryCall.then(
        (late) => {
          if (late) {
            console.warn("[startup] startup_recovery gave a recovery after the mount; reload");
            window.location.reload();
          }
        },
        () => undefined,
      );
    }
  } catch {
    startupRecovery = null;
  }

  try {
    const hintCall = invoke<string>("theme_hint");
    const hint = await withTimeout("theme_hint", hintCall);
    if (hint === timedOut) {
      // Apply a late hint when it comes. applyTheme ignores it if a native or
      // portal theme came first.
      void hintCall.then(
        (late) => {
          const lateTheme = themeFromHint(late);
          if (lateTheme) {
            void applyTheme(lateTheme, "bootstrap");
          }
        },
        () => undefined,
      );
    } else {
      theme = themeFromHint(hint) ?? theme;
    }
  } catch {
    // Keep the webview media query when the backend hint is unavailable.
  }

  await applyTheme(theme, "bootstrap");

  console.info("[startup] mount started");
  createApp(App, { startupRecovery }).use(createPinia()).use(router).use(i18n).mount("#app");
  console.info("[startup] mount completed");

  try {
    await getCurrentWindow().onThemeChanged(({ payload }) => {
      if (payload === "dark" || payload === "light") {
        void applyTheme(payload, "native");
      }
    });
  } catch {
    // Keep the initial theme if the native theme listener is unavailable.
  }

  const unlistenTheme = await listen<string>("theme://changed", (event) => {
    if (event.payload === "dark" || event.payload === "light" || event.payload === "system") {
      void applyTheme(event.payload, "portal");
    }
  });

  window.addEventListener("beforeunload", () => {
    unlistenTheme();
  });
}

void bootstrap();
