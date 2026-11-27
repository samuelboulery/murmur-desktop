/** `m:ss`, or `h:mm:ss` from one hour on. */
export const clock = (seconds: number): string => {
  const total = Math.max(0, Math.floor(seconds));
  const pad = (n: number) => String(n).padStart(2, "0");
  const [h, m, s] = [
    Math.floor(total / 3600),
    Math.floor(total / 60) % 60,
    total % 60,
  ];
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
};

const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() &&
  a.getMonth() === b.getMonth() &&
  a.getDate() === b.getDate();

/** The key meetings of one day share, and whether it is today or yesterday. */
export const dayOf = (
  iso: string,
  now = new Date(),
): { key: string; relative: "today" | "yesterday" | null; date: Date } => {
  const date = new Date(iso);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  return {
    key: `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`,
    relative: sameDay(date, now)
      ? "today"
      : sameDay(date, yesterday)
        ? "yesterday"
        : null,
    date,
  };
};

/**
 * A summary line that reads as a heading: short, no bullet, no closing
 * punctuation. The same rule as the Mac app.
 */
export const isHeading = (line: string): boolean => {
  const text = line.trim().replace(/^[#*_\s]+|[#*_:\s]+$/g, "");
  return (
    text.length > 0 &&
    text.length <= 48 &&
    !/^([•\-*–—]|\d+[.)])\s/.test(line.trim()) &&
    !/[.!?…,;]$/.test(text)
  );
};

export const headingText = (line: string): string =>
  line.trim().replace(/^[#*_\s]+|[#*_:\s]+$/g, "");
