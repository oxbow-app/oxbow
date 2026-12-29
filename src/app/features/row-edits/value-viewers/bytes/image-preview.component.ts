import { Component, computed, input, signal } from '@angular/core';
import { ImageType } from '@row-edits/value-viewers/bytes/image-type-of';

const FORMAT_NAMES: Readonly<Record<ImageType, string>> = {
  'image/png': 'PNG',
  'image/jpeg': 'JPEG',
  'image/gif': 'GIF',
  'image/webp': 'WebP',
};
const SIZE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 });

/**
 * A `bytes` value that holds an image, shown as that image (scaled down to fit, never up), with its format,
 * pixel size and file size below.
 */
@Component({
  selector: 'app-image-preview',
  template: `
    <div class="frame">
      <img
        [src]="url()"
        [alt]="'Image stored in ' + column()"
        (load)="onLoad($event)"
        (error)="failed.set(true)"
      />
    </div>
    <p class="caption">{{ failed() ? 'The image could not be read.' : caption() }}</p>
  `,
  styleUrl: './image-preview.component.css',
})
export class ImagePreviewComponent {
  /** The bytes as lowercase hex. */
  readonly hex = input.required<string>();
  readonly type = input.required<ImageType>();
  /** The column's name, for the image's description. */
  readonly column = input.required<string>();

  private readonly pixels = signal<string | null>(null);
  private readonly failed = signal(false);
  private readonly url = computed(() => `data:${this.type()};base64,${base64Of(this.hex())}`);
  private readonly caption = computed(() =>
    [FORMAT_NAMES[this.type()], this.pixels(), fileSize(this.hex().length / 2)]
      .filter((part) => part !== null)
      .join(' · '),
  );

  private onLoad(event: Event): void {
    const image = event.target as HTMLImageElement;
    this.pixels.set(`${image.naturalWidth} × ${image.naturalHeight}`);
  }
}

function base64Of(hex: string): string {
  let binary = '';
  for (let i = 0; i < hex.length; i += 2) {
    binary += String.fromCharCode(parseInt(hex.slice(i, i + 2), 16));
  }
  return btoa(binary);
}

function fileSize(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} ${bytes === 1 ? 'byte' : 'bytes'}`;
  }
  if (bytes < 1024 * 1024) {
    return `${SIZE.format(bytes / 1024)} KB`;
  }
  return `${SIZE.format(bytes / (1024 * 1024))} MB`;
}
