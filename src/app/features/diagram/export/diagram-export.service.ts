import { DOCUMENT, Service, inject } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { DiagramSession } from '@diagram/diagram-session';
import { diagramFileName } from '@diagram/export/diagram-file-name';
import { buildDiagramSvg } from '@diagram/export/build-diagram-svg';
import { cardsAndEdgesOf } from '@diagram/export/cards-and-edges-of';
import { DiagramExportArea, DiagramExportFormat } from '@diagram/export/diagram-export-options';
import { exportRegion } from '@diagram/export/export-region';
import { readDiagramTheme } from '@diagram/export/read-diagram-theme';
import { svgToPng } from '@diagram/export/svg-to-png';
import { DiagramExportIpcService } from '@diagram/ipc/diagram-export-ipc.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { SessionStateService } from '@session/session-state.service';

/**
 * Export Diagram…: draws the diagram as an SVG from its model, in the current theme, turns it into a PNG at
 * 2× when asked, and writes it where the save panel says. Rejects with an `IpcError` when the file cannot be
 * written, and with an `Error` when the webview cannot draw the image.
 */
@Service()
export class DiagramExportService {
  private readonly dialogs = inject(DialogIpcService);
  private readonly files = inject(DiagramExportIpcService);
  private readonly sessions = inject(SessionsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly document = inject(DOCUMENT);

  /**
   * Asks where to save, then writes the image. Resolves with the path written; null when the user closed the
   * save panel or there is nothing to draw.
   */
  async export(
    session: DiagramSession,
    format: DiagramExportFormat,
    area: DiagramExportArea,
  ): Promise<string | null> {
    const region = exportRegion(area, session.boxes(), session.viewport(), session.canvasSize());
    if (region === undefined) {
      return null;
    }
    const path = await this.dialogs.savePath(await this.defaultFileName(session.schema, format), [
      { name: format.toUpperCase(), extensions: [format] },
    ]);
    if (path === null) {
      return null;
    }
    const svg = buildDiagramSvg({
      ...cardsAndEdgesOf(session),
      region,
      theme: readDiagramTheme(this.document),
      measure: this.textMeasurer(),
    });
    const bytes =
      format === 'png'
        ? await svgToPng(svg, region.width, region.height)
        : new TextEncoder().encode(svg);
    await this.files.writeImage(path, bytes);
    return path;
  }

  /** The save panel's proposed name, which names the database when it can be read cheaply. */
  private async defaultFileName(schema: string, format: DiagramExportFormat): Promise<string> {
    const connection = this.sessionState.connection();
    if (connection === null) {
      return diagramFileName({ schema, database: undefined, schemasInDatabase: false, format });
    }
    const traits = ENGINE_TRAITS[connection.engine];
    const database = traits.fileBased ? connection.name : await this.currentDatabase();
    return diagramFileName({
      schema,
      database,
      schemasInDatabase: traits.schemasInDatabase,
      format,
    });
  }

  private async currentDatabase(): Promise<string | undefined> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null) {
      return undefined;
    }
    try {
      const databases = await this.sessions.listDatabases(sessionId);
      return databases.find((database) => database.isCurrent)?.name;
    } catch {
      return undefined;
    }
  }

  private textMeasurer(): (text: string, font: string) => number {
    const context = this.document.createElement('canvas').getContext('2d');
    return (text, font) => {
      if (context === null) {
        return text.length * 7;
      }
      context.font = font;
      return context.measureText(text).width;
    };
  }
}
