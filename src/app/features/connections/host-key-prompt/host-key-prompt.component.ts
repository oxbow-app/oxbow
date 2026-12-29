import { Component, computed, inject, input, linkedSignal, output, signal } from '@angular/core';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { UnknownHostKey } from '@connections/models/unknown-host-key';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/**
 * Shown when a connection's SSH server is not a known host: its fingerprint, to compare with what the server's
 * administrator reports, and a button that trusts the key (in Oxbow's own known hosts file) and then emits
 * `trusted`, for the parent to try again.
 */
@Component({
  selector: 'app-host-key-prompt',
  imports: [ButtonComponent, ErrorMessageComponent],
  templateUrl: './host-key-prompt.component.html',
  styleUrl: './host-key-prompt.component.css',
  host: { role: 'alert' },
})
export class HostKeyPromptComponent {
  private readonly store = inject(ConnectionsStoreService);

  readonly hostKey = input.required<UnknownHostKey>();
  /** The button's label: what happens after trusting ("Trust and Test", "Trust and Connect"). */
  readonly actionLabel = input.required<string>();
  readonly disabled = input(false);
  readonly trusted = output<void>();

  private readonly server = computed(() => {
    const { host, port } = this.hostKey();
    return port === 22 ? host : `${host}:${port}`;
  });
  private readonly trusting = signal(false);
  private readonly trustError = linkedSignal<UnknownHostKey, IpcError | null>({
    source: this.hostKey,
    computation: () => null,
  });
  private readonly trustErrorDescription = computed(() => {
    const error = this.trustError();
    return error === null ? null : describeIpcError(error);
  });

  private async trust(): Promise<void> {
    const { host, port, publicKey } = this.hostKey();
    this.trusting.set(true);
    try {
      await this.store.trustHostKey(host, port, publicKey);
      this.trusted.emit();
    } catch (error) {
      this.trustError.set(toIpcError(error));
    } finally {
      this.trusting.set(false);
    }
  }
}
