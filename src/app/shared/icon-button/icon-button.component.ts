import { Component, computed, inject, input } from '@angular/core';
import { formatShortcut } from '@shared/platform/format-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * A borderless 26px icon-only button: `<button oxIconButton label="Close Tab" shortcut="Mod+W"><svg lucideX /></button>`.
 *
 * `label` becomes the `aria-label` and, with `shortcut` (written as in `formatShortcut`), the tooltip ("Close Tab
 * (⌘W)" on macOS, "Close Tab (Ctrl+W)" on Windows and Linux). Project one 16px
 * Lucide icon. `pressed` turns it into a toggle (accent-soft fill when on).
 */
@Component({
  selector: 'button[oxIconButton]',
  templateUrl: './icon-button.component.html',
  styleUrl: './icon-button.component.css',
  host: {
    type: 'button',
    '[attr.aria-label]': 'label()',
    '[attr.title]': 'tooltip()',
    '[attr.aria-pressed]': 'pressed()',
  },
})
export class IconButtonComponent {
  private readonly platform = inject(PLATFORM);

  readonly label = input.required<string>();
  readonly shortcut = input<string>();
  /** `undefined` for a plain button, a boolean for a toggle. */
  readonly pressed = input<boolean>();

  private readonly tooltip = computed(() => {
    const shortcut = this.shortcut();
    return shortcut ? `${this.label()} (${formatShortcut(shortcut, this.platform)})` : this.label();
  });
}
