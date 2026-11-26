// murmur: plain wordmark standing in for Handy's logo, which is not ours to
// ship. Same props and viewBox as the original, so callers are unchanged.
const WORDMARK = "murmur";

const HandyTextLogo = ({
  width,
  height,
  className,
}: {
  width?: number;
  height?: number;
  className?: string;
}) => {
  return (
    <svg
      width={width}
      height={height}
      className={className}
      viewBox="0 0 930 328"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      role="img"
      aria-label="murmur"
    >
      <text
        x="465"
        y="226"
        textAnchor="middle"
        fontSize="220"
        fontWeight="700"
        letterSpacing="-6"
        className="logo-primary"
      >
        {WORDMARK}
      </text>
    </svg>
  );
};

export default HandyTextLogo;
