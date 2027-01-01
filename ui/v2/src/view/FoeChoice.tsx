/** Which deck is on the other side: one of the archetypes that have a guide, or any. */
import { guided } from "../app/guides.ts";

export function FoeChoice({ foe, onChange }: { foe: string | null; onChange(foe: string | null): void }) {
  const all = guided();
  const crafts = [...new Set(all.map(({ craft }) => craft))].sort();
  return (
    <label>
      <span>against</span>
      <select value={foe ?? ""} onChange={(e) => onChange(e.currentTarget.value || null)}>
        <option value="">any deck</option>
        {foe && !all.some(({ name }) => name === foe) && <option>{foe}</option>}
        {crafts.map((craft) => (
          <optgroup key={craft} label={craft.charAt(0).toUpperCase() + craft.slice(1)}>
            {all
              .filter((one) => one.craft === craft)
              .map(({ name }) => (
                <option key={name}>{name}</option>
              ))}
          </optgroup>
        ))}
      </select>
    </label>
  );
}
