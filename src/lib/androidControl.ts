import { invoke } from "@tauri-apps/api/core";

export interface RootStatus {
  available: boolean;
  granted: boolean;
  root_enabled: boolean;
  controls_enabled: boolean;
  su_path?: string | null;
  method: string;
  message: string;
}

export interface ShellResult {
  ok: boolean;
  exit_code: number;
  stdout: string;
  stderr: string;
  used_root: boolean;
}

export interface AndroidDeviceInfo {
  model: string;
  android_version: string;
  battery_percent?: number | null;
  battery_charging?: boolean | null;
  screen_size?: string | null;
  foreground_app?: string | null;
  root_available: boolean;
  root_enabled: boolean;
}

export const androidCheckRoot = () => invoke<RootStatus>("android_check_root");
export const androidRequestRoot = () => invoke<RootStatus>("android_request_root");
export const androidSetRootEnabled = (enabled: boolean) =>
  invoke<RootStatus>("android_set_root_enabled", { enabled });
export const androidSetControlsEnabled = (enabled: boolean) =>
  invoke<RootStatus>("android_set_controls_enabled", { enabled });
export const androidDeviceInfo = () => invoke<AndroidDeviceInfo>("android_device_info");
export const androidOpenUrl = (url: string) => invoke<ShellResult>("android_open_url", { url });
export const androidOpenApp = (target: string) =>
  invoke<ShellResult>("android_open_app", { target });
export const androidMedia = (action: string) => invoke<ShellResult>("android_media", { action });
export const androidScreenshot = () => invoke<ShellResult>("android_screenshot");
export const androidShell = (command: string, useRoot: boolean) =>
  invoke<ShellResult>("android_shell", { command, useRoot });
