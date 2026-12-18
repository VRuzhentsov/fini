export const LoadState = {
  Unloaded: "unloaded",
  Loading: "loading",
  Ready: "ready",
  Failed: "failed",
} as const;
export type LoadState = (typeof LoadState)[keyof typeof LoadState];

export interface StartupRecovery {
  kind: string;
  title: string;
  message: string;
}

export interface StartupStatus {
  state: Exclude<LoadState, typeof LoadState.Unloaded>;
  error: string | null;
  recovery: StartupRecovery | null;
}

export interface SpaceStatus {
  id: string;
  name: string | null;
  state: LoadState;
  error: string | null;
}

export const ThemeMode = { Dark: "dark", Light: "light", System: "system" } as const;
export type ThemeMode = (typeof ThemeMode)[keyof typeof ThemeMode];
