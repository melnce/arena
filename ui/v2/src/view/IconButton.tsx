/** A square button with a drawn symbol. */
import { Icon, type IconName } from "./glyphs.tsx";

type Props = {
  icon: IconName;
  label: string;
  title?: string;
  /** Under the icon: the label, or fewer words for it. */
  shown?: boolean | string;
  /** For something that is on or off. */
  pressed?: boolean;
  class?: string;
  disabled?: boolean;
  onClick(): void;
};

export function IconButton({ icon, label, title, shown, pressed, class: cls = "", disabled, onClick }: Props) {
  return (
    <button
      type="button"
      class={`icon-button ${cls}`}
      aria-label={label}
      aria-pressed={pressed}
      title={title ?? label}
      disabled={disabled}
      onClick={onClick}
    >
      <Icon name={icon} />
      {shown && <small>{shown === true ? label : shown}</small>}
    </button>
  );
}
