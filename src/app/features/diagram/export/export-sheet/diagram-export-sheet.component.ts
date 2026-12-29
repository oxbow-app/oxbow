import { Component, computed, inject, input, output, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { DiagramSession } from '@diagram/diagram-session';
import { DiagramExportArea, DiagramExportFormat } from '@diagram/export/diagram-export-options';
import { DiagramExportService } from '@diagram/export/diagram-export.service';
import { exportRegion } from '@diagram/export/export-region';
import { PNG_SCALE, pngScale } from '@diagram/export/png-scale';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

type ExportRun = { kind: 'idle' } | { kind: 'saving' } | { kind: 'failed'; message: string };

/**
 * The Export Diagram… sheet: the format (PNG at 2×, or SVG) and the part (every table, or what the canvas
 * shows), then Export… asks where to save. The image uses the current theme and what the diagram shows now,
 * pending schema changes included.
 */
@Component({
  selector: 'app-diagram-export-sheet',
  imports: [ButtonComponent, ErrorMessageComponent, SegmentedControlComponent, SheetComponent],
  templateUrl: './diagram-export-sheet.component.html',
  styleUrl: './diagram-export-sheet.component.css',
})
export class DiagramExportSheetComponent {
  private readonly exporter = inject(DiagramExportService);

  readonly session = input.required<DiagramSession>();
  /** The sheet should go away: the user cancelled, or the file was written. */
  readonly closed = output<void>();

  private readonly formats: readonly Segment<DiagramExportFormat>[] = [
    { value: 'png', label: 'PNG' },
    { value: 'svg', label: 'SVG' },
  ];
  private readonly areas: readonly Segment<DiagramExportArea>[] = [
    { value: 'all', label: 'Whole Diagram' },
    { value: 'visible', label: 'Visible Area' },
  ];

  private readonly format = signal<DiagramExportFormat>('png');
  private readonly area = signal<DiagramExportArea>('all');
  private readonly run = signal<ExportRun>({ kind: 'idle' });

  private readonly saving = computed(() => this.run().kind === 'saving');
  private readonly error = computed(() => {
    const run = this.run();
    return run.kind === 'failed' ? { title: run.message, detail: null } : null;
  });
  private readonly tooLargeForFullScale = computed(() => {
    const session = this.session();
    const region = exportRegion(
      this.area(),
      session.boxes(),
      session.viewport(),
      session.canvasSize(),
    );
    return region !== undefined && pngScale(region.width, region.height) < PNG_SCALE;
  });
  private readonly hint = computed(() => {
    if (this.format() === 'svg') {
      return 'Vector drawing in the current theme, for documents and editors.';
    }
    if (this.tooLargeForFullScale()) {
      return 'This diagram is too large for a sharp PNG, so it is drawn smaller. SVG stays sharp at any size.';
    }
    return 'An image at twice the size shown, in the current theme.';
  });

  private async export(): Promise<void> {
    this.run.set({ kind: 'saving' });
    try {
      const path = await this.exporter.export(this.session(), this.format(), this.area());
      this.run.set({ kind: 'idle' });
      if (path !== null) {
        this.closed.emit();
      }
    } catch (failure) {
      this.run.set({ kind: 'failed', message: describeIpcError(toIpcError(failure)).title });
    }
  }
}
