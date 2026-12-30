/**
 * Keeps the screen on while this page is in front. The browser takes its lock back whenever the page is not, and may
 * refuse one: battery low, power saving, or Safari, which wants a touch first. So every return to the page asks again,
 * and so does every touch as long as there is none.
 */
export function keepScreenOn(): void {
  if (!("wakeLock" in navigator)) return;
  let lock: WakeLockSentinel | null = null;
  const ask = async () => {
    if (document.hidden || lock?.released === false) return;
    lock = await navigator.wakeLock.request("screen").catch(() => null);
  };
  void ask();
  document.addEventListener("visibilitychange", ask);
  window.addEventListener("pointerup", ask, { capture: true });
}
