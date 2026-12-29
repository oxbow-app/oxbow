import { FoundConnection, ScanReport, SourceNote } from '@connections/import/ipc/scan-report';
import { FoundRow, SourceSection } from '@connections/import/models/source-section';
import { SOURCE_LABELS } from '@connections/import/source-labels';

/**
 * The sources the scan found on this computer, in the scan's order, each with its notes in words and its
 * connections. A source that is there with nothing to import still shows, so its notes are read. Each connection is
 * tagged with what is worth knowing before importing it: Oxbow has it already, its password stays behind, it
 * goes through SSH, it is read only.
 */
export function toSourceSections(report: ScanReport): SourceSection[] {
  return report.sources
    .filter((source) => source.present)
    .map((source) => ({
      source: source.source,
      label: SOURCE_LABELS[source.source],
      notes: source.notes.map(describeNote),
      connections: report.connections.filter((found) => found.source === source.source).map(toRow),
    }));
}

function toRow(found: FoundConnection): FoundRow {
  const tags = [
    found.duplicateOf === null ? null : `Saved as “${found.duplicateOf}”`,
    found.password === 'unreadable' ? 'Without Password' : null,
    found.config.ssh === null ? null : 'SSH',
    found.config.readOnly ? 'Read Only' : null,
  ];
  return {
    key: found.key,
    config: found.config,
    tags: tags.filter((tag) => tag !== null),
  };
}

function describeNote(note: SourceNote): string {
  switch (note.kind) {
    case 'passwordsUnreadable':
      return 'Its passwords are in its own keychain entries or an encrypted file, so they aren’t imported. Enter them in each connection’s form.';
    case 'unreadable':
      return `${note.file} couldn’t be read, so its connections aren’t listed.`;
    case 'unsupportedEngines':
      return note.count === 1
        ? '1 connection to a database Oxbow doesn’t support yet isn’t listed.'
        : `${note.count} connections to databases Oxbow doesn’t support yet aren’t listed.`;
  }
}
