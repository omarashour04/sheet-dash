// The pixel art drawn in code: the sunset behind the drop screen and the progress bar.

// Colours come from the theme as CSS variables.
const SKY = [1, 2, 3, 4, 5, 6, 7].map((i) => `var(--sky${i})`);
const FAR = [6, 7, 9, 10, 11, 12, 12, 11, 9, 8, 7, 7, 8, 10, 11, 12, 13, 14, 14, 13, 11, 10, 9, 9, 8, 9, 10, 12, 13, 13, 12, 11];
const NEAR = [3, 4, 5, 6, 6, 7, 7, 6, 5, 4, 4, 5, 6, 7, 8, 9, 9, 10, 9, 8, 7, 6, 5, 5, 4, 5, 6, 7, 7, 8, 8, 7];
const WIDTH = 160;
const HEIGHT = 90;

const rect = (x: number, y: number, w: number, h: number, fill: string) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" style="fill:${fill}"/>`;

/** Hills as stepped blocks, five units wide, repeated so they can drift. */
function hills(heights: number[], fill: string, base: number): string {
  let out = '';
  for (let i = 0; i < (WIDTH * 2) / 5; i++) {
    const h = heights[i % heights.length];
    out += rect(i * 5, base - h, 5.1, HEIGHT - base + h, fill);
  }
  return out;
}

export function sunset(): string {
  const bands = SKY.map((c, i) => rect(0, i * 10, WIDTH, 10.1, c)).join('') + rect(0, 70, WIDTH, 20, SKY[SKY.length - 1]);
  let sun = '';
  // A round sun cut by dark stripes near the bottom, one unit per "pixel".
  for (let y = -14; y <= 14; y++) {
    if (y > 2 && y % 4 > 1) continue;
    // Capped, so the middle row does not stick out past its neighbours.
    const half = Math.min(13, Math.floor(Math.sqrt(196 - y * y)));
    if (half > 0) sun += rect(122 - half, 34 + y, half * 2, 1.05, 'var(--sun)');
  }
  const stars = [[9, 8], [31, 17], [52, 6], [88, 12], [140, 7], [151, 24], [17, 29], [70, 22]]
    .map(([x, y], i) => `<rect class="star" style="animation-delay:${i * 0.45}s" x="${x}" y="${y}" width="1" height="1" fill="#fff"/>`)
    .join('');
  return `<svg class="sunset" viewBox="0 0 ${WIDTH} ${HEIGHT}" preserveAspectRatio="xMidYMax slice" shape-rendering="crispEdges" aria-hidden="true">
    ${bands}${stars}<g class="sun">${sun}</g>
    <g class="far">${hills(FAR, 'var(--hill-far)', 82)}</g>
    <g class="near">${hills(NEAR, 'var(--hill-near)', 86)}</g>
  </svg>`;
}

/** A row of pixel blocks that fill and empty while a file is read. */
export function progress(label: string): string {
  const blocks = Array.from({ length: 14 }, (_, i) => `<i style="animation-delay:${i * 0.09}s"></i>`).join('');
  return `<div class="progress" role="status"><div class="blocks">${blocks}</div><span>${label}</span></div>`;
}
