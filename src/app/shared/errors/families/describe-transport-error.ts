import { ErrorDescription } from '@shared/errors/error-description';
import { TransportError } from '@core/ipc/errors/transport-error';
import { isDesktopApp } from '@core/ipc/is-desktop-app';

/**
 * The message for a `TransportError`. Outside the Tauri window (plain `ng serve`) it explains that the browser has
 * no backend.
 */
export function describeTransportError(error: TransportError): ErrorDescription {
  switch (error.kind) {
    case 'transport':
      if (!isDesktopApp()) {
        return {
          title:
            'Oxbow is open in a browser, where it can’t reach its backend. Run it with “npm run tauri dev”.',
          detail: null,
        };
      }
      return {
        title: 'Oxbow’s backend didn’t answer. Quit and reopen Oxbow, then try again.',
        detail: error.message,
      };
  }
}
