import { createApp, h, shallowRef, watch } from "vue";
import { createPinia } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import router from "./router";
import i18n from "./i18n";
import App from "./App.vue";
import { LoadState, ThemeMode, type StartupStatus } from "./utils/loading";
import "./style.css";

class StartupService {
  readonly status = shallowRef<StartupStatus>({ state: LoadState.Loading, error: null, recovery: null });
  private generation = 0;
  private stopped = false;
  private starting = false;
  private readonly call: typeof invoke;

  constructor(call: typeof invoke) {
    this.call = call;
  }

  async start(again = false) {
    if (this.stopped || this.starting) return;
    this.starting = again;
    const generation = ++this.generation;
    this.status.value = { state: LoadState.Loading, error: null, recovery: null };
    try {
      const status = await this.call<StartupStatus>(again ? "startup_start" : "startup_status");
      if (this.stopped || generation !== this.generation) return;
      this.status.value = status;
      if (again || status.state === LoadState.Loading) {
        const outcome = await this.call<StartupStatus>("startup_wait");
        if (this.stopped || generation !== this.generation) return;
        this.status.value = outcome;
      }
    } catch (error) {
      if (this.stopped || generation !== this.generation) return;
      this.status.value = { state: LoadState.Failed, error: String(error), recovery: null };
    } finally {
      if (generation === this.generation) this.starting = false;
    }
  }

  stop() {
    this.stopped = true;
    this.generation++;
  }
}

class ThemeService {
  private stopped = false;
  private generation = 0;
  private mode: ThemeMode = ThemeMode.System;
  private pending: ThemeMode | null = null;
  private syncing = false;
  private readonly cleanup: UnlistenFn[] = [];
  private readonly call: typeof invoke;
  private readonly events: typeof listen;
  private readonly media: MediaQueryList;
  private systemTheme: ThemeMode | null = null;

  constructor(call: typeof invoke, events: typeof listen, media: MediaQueryList) {
    this.call = call;
    this.events = events;
    this.media = media;
  }

  start() {
    this.apply(ThemeMode.System);
    this.media.addEventListener("change", this.receiveMedia);
    this.cleanup.push(() => this.media.removeEventListener("change", this.receiveMedia));
    void this.register(this.events<string>("theme://changed", ({ payload }) => this.receive(payload)));
    void this.register(this.events<string>("theme://system", ({ payload }) => {
      if (payload !== ThemeMode.Dark && payload !== ThemeMode.Light && payload !== ThemeMode.System) return;
      this.systemTheme = payload === ThemeMode.System ? null : payload;
      if (this.mode === ThemeMode.System) this.apply(ThemeMode.System);
    }));
  }

  readStored() {
    const generation = this.generation;
    void this.call<string>("get_theme_mode").then((hint) => {
      if (!this.stopped && generation === this.generation) this.receive(hint);
    }).catch(() => undefined);
  }

  private async register(subscription: Promise<UnlistenFn>) {
    try {
      const stop = await subscription;
      if (this.stopped) stop();
      else this.cleanup.push(stop);
    } catch {
      // Optional theme events do not stop startup.
    }
  }

  private receiveMedia = () => {
    this.systemTheme = null;
    if (this.mode === ThemeMode.System) this.apply(ThemeMode.System);
  };

  private receive(value: string | null) {
    if (value === ThemeMode.Dark || value === ThemeMode.Light || value === ThemeMode.System) {
      this.generation++;
      this.apply(value);
    }
  }

  private apply(mode: ThemeMode) {
    if (this.stopped) return;
    this.mode = mode;
    const theme = mode === ThemeMode.System ? (this.systemTheme ?? (this.media.matches ? ThemeMode.Dark : ThemeMode.Light)) : mode;
    document.documentElement.setAttribute("data-theme", theme);
    document.documentElement.style.colorScheme = theme;
    document.body.setAttribute("data-theme", theme);
    document.body.style.colorScheme = theme;
    this.pending = theme;
    void this.sync();
  }

  private async sync() {
    if (this.syncing) return;
    this.syncing = true;
    try {
      while (!this.stopped && this.pending !== null) {
        const theme = this.pending;
        this.pending = null;
        try {
          await this.call("sync_native_theme", { theme });
        } catch {
          // The DOM theme remains usable when native theme sync fails.
        }
      }
    } finally {
      this.syncing = false;
    }
  }

  stop() {
    this.stopped = true;
    this.generation++;
    this.pending = null;
    for (const stop of this.cleanup.splice(0)) stop();
  }
}

const startup = new StartupService(invoke);
const theme = new ThemeService(invoke, listen, window.matchMedia("(prefers-color-scheme: dark)"));
theme.start();
const stopThemeRead = watch(startup.status, (status) => {
  if (status.state === LoadState.Ready) theme.readStored();
});
const app = createApp({ render: () => h(App, { startup: startup.status.value, onStart: () => { void startup.start(true); } }) });
app.use(createPinia()).use(router).use(i18n).mount("#app");
void startup.start();
function stop() {
  stopThemeRead();
  startup.stop();
  theme.stop();
  app.unmount();
  window.removeEventListener("beforeunload", stop);
}
window.addEventListener("beforeunload", stop);
if (import.meta.hot) import.meta.hot.dispose(stop);
