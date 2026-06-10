// ---------------------------------------------------------------------------
// TypeScript types matching Rust structs from src-tauri/src/config/types.rs
// ---------------------------------------------------------------------------

/** A named performance profile with CPU/GPU/fan settings. */
export interface Profile {
  name: string;
  cpu_governor: string;
  cpu_epp: string;
  gpu_power_limit: number;
  fan_mode: string;
  cooler_boost: boolean;
}

/** A fan zone descriptor returned from hardware detection. */
export interface FanZone {
  name: string;
  index: number;
}

/** Capabilities detected at startup by the hardware abstraction layer. */
export interface HardwareCapabilities {
  has_cooler_boost: boolean;
  supported_governors: string[];
  fan_zones: FanZone[];
  gpu_present: boolean;
  gpu_power_limit_supported?: boolean;
}

/** Full application configuration matching Rust `AppConfig` struct. */
export interface AppConfig {
  default_profile: string;
  profiles: Profile[];
}

/** Current live system state (sensor snapshot). */
export interface SystemState {
  current_profile: string;
  cpu_governor: string;
  cpu_temp: number;
  gpu_temp: number;
  fan_speed_cpu: number;
  fan_speed_gpu: number;
  cooler_boost: boolean;
}

/** Valid fan modes for dropdown options. */
export const VALID_GOVERNORS = [
  "performance",
  "powersave",
  "schedutil",
  "ondemand",
  "conservative",
] as const;

/** Valid EPP values for dropdown options. */
export const VALID_EPP = [
  "performance",
  "balance_performance",
  "default",
  "balance_power",
  "power",
] as const;

/** Valid fan modes for dropdown options. */
export const VALID_FAN_MODES = ["auto", "silent", "basic", "advanced"] as const;
