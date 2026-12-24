/**
 * Which Settings section the index marks while the page scrolls.
 * Pure rules, kept apart from the DOM so they can be tested.
 */

/**
 * The reading line (px from the top of the window): a section counts as current once its top passes it.
 * It sits at `base` until the page is nearly at its end; from there it slides down to the window's bottom
 * edge, so the last sections (which the page can never scroll up to `base`) still get their turn.
 * `remaining` is how many px are left to scroll (page height - window height - scrollY). At the very top
 * (`scrollY` 0, including a page too short to scroll) the line never slides: nothing was scrolled to.
 * `maxScroll` (page height - window height) caps the slide's length, so on a page that scrolls less than
 * `viewport - base` the line moves in proportion to the progress instead of jumping on the first pixel.
 */
export function readingLine(base: number, viewport: number, remaining: number, scrollY: number, maxScroll = Infinity): number {
  if (scrollY <= 0) return base;
  const span = Math.max(0, viewport - base);
  const room = Math.min(span, Math.max(0, maxScroll));
  const left = Math.max(0, remaining);
  if (room <= 0 || left >= room) return base;
  return base + span * (1 - left / room);
}

/**
 * Index of the section being read: the one whose top is the lowest still at or above `line`.
 * Tops within `tie` px of each other (cards side by side) count as the same place, a group. Inside a group the
 * first card is read until the line travels on toward the next section below; each later card then takes its
 * turn, the last one just before that next section.
 * A page above every section reads as the first one. NaN tops (missing sections) are skipped.
 */
export function currentSectionIndex(tops: number[], line: number, tie = 4): number {
  let best = 0;
  let bestTop = -Infinity;
  tops.forEach((top, i) => {
    if (Number.isNaN(top)) return;
    if (top <= line && top > bestTop + tie) { best = i; bestTop = top; }
  });
  if (bestTop === -Infinity) return best;
  const group: number[] = [];
  let nextTop = Infinity;
  tops.forEach((top, i) => {
    if (Number.isNaN(top) || i < best) return;
    if (top <= bestTop + tie) group.push(i);
    else if (top < nextTop) nextTop = top;
  });
  if (group.length < 2 || nextTop === Infinity) return best;
  const frac = Math.min(1, Math.max(0, (line - bestTop) / (nextTop - bestTop)));
  return group[Math.min(group.length - 1, Math.floor(frac * group.length))];
}
