import { InjectionToken } from '@angular/core';
import { detectPlatform } from '@shared/platform/detect-platform';
import { Platform } from '@shared/platform/platform';

/**
 * The platform this window follows, read once at startup: window buttons and the menu button outside macOS,
 * ⌘ or Ctrl in shortcuts and key handling. Tests provide it to render another platform.
 */
export const PLATFORM = new InjectionToken<Platform>('PLATFORM', {
  providedIn: 'root',
  factory: detectPlatform,
});
