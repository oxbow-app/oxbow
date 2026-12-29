import { Pipe, PipeTransform, inject } from '@angular/core';
import { formatShortcut } from '@shared/platform/format-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';

/** `{{ 'Mod+Enter' | shortcut }}`: `⌘↵` on macOS, `Ctrl+Enter` on Windows and Linux (see `formatShortcut`). */
@Pipe({ name: 'shortcut' })
export class ShortcutPipe implements PipeTransform {
  private readonly platform = inject(PLATFORM);

  transform(shortcut: string): string {
    return formatShortcut(shortcut, this.platform);
  }
}
