import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { ApiKeySummary, ProviderSummary, UpdateProviderInput } from "../types/domain";
import type { AppErrorPayload } from "../i18n/errors";

export interface AppInfo {
  version: string;
  dataDirectory: string;
  logDirectory: string;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  title: string;
  notes: string;
  releaseUrl: string;
  prerelease: boolean;
  publishedAt?: string;
  releaseTag: string;
  networkMode: UpdateNetworkMode;
  operationId: string;
}

export type UpdateNetworkMode = "auto" | "direct";

export type ClientLogLevel = "INFO" | "WARN" | "ERROR";

export interface ClientLogInput {
  level: ClientLogLevel;
  event: string;
  detail?: string;
}

export const SETTINGS_SCHEMA_VERSION = 1;

export interface AppSettings {
  schemaVersion: number;
  localePreference: string;
  themePreference: "system" | "light" | "dark";
}

export function isDesktopApp(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

export async function getAppInfo(): Promise<AppInfo | null> {
  if (!isDesktopApp()) return null;
  return desktopInvoke<AppInfo>("get_app_info");
}

function errorCodeForLog(error: unknown): string {
  if (typeof error === "object" && error !== null && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && /^[A-Z0-9_]{1,64}$/.test(code)) return code;
  }
  if (typeof error === "string") {
    try {
      return errorCodeForLog(JSON.parse(error));
    } catch {
      return "UNKNOWN";
    }
  }
  if (error instanceof Error && error.name) return error.name.replace(/[^A-Za-z0-9_]/g, "_").slice(0, 64);
  return "UNKNOWN";
}

export function writeClientLog(input: ClientLogInput): Promise<void> {
  if (!isDesktopApp()) return Promise.resolve();
  return invoke<void>("write_client_log", { input });
}

export async function setAppWindowTheme(theme: "light" | "dark" | null): Promise<void> {
  if (!isDesktopApp()) return;
  try {
    await getCurrentWindow().setTheme(theme);
  } catch (error) {
    void writeClientLog({
      level: "ERROR",
      event: "tauri_command_failed",
      detail: `command=set_window_theme code=${errorCodeForLog(error)}`,
    }).catch(() => undefined);
    throw error;
  }
}

function desktopInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isDesktopApp()) {
    return Promise.reject({ code: "DESKTOP_REQUIRED" } satisfies AppErrorPayload);
  }
  return invoke<T>(command, args).catch((error: unknown) => {
    if (command !== "write_client_log") {
      void writeClientLog({
        level: "ERROR",
        event: "tauri_command_failed",
        detail: `command=${command} code=${errorCodeForLog(error)}`,
      }).catch(() => undefined);
    }
    throw error;
  });
}
export const loadAppSettings = (legacyLocalePreference?: string) => desktopInvoke<AppSettings>(
  "load_app_settings",
  { legacyLocalePreference: legacyLocalePreference ?? null },
);
export const saveAppSettings = (settings: AppSettings) => desktopInvoke<AppSettings>("save_app_settings", { settings });
export const listProviders = () => desktopInvoke<ProviderSummary[]>("list_providers");
export const checkForAppUpdates = (networkMode: UpdateNetworkMode = "auto", operationId?: string) => desktopInvoke<UpdateInfo | null>("check_for_updates", { networkMode, operationId });
export const installAppUpdate = (releaseTag: string, networkMode: UpdateNetworkMode = "auto", operationId?: string) => desktopInvoke<void>("install_update", { releaseTag, networkMode, operationId });
export const openDataDirectory = () => desktopInvoke<void>("open_data_directory");
export const openLogDirectory = () => desktopInvoke<void>("open_log_directory");
export const githubRepositoryUrl = "https://github.com/ThirteenAsh/key-switch";
export const openGithubRepository = () => openUrl(githubRepositoryUrl);
export async function openUsageGuide(): Promise<void> {
  const url = "https://bytecraft.com.cn/articles/76";
  if (isDesktopApp()) {
    await openUrl(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}
export const clearLogs = () => desktopInvoke<void>("clear_logs");
export const createProvider = (input: Omit<ProviderSummary, "keys" | "validationSupported" | "environmentVariableName" | "environmentVariableSupported">
  & { environmentVariableName?: string }) => desktopInvoke<ProviderSummary>("create_provider", { input });
export const updateProvider = (input: UpdateProviderInput) => desktopInvoke<ProviderSummary>("update_provider", { input });
export const deleteProvider = (providerId: string) => desktopInvoke<void>("delete_provider", { providerId });
export const reorderProviders = (providerIds: string[]) => desktopInvoke<void>("reorder_providers", { providerIds });
export const createApiKey = (input: { providerId: string; remark: string; value: string }) => desktopInvoke<ApiKeySummary>("create_api_key", { input });
export const updateApiKey = (input: { id: string; remark: string; value: string }) => desktopInvoke<ApiKeySummary>("update_api_key", { input });
export const copyApiKey = (keyId: string) => desktopInvoke<void>("copy_api_key", { keyId });
export const setApiKeyEnvironmentVariable = (input: {
  providerId: string;
  keyId: string;
  variableName?: string;
  confirmedOverwriteName?: string;
}) => desktopInvoke<{ name: string; overwriteRequired: boolean }>("set_api_key_environment_variable", { ...input });
export const removeApiKeyEnvironmentVariable = (providerId: string, keyId: string, variableName: string) =>
  desktopInvoke<void>("remove_api_key_environment_variable", { providerId, keyId, variableName });
export const getProviderEnvironmentStatus = (providerId: string) => desktopInvoke<{
  hasValue: boolean;
  matchingKeyIds: string[];
}>("get_provider_environment_status", { providerId });
export const deleteApiKey = (keyId: string) => desktopInvoke<void>("delete_api_key", { keyId });
export const checkApiKey = (providerId: string, keyId: string) => desktopInvoke<ApiKeySummary>("check_api_key", { providerId, keyId });
export const checkProviderKeys = (providerId: string) => desktopInvoke<ApiKeySummary[]>("check_provider_keys", { providerId });
