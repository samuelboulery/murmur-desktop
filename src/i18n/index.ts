import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { locale } from "@tauri-apps/plugin-os";
import { LANGUAGE_METADATA } from "./languages";
import { commands } from "@/bindings";
import {
  getLanguageDirection,
  updateDocumentDirection,
  updateDocumentLanguage,
} from "@/lib/utils/rtl";

export const DEFAULT_LANGUAGE = "fr";

/** The screens not yet rewritten read this one; new screens have their own. */
export const LEGACY_NAMESPACE = "translation";

/**
 * One file per section of the app, so that each screen is written in its own:
 * src/i18n/locales/{lang}/{namespace}.json. Use it with
 * `useTranslation("dictees")`.
 */
export const NAMESPACES = [
  "commun",
  "dictees",
  "modes",
  "transcriptions",
  "reunions",
  "reglages",
  "modeles",
  "fenetres",
] as const;
export type Namespace = (typeof NAMESPACES)[number];

// Every locale file is discovered: a namespace is a file, nothing to register.
const localeModules = import.meta.glob<{ default: Record<string, unknown> }>(
  "./locales/*/*.json",
  { eager: true },
);

const resources: Record<string, Record<string, Record<string, unknown>>> = {};
for (const [path, module] of Object.entries(localeModules)) {
  const [, lang, namespace] =
    path.match(/\.\/locales\/([^/]+)\/([^/]+)\.json$/) ?? [];
  if (lang && namespace) {
    (resources[lang] ??= {})[namespace] = module.default;
  }
}

export const SUPPORTED_LANGUAGES = Object.keys(resources)
  .map((code) => {
    const meta = LANGUAGE_METADATA[code];
    if (!meta) {
      console.warn(`Missing metadata for locale "${code}" in languages.ts`);
      return { code, name: code, nativeName: code, priority: undefined };
    }
    return {
      code,
      name: meta.name,
      nativeName: meta.nativeName,
      priority: meta.priority,
    };
  })
  .sort((a, b) => (a.priority ?? 99) - (b.priority ?? 99));

export type SupportedLanguageCode = string;

/** "en-GB" and "en_US" are English; an unknown language is not supported. */
export const getSupportedLanguage = (
  langCode: string | null | undefined,
): SupportedLanguageCode | null => {
  if (!langCode) return null;
  const language = langCode.toLowerCase().split(/[-_]/)[0];
  return SUPPORTED_LANGUAGES.find((l) => l.code === language)?.code ?? null;
};

i18n.use(initReactI18next).init({
  resources,
  lng: DEFAULT_LANGUAGE,
  fallbackLng: DEFAULT_LANGUAGE,
  ns: [LEGACY_NAMESPACE, ...NAMESPACES],
  defaultNS: LEGACY_NAMESPACE,
  interpolation: {
    escapeValue: false, // React already escapes values
  },
  react: {
    useSuspense: false,
  },
});

// Sync language from app settings
export const syncLanguageFromSettings = async () => {
  try {
    const result = await commands.getAppSettings();
    if (result.status === "ok" && result.data.app_language) {
      const supported = getSupportedLanguage(result.data.app_language);
      if (supported && supported !== i18n.language) {
        await i18n.changeLanguage(supported);
      }
    } else {
      // Fall back to system locale detection if no saved preference
      const systemLocale = await locale();
      const supported = getSupportedLanguage(systemLocale);
      if (supported && supported !== i18n.language) {
        await i18n.changeLanguage(supported);
      }
    }
  } catch (e) {
    console.warn("Failed to sync language from settings:", e);
  }
};

// Run language sync on init
syncLanguageFromSettings();

// Listen for language changes to update HTML dir and lang attributes
i18n.on("languageChanged", (lng) => {
  const dir = getLanguageDirection(lng);
  updateDocumentDirection(dir);
  updateDocumentLanguage(lng);
});

// Re-export RTL utilities for convenience
export { getLanguageDirection, isRTLLanguage } from "@/lib/utils/rtl";

export default i18n;
