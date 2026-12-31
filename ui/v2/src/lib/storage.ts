/** localStorage that never throws (private mode, quota, blocked storage). */
export function readKey(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeKey(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* the setting then lasts for this visit only */
  }
}
