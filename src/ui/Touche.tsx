/**
 * Splits a shortcut into keys. A Mac one carries its modifiers as symbols
 * ("⇧⌘Espace"), a Windows one joins names with a plus ("Ctrl+Maj+Espace").
 */
export const decouperTouches = (libelle: string): string[] => {
  const texte = libelle.trim();
  if (texte.length > 1 && texte.includes("+")) {
    return texte.split("+").map((t) => t.trim() || "+");
  }
  const touches: string[] = [];
  let reste = texte;
  while (reste && "⌃⌥⇧⌘".includes(reste[0])) {
    touches.push(reste[0]);
    reste = reste.slice(1);
  }
  if (reste.trim()) touches.push(reste.trim());
  return touches;
};

/** One drawn keyboard key. */
export const Touche = ({ libelle }: { libelle: string }) => (
  <kbd className="rounded-touche bg-surface-survol px-demi py-fin font-sans text-legende normal-case tracking-normal tabular-nums text-encre-second">
    {libelle}
  </kbd>
);

/** A shortcut drawn key by key: the only way a combination is written. */
export const Touches = ({ libelle }: { libelle: string }) => (
  <span
    className="inline-flex items-center gap-serre"
    aria-label={libelle}
    role="img"
  >
    {decouperTouches(libelle).map((touche, index) => (
      <Touche key={index} libelle={touche} />
    ))}
  </span>
);
