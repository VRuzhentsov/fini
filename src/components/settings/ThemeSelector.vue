<script lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ThemeMode } from "../../utils/loading";

class ThemeSettings {
  readonly mode = ref<ThemeMode>(ThemeMode.System);
  private generation = 0;
  private write = Promise.resolve();
  private readonly call: typeof invoke;
  constructor(call: typeof invoke) { this.call = call; }

  async get() {
    const generation = this.generation;
    try {
      await this.write;
      const mode = await this.call<string>("get_theme_mode");
      if (generation === this.generation && this.valid(mode)) this.mode.value = mode;
    } catch {
      // Keep System when the stored setting cannot be read.
    }
  }

  choose(mode: ThemeMode) {
    this.mode.value = mode;
    const generation = ++this.generation;
    this.write = this.write.then(async () => {
      if (generation !== this.generation) return;
      const saved = await this.call<string>("set_theme_mode", { mode });
      if (generation === this.generation && this.valid(saved)) this.mode.value = saved;
    }).catch(() => undefined);
  }

  private valid(mode: string): mode is ThemeMode {
    return mode === ThemeMode.System || mode === ThemeMode.Light || mode === ThemeMode.Dark;
  }
}

// The shared owner keeps the latest choice when the control is removed.
const settings = new ThemeSettings(invoke);
</script>

<script setup lang="ts">
import { onMounted } from "vue";
import SettingsListGroup from "./SettingsListGroup.vue";
import SettingsListItem from "./SettingsListItem.vue";

const themeMode = settings.mode;
const themeLabels: Record<ThemeMode, string> = {
  [ThemeMode.System]: "System",
  [ThemeMode.Light]: "Light",
  [ThemeMode.Dark]: "Dark",
};
onMounted(() => { void settings.get(); });
function chooseTheme(mode: ThemeMode) { settings.choose(mode); }
function themeOptionClass(mode: ThemeMode) {
  return themeMode.value === mode ? "active" : "";
}
</script>

<template>
  <section class="rounded-xl bg-base-200 p-3">
    <h2 class="mb-3 text-sm font-semibold uppercase tracking-wide opacity-70">Appearance</h2>
    <SettingsListGroup>
      <SettingsListItem>
        <template #start>
          <span class="font-medium">Theme</span>
        </template>
        <template #end>
          <div class="dropdown dropdown-end">
            <button tabindex="0" class="inline-flex items-center gap-1 text-sm opacity-70">
              <span>{{ themeLabels[themeMode] }}</span>
              <span class="text-xs">⌄</span>
            </button>
            <ul tabindex="0" class="dropdown-content menu rounded-box bg-base-100 z-10 mt-2 w-48 p-2 shadow">
              <li><button :class="themeOptionClass(ThemeMode.System)" @click="chooseTheme(ThemeMode.System)">System</button></li>
              <li><button :class="themeOptionClass(ThemeMode.Light)" @click="chooseTheme(ThemeMode.Light)">Light</button></li>
              <li><button :class="themeOptionClass(ThemeMode.Dark)" @click="chooseTheme(ThemeMode.Dark)">Dark</button></li>
            </ul>
          </div>
        </template>
      </SettingsListItem>
    </SettingsListGroup>
  </section>
</template>
