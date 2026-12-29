import { Component, computed, inject, output } from '@angular/core';
import { SHORTCUT_GROUPS } from '@keyboard-shortcuts/shortcut-groups';
import { ButtonComponent } from '@shared/button/button.component';
import { PLATFORM } from '@shared/platform/platform.token';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

/** Every shortcut and what it does, written for the system Oxbow runs on. */
@Component({
  selector: 'app-keyboard-shortcuts-sheet',
  imports: [ButtonComponent, ShortcutKeysComponent, SheetComponent],
  templateUrl: './keyboard-shortcuts-sheet.component.html',
  styleUrl: './keyboard-shortcuts-sheet.component.css',
})
export class KeyboardShortcutsSheetComponent {
  readonly dismissed = output<void>();

  private readonly platform = inject(PLATFORM);
  private readonly groups = computed(() =>
    SHORTCUT_GROUPS.map((group) => ({
      title: group.title,
      shortcuts: group.shortcuts.map((shortcut) => ({
        action: shortcut.action,
        keys: this.platform === 'macos' ? shortcut.keys : (shortcut.pc ?? shortcut.keys),
      })),
    })),
  );
}
