import { DiagramTheme } from '@diagram/models/diagram-theme';

/**
 * The tokens of the current theme as concrete colors. A token can be a `light-dark()` or `color-mix()`
 * expression a standalone image cannot resolve, so each is applied to a probe element and read back as the
 * color the browser computed.
 */
export function readDiagramTheme(document: Document): DiagramTheme {
  const probe = document.createElement('span');
  probe.hidden = true;
  document.body.append(probe);
  const color = (token: string): string => {
    probe.style.color = `var(--${token})`;
    return getComputedStyle(probe).color;
  };
  const font = (token: string): string =>
    getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim();
  try {
    return {
      canvas: color('color-bg-chrome'),
      card: color('color-bg-content'),
      header: color('color-bg-chrome'),
      border: color('color-border'),
      borderStrong: color('color-border-strong'),
      line: color('color-icon'),
      textStrong: color('color-text-strong'),
      text: color('color-text'),
      textFaint: color('color-text-faint'),
      primaryKey: color('color-warning'),
      foreignKey: color('color-kind-schema'),
      added: { fill: color('color-inserted-bg'), stroke: color('color-inserted-border') },
      edited: { fill: color('color-edited-bg'), stroke: color('color-edited-border') },
      dropped: { fill: color('color-deleted-bg'), stroke: color('color-deleted-border') },
      fontUi: font('font-ui'),
      fontMono: font('font-mono'),
    };
  } finally {
    probe.remove();
  }
}
