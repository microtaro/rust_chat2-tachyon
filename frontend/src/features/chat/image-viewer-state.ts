export const MIN_IMAGE_ZOOM = 0.5;
export const MAX_IMAGE_ZOOM = 5;

export function clampImageZoom(value: number): number {
  return Math.min(MAX_IMAGE_ZOOM, Math.max(MIN_IMAGE_ZOOM, value));
}

export function nextImageZoom(current: number, direction: "in" | "out"): number {
  return clampImageZoom(current * (direction === "in" ? 1.2 : 1 / 1.2));
}
