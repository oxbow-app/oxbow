import { Platform } from '@shared/platform/platform';

const NAMES: Readonly<Record<Platform, string>> = {
  macos: 'macOS',
  windows: 'Windows',
  linux: 'Linux',
};

/** The system's name as users know it: macOS, Windows, Linux. */
export function platformName(platform: Platform): string {
  return NAMES[platform];
}
