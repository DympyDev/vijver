// Pond's motion vocabulary (shell/Motion.qml, HoverAnimation.qml, Theme.qml).

export function cubicBezier(x1: number, y1: number, x2: number, y2: number) {
  const bez = (a: number, b: number) => (t: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  const x = bez(x1, x2), y = bez(y1, y2);
  return (p: number) => {
    if (p <= 0) return 0;
    if (p >= 1) return 1;
    let lo = 0, hi = 1, t = p;
    for (let i = 0; i < 24; i++) {
      t = (lo + hi) / 2;
      if (x(t) < p) lo = t;
      else hi = t;
    }
    return y(t);
  };
}

/** Motion.qml: 300 ms, bezier (0.2, 0, 0, 1). */
export const MOTION = { duration: 300, easing: cubicBezier(0.2, 0, 0, 1), css: "cubic-bezier(0.2, 0, 0, 1)" };
/** HoverAnimation.qml: 120 ms OutCubic. */
export const HOVER = { duration: 120, css: "cubic-bezier(0.33, 1, 0.68, 1)" };

export const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
export const lerp = (from: number, to: number, p: number) => from + (to - from) * clamp01(p);
export const ramp = (p: number, start: number, end: number) => clamp01((p - start) / (end - start));

/** Collapse runs in two stages: widths shrink first, then heights change. */
export const collapseWidth = (p: number) => ramp(p, 0, 0.56);
export const collapseHeight = (p: number) => ramp(p, 0.56, 1);

/** Theme.qml sizes (logical px). */
export const SIZE = {
  outerMargin: 10,
  cardExpanded: 156,
  cardCollapsed: 48,
  cardRadius: 16,
  cardGap: 6,
  timeExpandedHeight: 58,
  simpleRowHeight: 48,
  workspaceControl: 40,
  workspaceControlGap: 8,
  workspaceRowGap: 10,
};

export const cardWidth = (p: number) => lerp(SIZE.cardExpanded, SIZE.cardCollapsed, collapseWidth(p));
