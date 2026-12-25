/**
 * Shared mobile platform detection for Android / iOS WebViews.
 */
export function isMobilePlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  return /android|iphone|ipad|ipod/i.test(navigator.userAgent);
}
