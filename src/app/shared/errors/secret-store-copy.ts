import { Platform } from '@shared/platform/platform';

/**
 * How the system's credential store is named in copy: the Keychain on macOS, the Credential Manager on Windows,
 * the keyring (GNOME Keyring, KWallet) on Linux, with what to do when it fails.
 */
export function secretStoreCopy(platform: Platform): {
  readonly unavailable: string;
  readonly backend: string;
  readonly removedFrom: string;
} {
  switch (platform) {
    case 'macos':
      return {
        unavailable: 'The Keychain isn’t available. Unlock it in Keychain Access and try again.',
        backend: 'The Keychain couldn’t complete the request. Allow Oxbow to use it and try again.',
        removedFrom: 'your Keychain',
      };
    case 'windows':
      return {
        unavailable:
          'The Windows Credential Manager isn’t available. Sign in to Windows again and try again.',
        backend: 'The Windows Credential Manager couldn’t complete the request. Try again.',
        removedFrom: 'the Windows Credential Manager',
      };
    case 'linux':
      return {
        unavailable:
          'No keyring is available to keep passwords. Start GNOME Keyring or KWallet, unlock it or create it when asked, and try again.',
        backend: 'The keyring couldn’t complete the request. Unlock it and try again.',
        removedFrom: 'your keyring',
      };
  }
}
