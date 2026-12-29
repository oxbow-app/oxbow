/**
 * `path` with the home folder written as `~`, as macOS and Linux show it: `/Users/me/Documents` is
 * `~/Documents`. A path outside the home folder, or a Windows one (where `~` is not the convention), is
 * returned as it is. For display only: the full path is what the backend takes.
 */
export function homeRelativePath(path: string, home: string | null): string {
  if (home === null || home === '' || home.includes('\\')) {
    return path;
  }
  const base = home.endsWith('/') ? home.slice(0, -1) : home;
  if (path === base) {
    return '~';
  }
  if (!path.startsWith(`${base}/`)) {
    return path;
  }
  return `~${path.slice(base.length)}`;
}
