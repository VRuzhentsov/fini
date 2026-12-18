import { invoke } from "@tauri-apps/api/core";
import { defineStore } from "pinia";
import { onScopeDispose, ref, watch } from "vue";
import { FiniEventType, onFiniEvent, useDeviceStore } from "./device.store";

// The store of SpaceSyncService (ADR-0010 D16): the spaces each pair syncs,
// how far the sync is, and the requests to sync a space.

export interface SpaceSyncStatus {
  peer_device_id: string | null;
  mapped_space_ids: string[];
  last_synced_at?: string | null;
  last_synced_at_by_space?: Record<string, string | null>;
  end_of_sync_at_by_space?: Record<string, string | null>;
}

export interface SyncQueueSummary {
  peer_device_id: string;
  synced: boolean;
  last_synced_at: string | null;
  other_version: string | null;
}

export interface CustomSpaceDescriptor {
  space_id: string;
  name: string;
}

export interface IncomingSpaceMappingUpdate {
  from_device_id: string;
  mapped_space_ids: string[];
  custom_spaces: CustomSpaceDescriptor[];
  sent_at: string;
}

export interface PendingSpaceSyncRequest {
  peer_device_id: string;
  mapped_space_ids: string[];
  custom_spaces: CustomSpaceDescriptor[];
  sent_at: string;
}

export interface UnresolvedCustomSpace {
  space_id: string;
  name: string;
}

export interface SpaceMappingApplyResult {
  mapped_space_ids: string[];
  unresolved_custom_spaces: UnresolvedCustomSpace[];
}

export const useSpaceSyncStore = defineStore("space-sync", () => {
  const deviceStore = useDeviceStore();
  const mappedSpaceIdsByPeer = ref<Record<string, string[]>>({});
  const unresolvedCustomSpacesByPeer = ref<Record<string, UnresolvedCustomSpace[]>>({});
  const pendingSpaceSyncRequestsByPeer = ref<Record<string, PendingSpaceSyncRequest>>({});
  const syncStatusByPeer = ref<Record<string, SpaceSyncStatus | null>>({});
  const lastSyncedAtByPeer = ref<Record<string, string | null>>({});
  const lastSyncedAtByPeerSpace = ref<Record<string, Record<string, string | null>>>({});
  const syncingByPeer = ref<Record<string, boolean>>({});
  const syncQueueByPeer = ref<Record<string, SyncQueueSummary | null>>({});
  const lastAppliedSyncAt = ref<string | null>(null);

  function pairedDeviceIds(): string[] {
    return deviceStore.pairedDevices.map((device) => device.peer_device_id);
  }

  function getMappedSpaceIds(peerDeviceId: string): string[] {
    return mappedSpaceIdsByPeer.value[peerDeviceId] ?? [];
  }

  function getUnresolvedCustomSpaces(peerDeviceId: string): UnresolvedCustomSpace[] {
    return unresolvedCustomSpacesByPeer.value[peerDeviceId] ?? [];
  }

  function getPendingSpaceSyncRequest(peerDeviceId: string): PendingSpaceSyncRequest | null {
    return (
      Object.values(pendingSpaceSyncRequestsByPeer.value).find((request) => request.peer_device_id === peerDeviceId) ??
      null
    );
  }

  function listPendingSpaceSyncRequests(): PendingSpaceSyncRequest[] {
    return Object.values(pendingSpaceSyncRequestsByPeer.value).sort(
      (a, b) => b.sent_at.localeCompare(a.sent_at) || a.peer_device_id.localeCompare(b.peer_device_id),
    );
  }

  function getSpaceSyncStatus(peerDeviceId: string): SpaceSyncStatus | null {
    return syncStatusByPeer.value[peerDeviceId] ?? null;
  }

  function getLastSyncedAt(peerDeviceId: string): string | null {
    return lastSyncedAtByPeer.value[peerDeviceId] ?? null;
  }

  function getLastSyncedAtBySpace(peerDeviceId: string): Record<string, string | null> {
    const bySpace = lastSyncedAtByPeerSpace.value[peerDeviceId];
    if (bySpace) return bySpace;
    const fallback = lastSyncedAtByPeer.value[peerDeviceId];
    if (!fallback) return {};
    const mapped = mappedSpaceIdsByPeer.value[peerDeviceId] ?? [];
    return Object.fromEntries(mapped.map((spaceId) => [spaceId, fallback]));
  }

  function getLastSyncedAtForSpace(peerDeviceId: string, spaceId: string): string | null {
    return getLastSyncedAtBySpace(peerDeviceId)[spaceId] ?? null;
  }

  function isSyncingPeer(peerDeviceId: string): boolean {
    return syncingByPeer.value[peerDeviceId] ?? false;
  }

  function getSyncQueue(peerDeviceId: string): SyncQueueSummary | null {
    return syncQueueByPeer.value[peerDeviceId] ?? null;
  }

  async function loadMappedSpaces(peerDeviceId: string): Promise<string[]> {
    await takeSpaceMappingUpdates();
    try {
      const mapped = await invoke<string[]>("space_sync_list_mappings", { peerDeviceId });
      mappedSpaceIdsByPeer.value[peerDeviceId] = mapped;
      return mapped;
    } catch (error) {
      console.warn("[space-sync] failed to load mappings", error);
      mappedSpaceIdsByPeer.value[peerDeviceId] = [];
      return [];
    }
  }

  async function saveMappedSpaces(peerDeviceId: string, mappedSpaceIds: string[]): Promise<string[]> {
    const mapped = await invoke<string[]>("space_sync_update_mappings", { peerDeviceId, mappedSpaceIds });
    mappedSpaceIdsByPeer.value[peerDeviceId] = mapped;
    void refreshSpaceSyncStatus(peerDeviceId);
    return mapped;
  }

  async function setCustomSpaceMapping(
    peerDeviceId: string,
    remoteSpaceId: string,
    resolutionMode: "create_new" | "use_existing",
    existingSpaceId?: string,
    remoteSpaceName?: string,
  ) {
    const unresolvedBefore = unresolvedCustomSpacesByPeer.value[peerDeviceId] ?? [];
    const result = await invoke<SpaceMappingApplyResult>("space_sync_set_custom_space_mapping", {
      peerDeviceId,
      remoteSpaceId,
      remoteSpaceName,
      resolutionMode,
      existingSpaceId,
    });
    mappedSpaceIdsByPeer.value[peerDeviceId] = result.mapped_space_ids;
    const fallbackRemaining = unresolvedBefore.filter((space) => space.space_id !== remoteSpaceId);
    const unresolvedFromBackend = result.unresolved_custom_spaces.filter((space) => space.space_id !== remoteSpaceId);
    unresolvedCustomSpacesByPeer.value[peerDeviceId] =
      unresolvedFromBackend.length > 0 ? unresolvedFromBackend : fallbackRemaining;
    void refreshSpaceSyncStatus(peerDeviceId);
    return result;
  }

  async function acceptPendingSpaceSyncRequest(peerDeviceId: string, spaceId?: string): Promise<SpaceMappingApplyResult> {
    const pendingEntry = Object.entries(pendingSpaceSyncRequestsByPeer.value).find(
      ([, request]) => request.peer_device_id === peerDeviceId && (!spaceId || request.mapped_space_ids.includes(spaceId)),
    );
    const pendingRequest = pendingEntry?.[1];
    if (!pendingEntry || !pendingRequest) {
      throw new Error(`No pending space sync request for ${peerDeviceId}`);
    }
    delete pendingSpaceSyncRequestsByPeer.value[pendingEntry[0]];
    try {
      const result = await invoke<SpaceMappingApplyResult>("space_sync_accept_remote_mappings", {
        peerDeviceId,
        mappedSpaceIds: pendingRequest.mapped_space_ids,
        customSpaces: pendingRequest.custom_spaces,
      });
      mappedSpaceIdsByPeer.value[peerDeviceId] = result.mapped_space_ids;
      unresolvedCustomSpacesByPeer.value[peerDeviceId] = result.unresolved_custom_spaces;
      void refreshSpaceSyncStatus(peerDeviceId);
      return result;
    } catch (error) {
      pendingSpaceSyncRequestsByPeer.value[pendingEntry[0]] = pendingRequest;
      throw error;
    }
  }

  async function refreshSpaceSyncStatus(peerDeviceId: string): Promise<SpaceSyncStatus | null> {
    try {
      const status = await invoke<SpaceSyncStatus>("space_sync_status", { peerDeviceId });
      syncStatusByPeer.value[peerDeviceId] = status;
      if (status.last_synced_at_by_space) {
        lastSyncedAtByPeerSpace.value[peerDeviceId] = { ...status.last_synced_at_by_space };
      } else {
        delete lastSyncedAtByPeerSpace.value[peerDeviceId];
      }
      if (status.last_synced_at) {
        const current = lastSyncedAtByPeer.value[peerDeviceId];
        const currentTs = current ? Date.parse(current) : Number.NaN;
        const nextTs = Date.parse(status.last_synced_at);
        if (!current || Number.isNaN(currentTs) || (!Number.isNaN(nextTs) && nextTs >= currentTs)) {
          lastSyncedAtByPeer.value[peerDeviceId] = status.last_synced_at;
        }
      }
      return status;
    } catch (error) {
      console.warn("[space-sync] failed to load status", error);
      syncStatusByPeer.value[peerDeviceId] = null;
      return null;
    }
  }

  // The Device page reads this pair's sync status, with no list of entries.
  async function refreshSyncQueue(peerDeviceId: string): Promise<SyncQueueSummary | null> {
    try {
      const summary = await invoke<SyncQueueSummary>("space_sync_queue_summary", { peerDeviceId });
      syncQueueByPeer.value = { ...syncQueueByPeer.value, [peerDeviceId]: summary };
      return summary;
    } catch (error) {
      console.warn("[space-sync] failed to load the sync queue", error);
      return null;
    }
  }

  // One sync pass now. The backend's keeper runs sync by itself; this is
  // for a person's act, and for the first read after the app starts.
  async function compareSpaceSync() {
    const peerIds = pairedDeviceIds();
    for (const peerId of peerIds) syncingByPeer.value[peerId] = true;
    try {
      await invoke("space_sync_compare");
      for (const peerId of peerIds) void refreshSpaceSyncStatus(peerId);
    } catch (error) {
      console.warn("[space-sync] comparison failed", error);
    } finally {
      for (const peerId of peerIds) syncingByPeer.value[peerId] = false;
    }
  }

  // The requests to sync a space that a peer sent, once each.
  async function takeSpaceMappingUpdates() {
    try {
      const updates = await invoke<IncomingSpaceMappingUpdate[]>("space_sync_take_mapping_updates");
      for (const update of updates) {
        let currentMapped = mappedSpaceIdsByPeer.value[update.from_device_id] ?? [];
        const isEmptySnapshot = update.mapped_space_ids.length === 0 && update.custom_spaces.length === 0;
        let isAlreadyMapped = update.mapped_space_ids.every((spaceId) => currentMapped.includes(spaceId));
        if (isAlreadyMapped) {
          try {
            currentMapped = await invoke<string[]>("space_sync_list_mappings", { peerDeviceId: update.from_device_id });
            mappedSpaceIdsByPeer.value[update.from_device_id] = currentMapped;
            isAlreadyMapped = update.mapped_space_ids.every((spaceId) => currentMapped.includes(spaceId));
          } catch {
            // The store's copy stands until the next request.
          }
        }
        if (isEmptySnapshot) {
          delete pendingSpaceSyncRequestsByPeer.value[update.from_device_id];
          continue;
        }
        if (isAlreadyMapped) continue;
        const requestedSpaceId = update.mapped_space_ids[0];
        if (!requestedSpaceId) continue;
        pendingSpaceSyncRequestsByPeer.value[`${update.from_device_id}:${requestedSpaceId}`] = {
          peer_device_id: update.from_device_id,
          mapped_space_ids: [...update.mapped_space_ids],
          custom_spaces: [...update.custom_spaces],
          sent_at: update.sent_at,
        };
      }
    } catch (error) {
      console.warn("[space-sync] failed to take the mapping requests", error);
    }
  }

  // A pair was removed: forget what this store holds for it.
  function forgetPeer(peerDeviceId: string) {
    delete mappedSpaceIdsByPeer.value[peerDeviceId];
    delete unresolvedCustomSpacesByPeer.value[peerDeviceId];
    delete pendingSpaceSyncRequestsByPeer.value[peerDeviceId];
    delete syncStatusByPeer.value[peerDeviceId];
    delete lastSyncedAtByPeer.value[peerDeviceId];
    delete lastSyncedAtByPeerSpace.value[peerDeviceId];
    delete syncingByPeer.value[peerDeviceId];
  }

  let started = false;
  let startGeneration = 0;
  let subscription: ReturnType<typeof onFiniEvent> | null = null;
  let stopWatch: (() => void) | null = null;
  function stop() {
    started = false;
    startGeneration++;
    stopWatch?.();
    stopWatch = null;
    void subscription?.then((stop) => stop?.()).catch(() => undefined);
    subscription = null;
  }
  onScopeDispose(stop);

  // The backend tells this store when sync data changed (ADR-0010 D9); the
  // store reads it again then, with no polling.
  async function start() {
    if (started) return;
    started = true;
    const generation = ++startGeneration;
    subscription = onFiniEvent((event) => {
      if (!started || generation !== startGeneration) return;
      if (event.type === FiniEventType.SpaceDataChanged) {
        lastAppliedSyncAt.value = new Date().toISOString();
        for (const peerId of pairedDeviceIds()) void refreshSpaceSyncStatus(peerId);
      } else if (event.type === FiniEventType.SyncQueueChanged) {
        for (const peerId of pairedDeviceIds()) void refreshSpaceSyncStatus(peerId);
        // The queues that a Device page shows.
        for (const peerId of Object.keys(syncQueueByPeer.value)) void refreshSyncQueue(peerId);
      } else if (event.type === FiniEventType.SpaceMappingRequestsChanged) {
        void takeSpaceMappingUpdates();
      }
    });
    await subscription;
    if (!started || generation !== startGeneration) return;
    // A removed pair: forget what this store held for it. Watched on the
    // device store's list, not on PairedDevicesChanged: on that event the
    // device store reads the list again, so this store saw the old list and
    // kept an old custom-space request.
    stopWatch = watch(
      () => pairedDeviceIds(),
      (ids) => {
        const paired = new Set(ids);
        const known = new Set([
          ...Object.keys(syncStatusByPeer.value),
          ...Object.keys(unresolvedCustomSpacesByPeer.value),
          ...Object.keys(pendingSpaceSyncRequestsByPeer.value),
          ...Object.keys(mappedSpaceIdsByPeer.value),
        ]);
        for (const peerId of known) {
          if (!paired.has(peerId)) forgetPeer(peerId);
        }
      },
    );
    void takeSpaceMappingUpdates();
    // One pass at app start, for the first read of the sync status.
    void compareSpaceSync();
  }

  return {
    mappedSpaceIdsByPeer,
    unresolvedCustomSpacesByPeer,
    syncStatusByPeer,
    lastSyncedAtByPeer,
    lastSyncedAtByPeerSpace,
    syncingByPeer,
    lastAppliedSyncAt,
    start, stop,
    loadMappedSpaces,
    saveMappedSpaces,
    setCustomSpaceMapping,
    acceptPendingSpaceSyncRequest,
    getMappedSpaceIds,
    getUnresolvedCustomSpaces,
    getPendingSpaceSyncRequest,
    listPendingSpaceSyncRequests,
    refreshSpaceSyncStatus,
    getSpaceSyncStatus,
    getLastSyncedAt,
    getLastSyncedAtBySpace,
    getLastSyncedAtForSpace,
    getSyncQueue,
    refreshSyncQueue,
    isSyncingPeer,
    compareSpaceSync,
    takeSpaceMappingUpdates,
    forgetPeer,
  };
});
