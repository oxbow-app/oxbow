import { Platform } from '@shared/platform/platform';

/** The system's file manager, for "Show in …" buttons. */
export function fileManagerName(platform: Platform): string {
  switch (platform) {
    case 'macos':
      return 'Finder';
    case 'windows':
      return 'File Explorer';
    case 'linux':
      return 'Files';
  }
}
