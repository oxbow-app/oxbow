import {
  Component,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  untracked,
} from '@angular/core';
import { FieldTree, FormField, form, submit } from '@angular/forms/signals';
import { LucideCircleCheck, LucideEye, LucideEyeOff } from '@lucide/angular';
import { ConnectionDraftsService } from '@connections/draft/connection-drafts.service';
import { connectionSchema } from '@connections/form-options/connection-schema';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { DEFAULT_PORTS } from '@connections/draft/default-ports';
import { ENGINE_SEGMENTS } from '@connections/form-options/engine-segments';
import { failedFieldFor } from '@connections/form-options/failed-field-for';
import { HostKeyPromptComponent } from '@connections/host-key-prompt/host-key-prompt.component';
import { isVerifyMode } from '@connections/draft/is-verify-mode';
import { NEW_CONNECTION_ID } from '@connections/new-connection-id';
import { ConnectionCheck } from '@connections/models/connection-check';
import { ConnectionDraft } from '@connections/models/connection-draft';
import { ConnectionFailure } from '@connections/models/connection-failure';
import { UnknownHostKey } from '@connections/models/unknown-host-key';
import { CERTIFICATE_FILTERS } from '@connections/form-options/certificate-filters';
import { PRIVATE_KEY_FILTERS } from '@connections/form-options/private-key-filters';
import { SSH_AUTH_SEGMENTS } from '@connections/form-options/ssh-auth-segments';
import { TLS_OPTIONS } from '@connections/form-options/tls-options';
import { disclosureState } from '@connections/form-options/disclosure-state';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { FileFilter } from '@core/ipc/app/file-filter';
import { toConnectionConfig } from '@connections/draft/to-connection-config';
import { parseConnectionUrl } from '@connections/draft/parse-connection-url';
import { toConnectionUrl } from '@connections/draft/to-connection-url';
import { toDraft } from '@connections/draft/to-draft';
import { keptPassword } from '@connections/draft/kept-password';
import { urlConnectionName } from '@connections/draft/url-connection-name';
import { ErrorDescription } from '@shared/errors/error-description';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConnectionConfig, SshAuth } from '@connections/ipc/connection-config';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { ButtonComponent } from '@shared/button/button.component';
import { DisclosureButtonComponent } from '@shared/disclosure-button/disclosure-button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { secretStoreCopy } from '@shared/errors/secret-store-copy';
import { PLATFORM } from '@shared/platform/platform.token';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { DATABASE_FILE_FILTERS } from '@connections/form-options/database-file-filters';
import { ConnectionsIpcService } from '@connections/ipc/connections-ipc.service';

/** Saved secrets of the edited connection, as the form fills them in; undefined while loading or unreadable. */
type SavedSecrets = { password: string | null | undefined; sshSecret: string | null | undefined };

/** A field of the form, as far as the folded parts care: whether it stops Test or Save. */
type CheckedField = FieldTree<string> | FieldTree<number | null>;

/** The draft fields that hold a file path picked with the open panel. */
type PathField = 'caFile' | 'clientCertFile' | 'clientKeyFile' | 'sshKeyFile';

/**
 * The form pane of the connections split view: it adds or edits a saved connection. The saved password and the
 * saved SSH password or key passphrase are read from the Keychain into their fields (hidden until revealed), so each field always holds what will be used: Test connects with it, Save stores it (empty means
 * none), and Connect saves first and then asks the parent to connect. If a saved secret cannot be read, an empty
 * field keeps it. With the SSH tunnel on, Test goes through the tunnel; an SSH server Oxbow does not know yet
 * shows its fingerprint and a "Trust and Test" button. Changing `connection` resumes that connection's unsaved
 * draft (`ConnectionDraftsService`) or starts a fresh form.
 */
@Component({
  selector: 'app-connection-form',
  imports: [
    ButtonComponent,
    TextFieldComponent,
    PopupButtonComponent,
    SegmentedControlComponent,
    SwitchComponent,
    DisclosureButtonComponent,
    FieldErrorComponent,
    ErrorMessageComponent,
    HostKeyPromptComponent,
    FormField,
    IconButtonComponent,
    LucideCircleCheck,
    LucideEye,
    LucideEyeOff,
  ],
  templateUrl: './connection-form.component.html',
  styleUrl: './connection-form.component.css',
})
export class ConnectionFormComponent {
  private readonly store = inject(ConnectionsStoreService);
  private readonly dialogs = inject(DialogIpcService);
  private readonly connectionsIpc = inject(ConnectionsIpcService);
  private readonly drafts = inject(ConnectionDraftsService);
  /** The key file hint names the macOS open panel's shortcut for hidden folders. */
  private readonly isMac = inject(PLATFORM) === 'macos';
  private readonly storedIn = `Stored in ${secretStoreCopy(inject(PLATFORM)).removedFrom}`;

  /** The connection to edit, or null for a new one. */
  readonly connection = input<ConnectionConfig | null>(null);
  /** Whether a connection is being opened (from this pane or the list); Connect waits for it. */
  readonly connecting = input(false);
  readonly saved = output<ConnectionConfig>();
  /** Fires after Connect saved the form; the parent opens the session. */
  readonly connectRequested = output<ConnectionConfig>();

  /** Whether the password field shows its text, to check what will be sent before Test or Save. */
  private readonly passwordShown = signal(false);
  /** The same for the SSH password or passphrase field. */
  private readonly sshSecretShown = signal(false);

  /** What is being typed in the URL field, until it is applied; null while the field follows the form. */
  private readonly urlEdit = linkedSignal<ConnectionConfig | null, string | null>({
    source: this.connection,
    computation: () => null,
  });
  private readonly urlError = linkedSignal<ConnectionConfig | null, ErrorDescription | null>({
    source: this.connection,
    computation: () => null,
  });
  /** The form as a URL, or what is being typed in its place. Outside the draft, and never with the password. */
  private readonly url = computed(() => this.urlEdit() ?? toConnectionUrl(this.draft()));

  private readonly engines = ENGINE_SEGMENTS;
  /** Whether the draft's database is a file: the form then asks for its path and no server fields. */
  private readonly fileBased = computed(() => ENGINE_TRAITS[this.draft().engine].fileBased);
  private readonly tlsOptions = TLS_OPTIONS;
  private readonly certificateFilters = CERTIFICATE_FILTERS;
  private readonly privateKeyFilters = PRIVATE_KEY_FILTERS;
  /** SSH keys have no extension, so their panel shows every file. */
  private readonly anyFile: readonly FileFilter[] = [];
  private readonly sshAuthSegments = SSH_AUTH_SEGMENTS;

  /** The edited connection's saved password; undefined while it loads or when it could not be read. */
  private readonly savedPassword = resource({
    params: () => this.connection()?.id,
    loader: ({ params: id }) => this.store.password(id),
  });

  /**
   * The edited connection's saved SSH secret, read only when the tunnel has one (one Keychain prompt fewer for
   * every other connection); undefined while it loads or when it could not be read.
   */
  private readonly savedSshSecret = resource({
    params: () => {
      const connection = this.connection();
      return connection?.ssh?.secretRef ? connection.id : undefined;
    },
    loader: ({ params: id }) => this.store.sshSecret(id),
  });

  /** The key of this form's draft in `ConnectionDraftsService`: the connection's id, or the unsaved new one's. */
  private readonly draftKey = computed(() => this.connection()?.id ?? NEW_CONNECTION_ID);

  private readonly savedSecrets = computed<SavedSecrets>(() => ({
    password: this.savedPassword.hasValue() ? this.savedPassword.value() : undefined,
    sshSecret: this.savedSshSecret.hasValue() ? this.savedSshSecret.value() : undefined,
  }));

  /**
   * The form model: the unsaved draft left for this connection, or a fresh one from the saved connection. The
   * saved secrets fill their fields when they arrive, unless something was typed there.
   */
  private readonly draft = linkedSignal<
    { connection: ConnectionConfig | null; secrets: SavedSecrets },
    ConnectionDraft
  >({
    source: () => ({ connection: this.connection(), secrets: this.savedSecrets() }),
    computation: ({ connection, secrets }, previous) => {
      if (previous !== undefined && previous.source.connection === connection) {
        const draft = previous.value;
        // Only an arriving secret replaces the draft: a new object would count as an edit and clear the
        // last test result.
        const fillsPassword = draft.password === '' && !!secrets.password;
        const fillsSshSecret = draft.sshSecret === '' && !!secrets.sshSecret;
        if (!fillsPassword && !fillsSshSecret) {
          return draft;
        }
        return {
          ...draft,
          password: draft.password === '' ? (secrets.password ?? '') : draft.password,
          sshSecret: draft.sshSecret === '' ? (secrets.sshSecret ?? '') : draft.sshSecret,
        };
      }
      // Untracked: the drafts change on every keystroke, and only another connection should reset the form.
      return (
        untracked(() => this.drafts.get(connection?.id ?? NEW_CONNECTION_ID)) ?? {
          ...toDraft(connection),
          password: secrets.password ?? '',
          sshSecret: secrets.sshSecret ?? '',
        }
      );
    },
  });
  private readonly form = form(this.draft, connectionSchema);

  /**
   * What this form last saved, until `connection` changes: a new connection is only handed back as `connection`
   * once the list reloads with it, and until then its saved values are not edits.
   */
  private readonly lastSaved = linkedSignal<ConnectionConfig | null, ConnectionDraft | null>({
    source: this.connection,
    computation: () => null,
  });

  /** Whether the form differs from the saved connection (or from an empty one): a draft worth keeping. */
  private readonly dirty = computed(() => {
    const secrets = this.savedSecrets();
    const saved = this.lastSaved() ?? {
      ...toDraft(this.connection()),
      password: secrets.password ?? '',
      sshSecret: secrets.sshSecret ?? '',
    };
    return JSON.stringify(this.draft()) !== JSON.stringify(saved);
  });

  constructor() {
    // Keeps the edits when the user moves to another connection; dropping back to the saved values drops them.
    // The writes are untracked: `set` and `delete` read the drafts, and depending on them would run this again
    // after every write, which puts back the draft of a connection that was just deleted.
    effect(() => {
      const key = this.draftKey();
      const draft = this.draft();
      const dirty = this.dirty();
      untracked(() => (dirty ? this.drafts.set(key, draft) : this.drafts.delete(key)));
    });
  }

  /** Any edit clears the last test result and save error. */
  private readonly check = linkedSignal<ConnectionDraft, ConnectionCheck>({
    source: this.draft,
    computation: () => ({ status: 'idle' }),
  });
  private readonly saveError = linkedSignal<ConnectionDraft, IpcError | null>({
    source: this.draft,
    computation: () => null,
  });

  private readonly id = computed(() => this.connection()?.id ?? crypto.randomUUID());
  private readonly editing = computed(() => this.connection() !== null);
  private readonly heading = computed(() =>
    this.editing() ? 'Edit Connection' : 'New Connection',
  );
  /** Whether the field shows the saved password: always for a new connection, once read for a saved one. */
  private readonly passwordKnown = computed(() => !this.editing() || this.savedPassword.hasValue());
  /** None while the saved password is read, so the field does not show a hint just before its dots. */
  private readonly passwordPlaceholder = computed(() => {
    if (this.savedPassword.isLoading()) {
      return '';
    }
    return this.passwordKnown() ? this.storedIn : 'Leave empty to keep the saved password';
  });
  /** Whether the SSH secret field shows the saved one: there is none to read, or it was read. */
  private readonly sshSecretKnown = computed(
    () => !this.connection()?.ssh?.secretRef || this.savedSshSecret.hasValue(),
  );
  private readonly sshSecretLabel = computed(() =>
    this.draft().sshAuth === 'password' ? 'SSH Password' : 'Passphrase',
  );
  private readonly sshSecretPlaceholder = computed(() => {
    const passphrase = this.draft().sshAuth === 'privateKey';
    if (this.sshSecretKnown()) {
      return passphrase ? `Only if the key has one · ${this.storedIn}` : this.storedIn;
    }
    return passphrase
      ? 'Leave empty to keep the saved passphrase'
      : 'Leave empty to keep the saved password';
  });
  private readonly showCaFile = computed(() => isVerifyMode(this.draft().tls));
  /** A client certificate is presented in every mode that uses TLS, so only server connections ask for one. */
  private readonly showClientCertificate = computed(
    () => !this.fileBased() && this.draft().tls !== 'disable',
  );
  private readonly caFilePlaceholder = computed(() =>
    this.draft().tls === 'verifyFull' ? 'Optional · /path/to/ca.pem' : '/path/to/ca.pem',
  );
  private readonly tlsHint = computed(
    () => this.tlsOptions.find((option) => option.mode === this.draft().tls)?.hint ?? '',
  );
  private readonly failedError = computed<IpcError | null>(() => {
    const check = this.check();
    return check.status === 'failed' ? check.error : this.saveError();
  });
  private readonly failure = computed<ConnectionFailure | null>(() => {
    const error = this.failedError();
    if (error === null) {
      return null;
    }
    return { field: failedFieldFor(error), description: describeIpcError(error) };
  });
  /** The SSH server Oxbow does not know yet, when that is why the test failed. */
  private readonly unknownHostKey = computed<UnknownHostKey | null>(() => {
    const error = this.failedError();
    return error?.kind === 'sshUnknownHostKey' ? error : null;
  });

  /** Whether the TLS settings differ from a new connection's: another mode, or a file. */
  private readonly tlsSet = computed(() => {
    const draft = this.draft();
    return (
      draft.tls !== 'prefer' ||
      draft.caFile !== '' ||
      draft.clientCertFile !== '' ||
      draft.clientKeyFile !== ''
    );
  });
  /**
   * Whether the TLS settings are unfolded. Like the SSH tunnel and the options below, they open on their own when
   * the connection uses them, a URL fills them in or a test fails on them; see `disclosureState`.
   */
  private readonly tlsOpen = disclosureState(this.draftKey, [
    this.tlsSet,
    computed(() => ['tls', 'clientCertificate'].includes(this.failure()?.field ?? '')),
  ]);
  private readonly sshOpen = disclosureState(this.draftKey, [
    computed(() => this.draft().ssh),
    computed(() => ['ssh', 'hostKey'].includes(this.failure()?.field ?? '')),
  ]);
  private readonly optionsOpen = disclosureState(this.draftKey, [
    computed(() => this.draft().queryTimeout !== null),
    computed(() => this.draft().readOnly),
  ]);
  private readonly busy = computed(
    () => this.check().status === 'testing' || this.form().submitting(),
  );

  /** Switching engine also switches the port, unless the user typed a non-default one. */
  private changeEngine(engine: EngineKind): void {
    this.draft.update((draft) => {
      const defaultPort = draft.port === null || draft.port === DEFAULT_PORTS[draft.engine];
      return { ...draft, engine, port: defaultPort ? DEFAULT_PORTS[engine] : draft.port };
    });
  }

  private editUrl(event: Event): void {
    this.urlEdit.set((event.target as HTMLInputElement).value);
    this.urlError.set(null);
  }

  /**
   * Pasting a whole URL fills the form at once, wherever the cursor is. Other text (a port, say) is an edit of the
   * URL in the field, applied like anything typed there.
   */
  private pasteUrl(event: ClipboardEvent): void {
    const text = event.clipboardData?.getData('text').trim() ?? '';
    if (!/^[a-z][a-z0-9+.-]*:/i.test(text)) {
      return;
    }
    event.preventDefault();
    this.urlEdit.set(text);
    this.applyUrl();
  }

  /** Enter applies the URL instead of saving the form, which is what Enter does in the other fields. */
  private applyUrlOnEnter(event: Event): void {
    event.preventDefault();
    this.applyUrl();
  }

  /**
   * Replaces the fields a typed or pasted URL decides, and the field goes back to following the form, so a password
   * in the URL does not stay in view. An emptied field just goes back; one that can't be read stays, to fix it there.
   * The name is the user's unless it is still empty. The SSH tunnel and the query timeout are not part of a URL.
   */
  private applyUrl(): void {
    const text = this.urlEdit();
    if (text === null) {
      return;
    }
    if (text.trim() === '') {
      this.urlEdit.set(null);
      this.urlError.set(null);
      return;
    }
    const result = parseConnectionUrl(text);
    if (!result.ok) {
      this.urlError.set({ title: result.message, detail: null });
      return;
    }
    const { fields } = result;
    this.draft.update((draft) => ({
      ...draft,
      ...fields,
      name: draft.name === '' ? urlConnectionName(fields) : draft.name,
      password: fields.password || keptPassword(draft, fields),
    }));
    this.urlEdit.set(null);
    this.urlError.set(null);
  }

  /** Switching the SSH method empties the secret field: a password is not a key's passphrase. */
  private changeSshAuth(sshAuth: SshAuth['method']): void {
    this.draft.update((draft) =>
      draft.sshAuth === sshAuth ? draft : { ...draft, sshAuth, sshSecret: '' },
    );
  }

  /** Picks an existing database file with the open panel. */
  private async chooseDatabaseFile(): Promise<void> {
    const path = await this.choosePath(DATABASE_FILE_FILTERS);
    if (path !== null) {
      this.draft.update((draft) => ({ ...draft, database: path }));
    }
  }

  /** Asks where to put a new database and creates the empty file, since connecting never creates one. */
  private async createDatabaseFile(): Promise<void> {
    try {
      const path = await this.dialogs.savePath('database.sqlite', DATABASE_FILE_FILTERS);
      if (path === null) {
        return;
      }
      await this.connectionsIpc.createDatabaseFile(path);
      this.draft.update((draft) => ({ ...draft, database: path }));
    } catch (error) {
      this.check.set({ status: 'failed', error: toIpcError(error) });
    }
  }

  /** Picks a certificate or key file into `field` with the open panel; closing the panel keeps the path. */
  private async chooseFileFor(field: PathField, filters: readonly FileFilter[]): Promise<void> {
    const path = await this.choosePath(filters);
    if (path !== null) {
      this.draft.update((draft) => ({ ...draft, [field]: path }));
    }
  }

  private async choosePath(filters: readonly FileFilter[]): Promise<string | null> {
    try {
      return await this.dialogs.openFile(filters);
    } catch (error) {
      this.check.set({ status: 'failed', error: toIpcError(error) });
      return null;
    }
  }

  /**
   * Tests the draft's values. The answer is dropped when the draft changed while it ran (another connection
   * selected, or a field edited): it would describe values the form no longer shows.
   */
  private async test(): Promise<void> {
    this.revealInvalidFields();
    await submit(this.form, async () => {
      const draft = this.draft();
      this.check.set({ status: 'testing' });
      try {
        await this.store.test(
          toConnectionConfig(draft, this.id()),
          this.passwordToSend(draft),
          this.sshSecretToSend(draft),
        );
        if (this.draft() === draft) {
          this.check.set({ status: 'succeeded' });
        }
      } catch (error) {
        if (this.draft() === draft) {
          this.check.set({ status: 'failed', error: toIpcError(error) });
        }
      }
      return undefined;
    });
  }

  private save(event: Event): Promise<void> {
    event.preventDefault();
    return this.persist(false);
  }

  private connect(): Promise<void> {
    return this.persist(true);
  }

  /**
   * Saves the draft. When another connection was selected while saving, the save still happened but the form
   * now shows that other connection, so nothing here is updated for it and the selection is left alone.
   */
  private async persist(thenConnect: boolean): Promise<void> {
    this.revealInvalidFields();
    await submit(this.form, async () => {
      const draft = this.draft();
      const key = this.draftKey();
      const config = toConnectionConfig(draft, this.id());
      try {
        const password = this.passwordToSend(draft);
        const sshSecret = this.sshSecretToSend(draft);
        await this.store.save(config, password, sshSecret);
        if (this.draftKey() !== key) {
          this.drafts.delete(key);
          return undefined;
        }
        if (password !== undefined) {
          this.savedPassword.set(password === '' ? null : password);
        }
        if (sshSecret !== undefined) {
          this.savedSshSecret.set(sshSecret === '' ? null : sshSecret);
        }
        this.lastSaved.set(draft);
        this.drafts.delete(key);
        this.saved.emit(config);
        if (thenConnect) {
          this.connectRequested.emit(config);
        }
      } catch (error) {
        if (this.draftKey() === key) {
          this.saveError.set(toIpcError(error));
        }
      }
      return undefined;
    });
  }

  /** The field's password, except that an empty field keeps a saved password that could not be read. */
  private passwordToSend(draft: ConnectionDraft): string | undefined {
    return this.passwordKnown() || draft.password !== '' ? draft.password : undefined;
  }

  /**
   * The field's SSH password or passphrase, under the same rule; nothing when the tunnel is off or uses
   * ssh-agent (the backend then drops a saved one).
   */
  private sshSecretToSend(draft: ConnectionDraft): string | undefined {
    if (!draft.ssh || draft.sshAuth === 'agent') {
      return undefined;
    }
    return this.sshSecretKnown() || draft.sshSecret !== '' ? draft.sshSecret : undefined;
  }

  /** Unfolds the parts holding a field that stops Test or Save, so its message is in view. */
  private revealInvalidFields(): void {
    const invalid = (fields: readonly CheckedField[]) => fields.some((field) => field().invalid());
    if (invalid([this.form.caFile, this.form.clientCertFile, this.form.clientKeyFile])) {
      this.tlsOpen.set(true);
    }
    if (
      invalid([
        this.form.sshHost,
        this.form.sshPort,
        this.form.sshUser,
        this.form.sshKeyFile,
        this.form.sshSecret,
      ])
    ) {
      this.sshOpen.set(true);
    }
    if (invalid([this.form.queryTimeout])) {
      this.optionsOpen.set(true);
    }
  }

  private toggleTls(): void {
    this.tlsOpen.update((open) => !open);
  }

  private toggleSsh(): void {
    this.sshOpen.update((open) => !open);
  }

  private toggleOptions(): void {
    this.optionsOpen.update((open) => !open);
  }

  private togglePassword(): void {
    this.passwordShown.update((shown) => !shown);
  }

  private toggleSshSecret(): void {
    this.sshSecretShown.update((shown) => !shown);
  }
}
