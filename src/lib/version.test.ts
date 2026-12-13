import { describe, expect, it } from "vitest";

import { bumpVersion, isVersionNewer, parseVersion } from "./version";

describe("version helpers", () => {
  it("parsea versiones con o sin v y sufijos", () => {
    expect(parseVersion("v1.0.3")).toEqual([1, 0, 3]);
    expect(parseVersion("2.3")).toEqual([2, 3, 0]);
    expect(parseVersion("v2.0.0-beta.1")).toEqual([2, 0, 0]);
    expect(parseVersion("nightly")).toBeNull();
    expect(parseVersion(null)).toBeNull();
  });

  it("calcula el siguiente parche, menor y mayor", () => {
    expect(bumpVersion("v1.0.3", "patch")).toBe("1.0.4");
    expect(bumpVersion("v1.0.3", "minor")).toBe("1.1.0");
    expect(bumpVersion("v1.0.3", "major")).toBe("2.0.0");
    expect(bumpVersion("2.4", "patch")).toBe("2.4.1");
    expect(bumpVersion("no-version", "patch")).toBeNull();
  });

  it("decide si una versión compilada es nueva", () => {
    expect(isVersionNewer("1.0.4", "v1.0.3")).toBe(true);
    expect(isVersionNewer("1.0.3", "v1.0.3")).toBe(false);
    expect(isVersionNewer("1.0.2", "v1.0.3")).toBe(false);
    expect(isVersionNewer("v1.0.3", null)).toBe(true);
    expect(isVersionNewer(null, "v1.0.3")).toBe(false);
  });
});
