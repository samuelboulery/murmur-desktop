/** "1,6 Go", "575 Mo": decimal units as on the Mac's ByteCountFormatter. */
export const formatOctets = (octets: number, langue: string): string => {
  const unites = langue.startsWith("fr")
    ? ["o", "Ko", "Mo", "Go", "To"]
    : ["B", "KB", "MB", "GB", "TB"];
  let valeur = octets;
  let i = 0;
  while (valeur >= 1000 && i < unites.length - 1) {
    valeur /= 1000;
    i++;
  }
  const nombre = new Intl.NumberFormat(langue, {
    maximumFractionDigits: valeur >= 100 || i === 0 ? 0 : 1,
  }).format(valeur);
  return `${nombre} ${unites[i]}`;
};

/** True for an address that stays on this computer (Ollama.local). */
export const adresseLocale = (adresse: string): boolean => {
  try {
    const url = new URL(
      adresse.includes("://") ? adresse : `http://${adresse}`,
    );
    const hote = url.hostname.toLowerCase();
    return (
      hote === "localhost" ||
      hote === "127.0.0.1" ||
      hote === "::1" ||
      hote === "[::1]" ||
      hote.endsWith(".local")
    );
  } catch {
    return false;
  }
};
