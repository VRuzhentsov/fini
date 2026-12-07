import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { ref } from "vue";
import { FiniEventType, onFiniEvent } from "./device.store";

export interface Space {
  id: string;
  name: string;
  item_order: number;
  created_at: string;
}

export const SPACE_COLOR_CLASS: Record<string, string> = {
  "1": "space-color-personal",
  "2": "space-color-family",
  "3": "space-color-work",
};

export const BUILTIN_SPACE_IDS = ["1", "2", "3"] as const;

export function isBuiltinSpace(id: string): boolean {
  return (BUILTIN_SPACE_IDS as readonly string[]).includes(id);
}

export function spaceName(spaces: Space[], spaceId: string): string {
  return spaces.find((s) => s.id === spaceId)?.name ?? "";
}

export function spaceCss(spaceId: string): string {
  return SPACE_COLOR_CLASS[spaceId] ?? "";
}

export const useSpaceStore = defineStore("space", () => {
  const spaces = ref<Space[]>([]);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const selectedSpaceId = ref<string | null>(null);

  function selectSpace(id: string | null) {
    selectedSpaceId.value = id;
  }

  async function listSpaces() {
    await subscription;
    loading.value = true;
    error.value = null;
    try {
      spaces.value = await invoke<Space[]>("space_list");
    } catch (e) {
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  }

  async function createSpace(name: string) {
    const item_order = spaces.value.length;
    const space = await invoke<Space>("space_create", {
      input: { name, item_order },
    });
    const index = spaces.value.findIndex((s) => s.id === space.id);
    if (index === -1) {
      spaces.value.push(space);
    } else {
      spaces.value[index] = space;
    }
    return space;
  }

  async function updateSpace(id: string, patch: { name?: string; item_order?: number }) {
    const space = await invoke<Space>("space_update", { id, input: patch });
    const idx = spaces.value.findIndex((s) => s.id === id);
    if (idx !== -1) spaces.value[idx] = space;
    return space;
  }

  async function deleteSpace(id: string) {
    await invoke("space_delete", { id });
    spaces.value = spaces.value.filter((s) => s.id !== id);
  }

  const subscription = onFiniEvent((event) => {
    if (event.type === FiniEventType.SpaceDataChanged || event.type === FiniEventType.SpaceUpdated) {
      void listSpaces();
    }
  }).catch((e) => { error.value = String(e); });

  return { spaces, loading, error, selectedSpaceId, selectSpace, listSpaces, createSpace, updateSpace, deleteSpace };
});
