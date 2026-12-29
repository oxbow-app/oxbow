import { osPlatform } from '@shared/platform/os-platform';
import { forcedPlatform } from '@shared/platform/forced-platform';
import { Platform } from '@shared/platform/platform';
import { isDesktopApp } from '@core/ipc/is-desktop-app';

/**
 * The platform the UI follows: the forced one in development, else the system Tauri reports. Outside the Tauri
 * window (a plain `ng serve`, the tests) it is macOS, Oxbow's first platform.
 */
export function detectPlatform(): Platform {
  const forced = forcedPlatform();
  if (forced !== null) {
    return forced;
  }
  return isDesktopApp() ? osPlatform() : 'macos';
}
