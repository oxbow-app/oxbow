import { platform } from '@tauri-apps/plugin-os';
import { Platform } from '@shared/platform/platform';

/**
 * The system the app runs on, as Tauri's os plugin reports it. Synchronous: the plugin hands the value to the
 * page before it loads. Only call it inside the Tauri window.
 */
export function osPlatform(): Platform {
  switch (platform()) {
    case 'macos':
      return 'macos';
    case 'windows':
      return 'windows';
    default:
      return 'linux';
  }
}
