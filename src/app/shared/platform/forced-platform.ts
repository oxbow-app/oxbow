import { isDevMode } from '@angular/core';
import { Platform } from '@shared/platform/platform';

const PLATFORMS: readonly string[] = ['macos', 'windows', 'linux'] satisfies Platform[];

/**
 * The development override, "forced Windows mode": under `ng serve`, `?platform=windows` (or `linux`, `macos`)
 * in the address makes the UI behave as on that system, so the Windows window chrome and shortcuts can be
 * checked in Chrome, which renders like WebView2. `null` in production builds or without the parameter.
 */
export function forcedPlatform(): Platform | null {
  if (!isDevMode()) {
    return null;
  }
  const value = new URLSearchParams(location.search).get('platform');
  return value !== null && PLATFORMS.includes(value) ? (value as Platform) : null;
}
