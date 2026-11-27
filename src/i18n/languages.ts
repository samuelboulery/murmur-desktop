/**
 * Interface languages. murmur ships French (the default) and English.
 * Each one is a folder: src/i18n/locales/{code}/{namespace}.json.
 */
export const LANGUAGE_METADATA: Record<
  string,
  {
    name: string;
    nativeName: string;
    priority?: number;
    direction?: "ltr" | "rtl";
  }
> = {
  fr: { name: "French", nativeName: "Français", priority: 1 },
  en: { name: "English", nativeName: "English", priority: 2 },
};
