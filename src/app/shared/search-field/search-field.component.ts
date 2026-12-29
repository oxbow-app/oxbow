import { Component, ElementRef, input, model, viewChild } from '@angular/core';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';
import { LucideCircleX, LucideSearch } from '@lucide/angular';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/**
 * A search field with a magnifier and an optional shortcut hint: `<ox-search-field [(value)]="query" label="Search
 * tables" shortcut="Mod+F" />` (the hint is written as in `formatShortcut`). `label` is the accessible name and, without `placeholder`, the placeholder. Call
 * `focus()` from a shortcut handler. While it holds text, a clear button replaces the shortcut hint.
 */
@Component({
  selector: 'ox-search-field',
  imports: [IconButtonComponent, LucideCircleX, LucideSearch, ShortcutKeysComponent],
  templateUrl: './search-field.component.html',
  styleUrl: './search-field.component.css',
})
export class SearchFieldComponent {
  readonly value = model('');
  readonly label = input.required<string>();
  readonly placeholder = input<string>();
  readonly shortcut = input<string>();

  private readonly input = viewChild.required<ElementRef<HTMLInputElement>>('field');

  focus(): void {
    this.input().nativeElement.focus();
  }

  /** Empties the field and keeps typing in it. */
  private clear(): void {
    this.value.set('');
    this.focus();
  }
}
