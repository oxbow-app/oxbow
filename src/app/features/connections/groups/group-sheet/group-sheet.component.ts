import { Component, computed, inject, input, linkedSignal, output, signal } from '@angular/core';
import { ConnectionLayoutService } from '@connections/groups/connection-layout.service';
import { GroupNameSheetComponent } from '@connections/groups/group-name-sheet/group-name-sheet.component';
import { GroupSheet } from '@connections/groups/models/group-sheet';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/**
 * The sheets of the connection list's groups: naming a new group (and putting the connection it came from in
 * it), renaming one, and confirming the deletion of a group that holds connections, which stay, in no group.
 * Each sheet saves through `ConnectionLayoutService` and emits `closed` when done or cancelled; a failed save
 * keeps it open with the reason.
 */
@Component({
  selector: 'app-group-sheet',
  imports: [ConfirmSheetComponent, GroupNameSheetComponent],
  templateUrl: './group-sheet.component.html',
})
export class GroupSheetComponent {
  private readonly groups = inject(ConnectionLayoutService);

  readonly sheet = input.required<GroupSheet>();
  readonly closed = output<void>();

  private readonly busy = signal(false);
  private readonly error = linkedSignal<GroupSheet, string | null>({
    source: this.sheet,
    computation: () => null,
  });

  /** The names a new or renamed group cannot take: every other group's. */
  private readonly takenNames = computed(() => {
    const sheet = this.sheet();
    const own = sheet.kind === 'rename' ? sheet.group.id : null;
    return this.groups
      .groups()
      .filter((group) => group.id !== own)
      .map((group) => group.name);
  });

  private create(name: string, connectionId: string | null): Promise<void> {
    return this.run(() => this.groups.create(name, connectionId));
  }

  private rename(id: string, name: string): Promise<void> {
    return this.run(() => this.groups.rename(id, name));
  }

  private remove(id: string): Promise<void> {
    return this.run(() => this.groups.remove(id));
  }

  private async run(save: () => Promise<unknown>): Promise<void> {
    this.busy.set(true);
    try {
      await save();
      this.closed.emit();
    } catch (error) {
      this.error.set(describeIpcError(toIpcError(error)).title);
    } finally {
      this.busy.set(false);
    }
  }
}
