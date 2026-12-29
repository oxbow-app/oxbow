import { Platform } from '@shared/platform/platform';
import { platformName } from '@shared/platform/platform-name';
import { OXBOW_LINKS } from './oxbow-links';

/** A new issue from the "Report a problem" form, its version field filled in with the version and system. */
export function reportProblemUrl(version: string | null, platform: Platform): string {
  const params = new URLSearchParams({
    template: 'bug_report.yml',
    version: `Oxbow ${version ?? '(unknown version)'} on ${platformName(platform)}`,
  });
  return `${OXBOW_LINKS.newIssue}?${params}`;
}
