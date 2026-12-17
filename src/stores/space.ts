import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { onScopeDispose, ref, shallowRef } from "vue";
import { LoadState, type SpaceStatus } from "../utils/loading";
import { FiniEventType, onFiniEvent } from "./device.store";

class SpaceCatalog {
  readonly entries = shallowRef<SpaceStatus[]>([]);
  readonly loading = ref(false);
  readonly error = ref<string | null>(null);
  private generation = 0;
  private stopped = false;
  private readonly call: typeof invoke;

  constructor(call: typeof invoke) { this.call = call; }

  async read() {
    if (this.stopped) return;
    const generation = ++this.generation;
    this.loading.value = true;
    this.error.value = null;
    try {
      const entries = await this.call<SpaceStatus[]>("space_status");
      if (!this.stopped && generation === this.generation) this.entries.value = entries;
    } catch (error) {
      if (!this.stopped && generation === this.generation) this.error.value = String(error);
    } finally {
      if (!this.stopped && generation === this.generation) this.loading.value = false;
    }
  }

  async start(spaceIds: string[]) {
    await this.read();
    if (this.stopped) return;
    if (this.error.value) throw new Error(this.error.value);
    const targets = this.entries.value.filter((space) =>
      (spaceIds.length === 0 || spaceIds.includes(space.id)) && space.state === LoadState.Failed);
    const results = await Promise.allSettled(targets.map((space) => this.call("space_start", { spaceId: space.id })));
    if (this.stopped) return;
    await this.read();
    const failure = results.find((result) => result.status === "rejected");
    if (failure?.status === "rejected") throw failure.reason;
  }

  stop() { this.stopped = true; this.generation++; }
}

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

export function spaceName(spaces: Pick<SpaceStatus, "id" | "name" | "state">[], spaceId: string): string {
  const space = spaces.find((space) => space.id === spaceId);
  return space?.name || `${spaceId} (${space?.state ?? LoadState.Unloaded})`;
}

export function spaceCss(spaceId: string): string {
  return SPACE_COLOR_CLASS[spaceId] ?? "";
}

export const useSpaceStore = defineStore("space", () => {
  const catalog = new SpaceCatalog(invoke);
  const status = catalog.entries;
  const statusLoading = catalog.loading;
  const statusError = catalog.error;
  void catalog.read();
  onScopeDispose(() => catalog.stop());
  function listStatus() { return catalog.read(); }
  function startSpaces(ids: string[]) { return catalog.start(ids); }
  function spaceReady(id: string) {
    return !statusLoading.value && !statusError.value && status.value.some((space) => space.id === id && space.state === LoadState.Ready);
  }
  let spacesRequested = false;
  const spaces = ref<Space[]>([]);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const selectedSpaceId = ref<string | null>(null);

  function selectSpace(id: string | null) {
    selectedSpaceId.value = id;
  }

  async function listSpaces() {
    spacesRequested = true;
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
      void catalog.read();
      if (spacesRequested) void listSpaces();
    }
  }).catch((e) => { error.value = String(e); });

  onScopeDispose(() => { void subscription.then((stop) => stop?.()); });
  return { spaces, loading, error, selectedSpaceId, selectSpace, listSpaces, createSpace, updateSpace, deleteSpace,
    status, statusLoading, statusError, listStatus, startSpaces, spaceReady };
});
