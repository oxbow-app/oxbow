import { Service, effect, signal } from '@angular/core';
import { SidebarSectionId, SidebarLayout } from '@sidebar/models/sidebar-layout';

const LAYOUT_KEY = 'oxbow.sidebarSections';

const DEFAULT_LAYOUT: SidebarLayout = {
  collapsed: { tables: false, views: false, objects: false, queries: false },
  weights: { tables: 3, views: 1, objects: 1.5, queries: 1.5 },
};

function isLayout(value: unknown): value is SidebarLayout {
  if (typeof value !== 'object' || value === null) {
    return false;
  }
  const layout = value as Partial<SidebarLayout>;
  const ids: SidebarSectionId[] = ['tables', 'views', 'objects', 'queries'];
  return ids.every(
    (id) =>
      typeof layout.collapsed?.[id] === 'boolean' &&
      typeof layout.weights?.[id] === 'number' &&
      layout.weights[id] > 0,
  );
}

/**
 * A layout stored before a section existed (Objects came later) gets that section's defaults, so the user's
 * other sections keep their sizes instead of the whole layout resetting.
 */
function withNewSections(value: unknown): unknown {
  if (typeof value !== 'object' || value === null) {
    return value;
  }
  const layout = value as Partial<SidebarLayout>;
  return {
    collapsed: { ...DEFAULT_LAYOUT.collapsed, ...layout.collapsed },
    weights: { ...DEFAULT_LAYOUT.weights, ...layout.weights },
  };
}

function readLayout(): SidebarLayout {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? 'null');
    const layout = withNewSections(parsed);
    return isLayout(layout) ? layout : DEFAULT_LAYOUT;
  } catch {
    return DEFAULT_LAYOUT;
  }
}

/**
 * Which sidebar sections are collapsed and how the expanded ones share the height (flex weights, set by
 * dragging the dividers). Remembered on this Mac; storage is a convenience, so without it the layout
 * resets on the next launch.
 */
@Service()
export class SidebarLayoutService {
  private readonly state = signal<SidebarLayout>(readLayout());

  readonly layout = this.state.asReadonly();

  constructor() {
    effect(() => {
      const layout = this.state();
      try {
        localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
      } catch {
        // Without storage the layout only lasts this session.
      }
    });
  }

  toggle(id: SidebarSectionId): void {
    this.state.update((layout) => ({
      ...layout,
      collapsed: { ...layout.collapsed, [id]: !layout.collapsed[id] },
    }));
  }

  /** Opens a collapsed section, so something about to happen in it (an inline rename) is visible. */
  expand(id: SidebarSectionId): void {
    if (!this.state().collapsed[id]) {
      return;
    }
    this.toggle(id);
  }

  /** Stores the weights a divider drag ended with. */
  setWeights(weights: Partial<Record<SidebarSectionId, number>>): void {
    this.state.update((layout) => ({ ...layout, weights: { ...layout.weights, ...weights } }));
  }
}
