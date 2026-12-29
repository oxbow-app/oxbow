import { sqlName } from './sql-name';

/** The name a new table gets from the file it imports: its name without folder or extension. */
export function tableNameFromPath(path: string): string {
  const file = path.split(/[\\/]/).pop() ?? path;
  const dot = file.lastIndexOf('.');
  return sqlName(dot > 0 ? file.slice(0, dot) : file);
}
