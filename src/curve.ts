/**
 * Turns a series of points into a smooth cubic Bézier path (Catmull-Rom
 * control points) so live speed traces read as waves, not jagged polylines.
 */
export function smoothPath(points: Array<[number, number]>): string {
  if (points.length === 0) return "";
  const [first] = points;
  let path = `M ${first[0].toFixed(1)} ${first[1].toFixed(1)}`;
  if (points.length === 1) return path;
  for (let index = 0; index < points.length - 1; index += 1) {
    const before = points[Math.max(0, index - 1)];
    const start = points[index];
    const end = points[index + 1];
    const after = points[Math.min(points.length - 1, index + 2)];
    const c1x = start[0] + (end[0] - before[0]) / 6;
    const c1y = start[1] + (end[1] - before[1]) / 6;
    const c2x = end[0] - (after[0] - start[0]) / 6;
    const c2y = end[1] - (after[1] - start[1]) / 6;
    path += ` C ${c1x.toFixed(1)} ${c1y.toFixed(1)}, ${c2x.toFixed(1)} ${c2y.toFixed(1)}, ${end[0].toFixed(1)} ${end[1].toFixed(1)}`;
  }
  return path;
}
