/** 后端命令的类型化封装。字段名与 Rust 侧的 serde camelCase 输出一一对应。 */

import { invoke } from "@tauri-apps/api/core";

export type ErrorKind =
  | "configuration"
  | "invalidKey"
  | "permission"
  | "notSubscribed"
  | "rateLimited"
  | "network"
  | "server"
  | "protocol";

export interface AppError {
  kind: ErrorKind;
  message: string;
}

export interface UsageWindow {
  startsAt: string | null;
  resetsAt: string | null;
  limitMicroCents: number;
  usedMicroCents: number;
  usedFraction: number;
  usedPercent: number;
  displayPercent: number;
  limitUsd: number;
  usedUsd: number;
  remainingUsd: number;
}

export interface StatusResult {
  product: string;
  planName: string;
  paymentMethodKind: string | null;
  accessStartsAt: string | null;
  accessEndsAt: string | null;
  fetchedAt: string;
  source: string;
  fiveHour: UsageWindow;
  week: UsageWindow;
  month: UsageWindow;
}

export interface KeyInfo {
  hasStoredKey: boolean;
  source: string | null;
}

export interface AppSettings {
  windowLeft: number | null;
  windowTop: number | null;
  windowWidth: number | null;
  windowHeight: number | null;
  refreshSeconds: number;
  opacity: number;
  topmost: boolean;
  launchAtStartup: boolean;
}

export interface SettingsPayload {
  settings: AppSettings;
  hasStoredKey: boolean;
  startupEnabled: boolean;
}

export interface SettingsUpdate {
  refreshSeconds: number;
  opacity: number;
  topmost: boolean;
  launchAtStartup: boolean;
}

/** 把 invoke 抛出的对象收窄成 AppError。 */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "message" in error) {
    const candidate = error as { kind?: unknown; message: unknown };
    return {
      kind: (candidate.kind as ErrorKind | undefined) ?? "server",
      message: String(candidate.message),
    };
  }
  return { kind: "server", message: String(error) };
}

export const backend = {
  fetchStatus: () => invoke<StatusResult>("fetch_status"),
  verifyApiKey: (apiKey: string) => invoke<StatusResult>("verify_api_key", { apiKey }),
  detectKey: (ignoreStored: boolean) => invoke<KeyInfo>("detect_key", { ignoreStored }),
  saveApiKey: (apiKey: string) => invoke<boolean>("save_api_key", { apiKey }),
  clearApiKey: () => invoke<boolean>("clear_api_key"),
  loadSettings: () => invoke<SettingsPayload>("load_settings"),
  saveSettings: (update: SettingsUpdate) => invoke<AppSettings>("save_settings", { update }),
  persistWindowGeometry: () => invoke<void>("persist_window_geometry"),
  applyAlwaysOnTop: (enabled: boolean) => invoke<void>("apply_always_on_top", { enabled }),
  openSettingsWindow: () => invoke<void>("open_settings_window"),
  hideMainWindow: () => invoke<void>("hide_main_window"),
  showMainWindow: () => invoke<void>("show_main_window"),
  exitApp: () => invoke<void>("exit_app"),
};
