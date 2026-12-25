/** Card pictures: whole cards, the art window alone, and portraits. */
import { lookupText } from "../../../src/catalog.ts";
import { crestCrop, grantingCardId } from "../../../src/crest-icon.ts";
import { bannerImageUrl, cardImageUrl } from "../../../src/images.ts";
import { useEffect, useState } from "preact/hooks";

/** Official card image, 530 × 687. */
const IMAGE_RATIO = 687 / 530;

type Crop = { x: number; y: number; w: number };

function Picture({ card, evolved, style }: { card: string; evolved?: boolean; style?: string }) {
  const url = cardImageUrl(card, !!evolved);
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [url]);
  if (!url || failed) return null;
  return (
    <img
      src={url}
      alt=""
      draggable={false}
      decoding="async"
      referrerpolicy="no-referrer"
      style={style}
      onError={() => setFailed(true)}
    />
  );
}

/** The whole card, with its name underneath in case the picture cannot load. */
export function CardImage({ card, evolved }: { card: string; evolved?: boolean }) {
  return (
    <span class="card-image">
      <span class="card-image-name">{lookupText(card).name}</span>
      <Picture card={card} evolved={evolved} />
    </span>
  );
}

/** `x`/`y` is the point of the image shown at the centre, `w` the share of its width shown. */
function cropStyle({ x, y, w }: Crop, boxRatio = 1): string {
  const width = 100 / w;
  const height = (width * IMAGE_RATIO) / boxRatio;
  return `width:${width}%;left:${50 - x * width}%;top:${50 - y * height}%`;
}

/** Height ÷ width of a piece on the field. */
export const PIECE_RATIO = 1.22;

/** The art window without name bar and printed numbers. */
export function PieceArt({ card, evolved }: { card: string; evolved: boolean }) {
  return (
    <span class="crop">
      <span class="card-image-name">{lookupText(card).name}</span>
      <Picture card={card} evolved={evolved} style={cropStyle({ x: 0.5, y: 0.512, w: 0.69 }, PIECE_RATIO)} />
    </span>
  );
}

export function Portrait({ card }: { card: string }) {
  return (
    <span class="crop">
      <Picture card={card} style={cropStyle({ x: 0.48, y: 0.385, w: 0.47 })} />
    </span>
  );
}

export function CrestArt({ id }: { id: string }) {
  const crop = crestCrop(id);
  const card = grantingCardId(id, lookupText(id).grantedBy);
  return (
    <span class="crop">
      {card && <Picture card={card} style={cropStyle({ x: crop.fx, y: crop.fy, w: crop.w * 1.35 })} />}
    </span>
  );
}

/** Art behind a line of text, cut from the card picture the table has loaded anyway. */
export function LineArt({ card }: { card: string }) {
  return (
    <span class="strip-art">
      <Picture card={card} />
    </span>
  );
}

/** The official wide banner of a card. A quarter of the card picture's size, for cards not on the table. */
export function Banner({ card }: { card: string }) {
  const url = bannerImageUrl(card);
  if (!url) return null;
  return (
    <img
      class="strip-art"
      src={url}
      alt=""
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
    />
  );
}
