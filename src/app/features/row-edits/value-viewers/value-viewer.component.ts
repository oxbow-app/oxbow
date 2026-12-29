import { Component, computed, input } from '@angular/core';
import { hexDump } from '@row-edits/value-viewers/bytes/hex-dump';
import { ImagePreviewComponent } from '@row-edits/value-viewers/bytes/image-preview.component';
import { imageTypeOf } from '@row-edits/value-viewers/bytes/image-type-of';
import { JsonTreeComponent } from '@row-edits/value-viewers/json-tree/json-tree.component';
import { ValueView } from '@row-edits/value-viewers/models/value-view';

/**
 * The cell editor's read-only views of a value: a JSON tree, an image, or a hex dump. `text` is the value
 * as the editor holds it (JSON text, or bytes as lowercase hex), so a change made in the Text view shows
 * here too.
 */
@Component({
  selector: 'app-value-viewer',
  imports: [JsonTreeComponent, ImagePreviewComponent],
  template: `
    @switch (view()) {
      @case ('tree') {
        <app-json-tree class="view" [text]="text()" />
      }
      @case ('image') {
        @if (imageType(); as type) {
          <app-image-preview class="view" [hex]="text()" [type]="type" [column]="column()" />
        } @else {
          <p class="hint">These bytes are not an image any more.</p>
        }
      }
      @case ('hex') {
        <pre class="view hex" tabindex="0" [attr.aria-label]="'Hex dump of ' + column()">{{
          dump()
        }}</pre>
      }
    }
  `,
  styleUrl: './value-viewer.component.css',
})
export class ValueViewerComponent {
  /** The view to show; `text` (the editor's own field) shows nothing here. */
  readonly view = input.required<ValueView>();
  readonly text = input.required<string>();
  /** The column's name, for the views' accessible names. */
  readonly column = input.required<string>();

  private readonly imageType = computed(() => imageTypeOf(this.text()));
  private readonly dump = computed(() => (this.view() === 'hex' ? hexDump(this.text()) : ''));
}
