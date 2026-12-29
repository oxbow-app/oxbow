/** Where a schema section stands: still loading, failed, nothing to list, nothing matching, or rows. */
export type SectionState = 'loading' | 'error' | 'empty' | 'noMatches' | 'ready';
