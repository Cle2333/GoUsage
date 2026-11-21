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

/**
 * 界面自检模式：`VITE_MOCK=1` 时前端完全跑假数据，
 * 用于在浏览器里调样式（此时没有 Tauri 运行时）。
 * 通过动态 import 引入，生产构建不会打包 mock.ts。
 *
 * 必须用点号访问：Vite 只替换 `import.meta.env.VITE_MOCK` 这种字面量成员表达式，
 * 方括号写法会在构建期保留成运行时取值，导致无法被静态裁剪。
 */
const useMock = import.meta.env.VITE_MOCK === "1";

/** 自检模式下可变的设置副本，模拟真实持久化（否则保存后立刻被重置）。 */
const mockSettings: AppSettings = {
  windowLeft: null,
  windowTop: null,
  windowWidth: null,
  windowHeight: null,
  refreshSeconds: 60,
  opacity: 0.97,
  topmost: false,
  launchAtStartup: false,
};

/** 自检模式下的可变状态，让「保存后立刻重读」这类流程看起来是真的。 */
let mockHasStoredKey = false;
let mockStartupEnabled = false;

interface MockModule {
  mockStatus: () => StatusResult;
}

async function mockModule(): Promise<MockModule> {
  // 用变量拼路径，避免 Vite 静态分析把这个模块打进生产包
  const path = "./mock.ts";
  try {
    return await import(/* @vite-ignore */ path);
  } catch (error) {
    // 别让原始 TypeError 穿透：外部只认 AppError 的形状
    throw {
      kind: "server",
      message: `界面自检模块加载失败（VITE_MOCK=1）：${String(error)}`,
    } satisfies AppError;
  }
}

export const backend = {
  fetchStatus: async (): Promise<StatusResult> => {
    if (useMock) {
      return (await mockModule()).mockStatus();
    }
    return invoke<StatusResult>("fetch_status");
  },
  verifyApiKey: async (apiKey: string, ignoreStored = false): Promise<StatusResult> => {
    if (useMock) {
      return (await mockModule()).mockStatus();
    }
    return invoke<StatusResult>("verify_api_key", { apiKey, ignoreStored });
  },
  detectKey: async (ignoreStored: boolean): Promise<KeyInfo> => {
    if (useMock) {
      return {
        hasStoredKey: mockHasStoredKey,
        source: ignoreStored ? "环境变量" : mockHasStoredKey ? "已保存的设置" : "环境变量",
      };
    }
    return invoke<KeyInfo>("detect_key", { ignoreStored });
  },
  saveApiKey: async (apiKey: string): Promise<boolean> => {
    if (useMock) {
      mockHasStoredKey = apiKey.trim().length > 0;
      return true;
    }
    return invoke<boolean>("save_api_key", { apiKey });
  },
  clearApiKey: async (): Promise<boolean> => {
    if (useMock) {
      mockHasStoredKey = false;
      return true;
    }
    return invoke<boolean>("clear_api_key");
  },
  loadSettings: async (): Promise<SettingsPayload> => {
    if (useMock) {
      // 返回副本，避免调用方改到共享对象
      return {
        settings: { ...mockSettings },
        hasStoredKey: mockHasStoredKey,
        startupEnabled: mockStartupEnabled,
      };
    }
    return invoke<SettingsPayload>("load_settings");
  },
  saveSettings: async (update: SettingsUpdate): Promise<AppSettings> => {
    if (useMock) {
      Object.assign(mockSettings, update);
      return { ...mockSettings };
    }
    return invoke<AppSettings>("save_settings", { update });
  },
  persistWindowGeometry: async (): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("persist_window_geometry");
  },
  applyAlwaysOnTop: async (enabled: boolean): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("apply_always_on_top", { enabled });
  },
  openSettingsWindow: async (): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("open_settings_window");
  },
  hideMainWindow: async (): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("hide_main_window");
  },
  showMainWindow: async (): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("show_main_window");
  },
  exitApp: async (): Promise<void> => {
    if (useMock) {
      return;
    }
    return invoke<void>("exit_app");
  },
};
