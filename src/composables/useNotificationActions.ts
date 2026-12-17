import { watch, type Ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { type Options, onAction, onNotificationReceived } from "@tauri-apps/plugin-notification";
import { useQuestStore } from "../stores/quest";
import { useToast } from "./useToast";

interface ActionPerformedPayload {
  actionId: string;
  inputValue?: string;
  notification: Options;
}
interface ForegroundFirePayload { questId: string; reminderId: string; body: string }
interface TapPayload { questId: string }

export function useNotificationActions(available: Readonly<Ref<boolean>>) {
  const toast = useToast();
  watch(available, (ready, _, onCleanup) => {
    if (!ready) return;
    const questStore = useQuestStore();
    let active = true;
    const cleanup: (() => void)[] = [];
    onCleanup(() => {
      active = false;
      for (const stop of cleanup) stop();
    });
    const register = async (subscription: Promise<() => void>) => {
      try {
        const stop = await subscription;
        if (active) cleanup.push(stop);
        else stop();
      } catch (error) {
        console.warn("[notification] event subscription failed", error);
      }
    };
    void register(onAction((raw) => {
      if (!active) return;
      const payload = raw as unknown as ActionPerformedPayload;
      const reminderId = payload.notification?.extra?.["reminder_id"] as string | undefined;
      if (reminderId) void invoke("notification_action", { actionId: payload.actionId, reminderId })
        .catch((error) => { if (active) toast.error(String(error)); });
    }).then((listener) => () => listener.unregister()));
    void register(onNotificationReceived((notification) => {
      if (!active) return;
      const reminderId = notification?.extra?.["reminder_id"] as string | undefined;
      if (reminderId) void invoke("notification_tap", { reminderId })
        .catch((error) => { if (active) toast.error(String(error)); });
    }).then((listener) => () => listener.unregister()));
    void register(listen<ForegroundFirePayload>("notification://foreground-fire", (event) => {
      if (!active) return;
      void questStore.setFocus(event.payload.questId, null)
        .catch((error) => { if (active) toast.error(String(error)); });
      toast.show(event.payload.body, "info", 2500);
    }));
    void register(listen<TapPayload>("notification://tap", (event) => {
      if (active) void questStore.setFocus(event.payload.questId, null)
        .catch((error) => { if (active) toast.error(String(error)); });
    }));
  }, { immediate: true });
}
