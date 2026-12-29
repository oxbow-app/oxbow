import { Component, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { LucideEyeOff, LucideUserRound } from '@lucide/angular';
import { McpConnectionRow, McpHiddenObjects } from '@mcp/ipc/mcp-status';
import { McpAccessService } from '@mcp/mcp-access.service';
import { McpCreateUserFormComponent } from '@mcp/users/mcp-create-user-form/mcp-create-user-form.component';
import { McpHiddenFormComponent } from '@mcp/sharing/mcp-hidden-form/mcp-hidden-form.component';
import { McpLoginNoteComponent } from '@mcp/users/mcp-login-note/mcp-login-note.component';
import { McpUserFormComponent } from '@mcp/users/mcp-user-form/mcp-user-form.component';
import { McpUserDraft } from '@mcp/models/mcp-user-draft';
import { toHiddenSummary } from '@mcp/sharing/to-hidden-summary';
import { AccessLevel, toAccessLevel, withAccessLevel } from '@mcp/sharing/to-access-level';
import { EDITOR_HINT } from '@mcp/sharing/editor-hint';
import { PROTECTED_HINT } from '@mcp/sharing/protected-hint';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { ErrorDescription } from '@shared/errors/error-description';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { PLATFORM } from '@shared/platform/platform.token';
import { thisComputer } from '@shared/platform/this-computer';

/** The sheet open over the form, if any. */
type OpenSheet = 'user' | 'createUser' | 'hidden' | 'confirmWrites' | null;

/** One thing agents may or may not do at the connection's level, and how. */
type AccessEffect = {
  readonly title: string;
  readonly text: string;
  readonly tone: 'allowed' | 'waits' | 'denied';
};

/** What each level means, under the segmented control. */
const LEVEL_SUMMARIES: Readonly<Record<AccessLevel, string>> = {
  notShared: 'Agents don’t know this connection exists.',
  schemaOnly: 'Agents see its tables and columns, and read no rows.',
  readOnly: 'Agents read the schema and run queries that only read.',
  readWrite: 'Agents read and change rows, one statement at a time. The schema stays yours.',
};

/**
 * What agents may do on one connection, changed in place: its level (whether they see it, and what their queries
 * may do), with what that allows spelled out, then proposed changes, the editor, protection, the user they log
 * in as and what they do not see. The same form in Settings › Agents and in a window's Agent Activity tab.
 */
@Component({
  selector: 'app-agent-sharing',
  imports: [
    ButtonComponent,
    ConfirmSheetComponent,
    ErrorMessageComponent,
    McpCreateUserFormComponent,
    McpHiddenFormComponent,
    McpLoginNoteComponent,
    McpUserFormComponent,
    SegmentedControlComponent,
    SheetComponent,
    SwitchComponent,
    LucideEyeOff,
    LucideUserRound,
  ],
  templateUrl: './agent-sharing.component.html',
  styleUrl: './agent-sharing.component.css',
})
export class AgentSharingComponent {
  private readonly access = inject(McpAccessService);
  /** Remote connections are "not on this Mac" ("this computer" on Windows and Linux). */
  private readonly thisComputer = thisComputer(inject(PLATFORM));
  private readonly protectedHint = PROTECTED_HINT;
  private readonly editorHint = EDITOR_HINT;

  readonly connectionId = input.required<string>();

  private readonly row = computed(() => this.access.rowOf(this.connectionId()));
  private readonly fileBased = computed(() => {
    const row = this.row();
    return row !== undefined && ENGINE_TRAITS[row.engine].fileBased;
  });
  private readonly hiddenSummary = computed(() => {
    const row = this.row();
    return row ? toHiddenSummary(row.hidden) : null;
  });

  private readonly sheet = signal<OpenSheet>(null);
  /** Why the open sheet's change failed, shown in the sheet itself; another sheet, or none, starts clear. */
  private readonly sheetError = linkedSignal<OpenSheet, ErrorDescription | null>({
    source: this.sheet,
    computation: () => null,
  });
  private readonly saving = signal(false);

  /** The level the segmented control shows: the connection's, or one just picked that waits for a confirmation. */
  private readonly shownLevel = linkedSignal(() => {
    const row = this.row();
    return row ? toAccessLevel(row) : 'notShared';
  });

  private readonly levels = computed<readonly Segment<AccessLevel>[]>(() => [
    { value: 'notShared', label: 'Not Shared' },
    { value: 'schemaOnly', label: 'Schema Only' },
    { value: 'readOnly', label: 'Read Only' },
    {
      value: 'readWrite',
      label: 'Read & Write',
      disabled: this.row()?.protected === true,
      title: this.row()?.protected ? 'Not on a protected connection' : undefined,
    },
  ]);

  private readonly levelSummary = computed(() => LEVEL_SUMMARIES[this.shownLevel()]);

  /** Seeing it, reading its rows and changing them, at the connection's level. */
  private readonly effects = computed<readonly AccessEffect[]>(() => {
    const row = this.row();
    if (!row || !row.access.schema) {
      return [
        { title: 'See it', text: 'Left out of every list an agent gets.', tone: 'denied' },
        { title: 'Read rows', text: 'Nothing to read.', tone: 'denied' },
        { title: 'Change rows', text: 'Nothing to change.', tone: 'denied' },
      ];
    }
    const review = row.access.changes === 'reviewInOxbow';
    const writes = row.access.queries === 'readWrite' && !row.protected;
    return [
      { title: 'See it', text: 'Tables, columns, keys and indexes.', tone: 'allowed' },
      row.access.queries === 'off'
        ? { title: 'Read rows', text: 'Only the structure, no rows.', tone: 'denied' }
        : { title: 'Read rows', text: 'In a transaction that is rolled back.', tone: 'allowed' },
      writes
        ? {
            title: 'Change rows',
            text: review
              ? 'Run at once, or wait for your Save when proposed.'
              : 'Run and commit at once.',
            tone: 'allowed',
          }
        : review
          ? { title: 'Change rows', text: 'Wait in your grid for Save.', tone: 'waits' }
          : { title: 'Change rows', text: 'Blocked, and logged in Activity.', tone: 'denied' },
    ];
  });

  /** Read & Write on a remote connection waits for `allowWrites`; the control shows it picked meanwhile. */
  private async setLevel(row: McpConnectionRow, level: AccessLevel): Promise<void> {
    this.shownLevel.set(level);
    if (level === 'readWrite' && this.access.needsWriteConfirmation(row, 'readWrite')) {
      this.sheet.set('confirmWrites');
      return;
    }
    if (!(await this.access.setAccess(row, withAccessLevel(row, level)))) {
      this.shownLevel.set(toAccessLevel(row));
    }
  }

  private async allowWrites(row: McpConnectionRow): Promise<void> {
    this.sheet.set(null);
    if (!(await this.access.setAccess(row, withAccessLevel(row, 'readWrite')))) {
      this.shownLevel.set(toAccessLevel(row));
    }
  }

  /** Back to the level the connection has, since Read & Write was not confirmed. */
  private keepLevel(row: McpConnectionRow): void {
    this.sheet.set(null);
    this.shownLevel.set(toAccessLevel(row));
  }

  private setChanges(row: McpConnectionRow, event: Event): Promise<boolean> {
    const review = (event.target as HTMLInputElement).checked;
    return this.access.setAccess(row, {
      ...row.access,
      changes: review ? 'reviewInOxbow' : 'off',
    });
  }

  private setEditor(row: McpConnectionRow, event: Event): Promise<boolean> {
    const editor = (event.target as HTMLInputElement).checked;
    return this.access.setAccess(row, { ...row.access, editor });
  }

  private setProtected(row: McpConnectionRow, event: Event): Promise<boolean> {
    const isProtected = (event.target as HTMLInputElement).checked;
    return this.access.setProtected(row, isProtected);
  }

  private saveUser(row: McpConnectionRow, draft: McpUserDraft): Promise<void> {
    return this.closeWhenDone(this.access.setUser(row, draft.user, draft.password));
  }

  private createUser(row: McpConnectionRow, user: string): Promise<void> {
    return this.closeWhenDone(this.access.createReadOnlyUser(row, user));
  }

  private saveHidden(row: McpConnectionRow, hidden: McpHiddenObjects): Promise<void> {
    return this.closeWhenDone(this.access.setHidden(row, hidden));
  }

  private async removeUser(row: McpConnectionRow): Promise<void> {
    await this.access.clearUser(row);
  }

  /**
   * Keeps the sheet open, with its form, when the change failed, and moves the error into it: above the form,
   * behind the sheet, it would go unseen.
   */
  private async closeWhenDone(change: Promise<boolean>): Promise<void> {
    this.saving.set(true);
    const done = await change;
    this.saving.set(false);
    if (done) {
      this.sheet.set(null);
      return;
    }
    this.sheetError.set(this.access.actionError());
    this.access.actionError.set(null);
  }
}
