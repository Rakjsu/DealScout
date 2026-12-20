import { describe, it, expect } from "vitest";
import { chartGeometry, lowestPoint, type HistoryPoint } from "./history";

const pts: HistoryPoint[] = [
  { day: 100, final: 5000, discount: 0 },
  { day: 110, final: 2500, discount: 50 },
  { day: 120, final: 5000, discount: 0 },
  { day: 130, final: 2500, discount: 50 },
];

describe("lowestPoint", () => {
  it("finds the lowest price, the latest on a tie", () => {
    expect(lowestPoint(pts)?.day).toBe(130);
    expect(lowestPoint([])).toBeNull();
  });
});

describe("chartGeometry", () => {
  it("needs two points", () => {
    expect(chartGeometry([pts[0]], 100, 50, 5)).toBeNull();
  });
  it("scales days to x and higher prices higher up", () => {
    const g = chartGeometry(pts, 200, 100, 10)!;
    expect(g.dots[0].x).toBe(10);
    expect(g.dots[3].x).toBe(190);
    expect(g.dots[0].y).toBe(10); // highest price at the top margin
    expect(g.dots[1].y).toBe(90); // lowest at the bottom margin
    expect(g.minY).toBe(90);
    expect(g.currentY).toBe(90);
  });
  it("draws steps: horizontal to the next day, then vertical, ending at the right edge", () => {
    const g = chartGeometry(pts.slice(0, 2), 200, 100, 10)!;
    expect(g.path).toBe("M10.0 10.0 H190.0 V90.0 H190.0");
  });
  it("centres a flat price", () => {
    const g = chartGeometry([pts[0], { ...pts[0], day: 105 }], 200, 100, 10)!;
    expect(g.dots.map((d) => d.y)).toEqual([50, 50]);
  });
  it("marks an all-time low below the data and widens the scale to fit it", () => {
    const g = chartGeometry(pts, 200, 100, 10, 1250)!;
    expect(g.refY).toBe(90); // the new bottom of the scale
    expect(g.minY).toBeLessThan(90); // the recorded low now sits above it
    expect(g.dots[0].y).toBe(10);
  });
  it("marks a low equal to the recorded one on the same line, and ignores one above the data", () => {
    expect(chartGeometry(pts, 200, 100, 10, 2500)!.refY).toBe(90);
    expect(chartGeometry(pts, 200, 100, 10, 9000)!.refY).toBeNull();
    expect(chartGeometry(pts, 200, 100, 10)!.refY).toBeNull();
    expect(chartGeometry(pts, 200, 100, 10, null)!.refY).toBeNull();
  });
});
