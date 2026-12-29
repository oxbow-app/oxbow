import { Component, computed, inject, input } from '@angular/core';
import { LucideCornerDownLeft } from '@lucide/angular';
import { formatShortcut } from '@shared/platform/format-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';

const RETURN = '↵';

/**
 * A shortcut's keys, written as the platform shows them: `<kbd oxShortcutKeys="Mod+Enter"></kbd>` is `⌘↵` on macOS
 * and `Ctrl+Enter` on Windows and Linux (see `formatShortcut`).
 *
 * The ↵ is drawn: the system font draws the glyph above the middle of ⌘ and ⇧, so beside them it floats. The glyph
 * stays in the text, hidden from view, for assistive technology and for copying.
 */
@Component({
  selector: 'kbd[oxShortcutKeys]',
  imports: [LucideCornerDownLeft],
  // The keys go in through a binding, not text, so the template's line breaks leave no space before the ↵.
  template: `
    <span [textContent]="leading()"></span>
    @if (drawnReturn()) {
      <span class="glyph" [textContent]="returnGlyph"></span>
      <svg lucideCornerDownLeft class="return" aria-hidden="true"></svg>
    }
  `,
  styles: `
    /* Its middle level with the middle of ⌘ and ⇧, 0.35em above the baseline. */
    .return {
      inline-size: 1em;
      block-size: 1em;
      vertical-align: -0.15em;
    }

    .glyph {
      position: absolute;
      inline-size: 1px;
      block-size: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  `,
})
export class ShortcutKeysComponent {
  private readonly platform = inject(PLATFORM);

  /** The shortcut, written as in `formatShortcut` (`Mod+Shift+Enter`). */
  readonly oxShortcutKeys = input.required<string>();

  private readonly returnGlyph = RETURN;
  private readonly written = computed(() => formatShortcut(this.oxShortcutKeys(), this.platform));
  /** On macOS the key comes last, so a ↵ is always the end of the text. */
  private readonly drawnReturn = computed(() => this.written().endsWith(RETURN));
  private readonly leading = computed(() =>
    this.drawnReturn() ? this.written().slice(0, -RETURN.length) : this.written(),
  );
}
