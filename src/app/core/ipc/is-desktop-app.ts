import { isTauri } from '@tauri-apps/api/core';

/**
 * Whether Oxbow runs inside its Tauri window. False under a plain `ng serve` in a browser, where every IPC call
 * rejects with a `transport` error; screens use it to explain that instead of a generic failure.
 */
export function isDesktopApp(): boolean {
  return isTauri();
}
