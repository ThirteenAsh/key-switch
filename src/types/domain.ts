export type KeyStatus = "valid" | "untested" | "invalid" | "unsupported" | "error" | "checking";
export type EnvironmentVariableScope = "windowsUser" | "systemdUser";

export type KeyCheckErrorCode =
  | "timeout"
  | "network"
  | "rateLimited"
  | "serverUnavailable"
  | "endpointInvalid"
  | "unexpectedStatus";

export type ProviderValidation =
  | { mode: "none" }
  | { mode: "openai-compatible"; baseUrl: string }
  | { mode: "bearer"; endpoint: string }
  | { mode: "api-key-header"; endpoint: string; headerName: string };

export interface ApiKeySummary {
  id: string;
  providerId: string;
  remark: string;
  maskedValue: string;
  status: KeyStatus;
  checkErrorCode?: KeyCheckErrorCode;
}

export interface ProviderSummary {
  id: string;
  name: string;
  abbreviation: string;
  tone: "blue" | "violet" | "orange" | "indigo" | "gray";
  logo?: string | null;
  kind: "builtin" | "custom";
  platformUrl?: string;
  environmentVariableName: string | null;
  environmentVariableScope: EnvironmentVariableScope | null;
  validation: ProviderValidation;
  validationSupported: boolean;
  keys: ApiKeySummary[];
}

export interface CustomProviderInput {
  name: string;
  platformUrl: string;
  logo?: string;
  validation: ProviderValidation;
  environmentVariableName?: string;
}

export interface UpdateProviderInput {
  id: string;
  name: string;
  platformUrl?: string;
  environmentVariableName?: string;
  validation: ProviderValidation;
  logoUpdate?: { action: "replace"; dataUrl: string } | { action: "remove" };
}

export interface BuiltinProviderOption {
  id: string;
  nameZh: string;
  nameEn: string;
  abbreviation: string;
  tone: ProviderSummary["tone"];
  logo: string;
  platformUrl: string;
}

export interface DashboardSummary {
  providerCount: number;
  keyCount: number;
  availableKeyCount: number;
}
