// murmur: sound bars standing in for Handy's hand, which is not ours to ship.
const BARS = [
  { x: 12, height: 34 },
  { x: 34, height: 68 },
  { x: 56, height: 98 },
  { x: 78, height: 57 },
  { x: 100, height: 30 },
];

const HandyHand = ({
  width,
  height,
}: {
  width?: number | string;
  height?: number | string;
  // The sidebar passes a className for its icons; the bars ignore it.
  className?: string;
}) => (
  <svg
    width={width || 126}
    height={height || 135}
    viewBox="0 0 126 135"
    className="fill-text"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {BARS.map((bar) => (
      <rect
        key={bar.x}
        x={bar.x}
        y={(135 - bar.height) / 2}
        width="14"
        height={bar.height}
        rx="7"
      />
    ))}
  </svg>
);

export default HandyHand;
