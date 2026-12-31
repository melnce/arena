/** The line that was looked at last is in view when a list opens again. */
import { useEffect, useState } from "preact/hooks";

export function useIntoView(wanted: boolean) {
  const [el, setEl] = useState<HTMLElement | null>(null);
  useEffect(() => {
    if (wanted) el?.scrollIntoView({ block: "center" });
  }, [el]);
  return setEl;
}
