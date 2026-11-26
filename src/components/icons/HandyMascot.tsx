/** murmur: sound bars in a disc standing in for Handy's mascot, which is not
 * ours to ship. The outline follows the theme (`mascot-line`). */
const BARS = [
  { x: 33.5, height: 28 },
  { x: 51.5, height: 56 },
  { x: 70, height: 82 },
  { x: 88.5, height: 47 },
  { x: 106.5, height: 25 },
];

const HandyMascot = ({ className = "" }: { className?: string }) => {
  return (
    <svg
      viewBox="0 0 151 165"
      className={className}
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <circle
        cx="75.5"
        cy="82.5"
        r="70"
        fill="#fff"
        className="stroke-mascot-line"
        strokeWidth="5"
      />
      {BARS.map((bar) => (
        <rect
          key={bar.x}
          x={bar.x}
          y={82.5 - bar.height / 2}
          width="11"
          height={bar.height}
          rx="5.5"
          className="fill-mascot-line"
        />
      ))}
    </svg>
  );
};

export default HandyMascot;
