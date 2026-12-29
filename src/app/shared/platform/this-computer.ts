import { Platform } from '@shared/platform/platform';

/** How copy names the user's own machine: "this Mac" on macOS, "this computer" on Windows and Linux. */
export function thisComputer(platform: Platform): string {
  return platform === 'macos' ? 'this Mac' : 'this computer';
}
