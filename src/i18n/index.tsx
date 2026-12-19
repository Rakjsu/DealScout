import { createContext, useContext, useState, type ReactNode } from "react";
import { en, type TranslationKey } from "./en";
import { ptBR } from "./pt-BR";

export type LangCode = "en" | "pt-BR";
export const languages: { code: LangCode; label: string }[] = [
  { code: "en", label: "English" },
  { code: "pt-BR", label: "Português (Brasil)" },
];
const dicts: Record<LangCode, Record<TranslationKey, string>> = { en, "pt-BR": ptBR };
const STORAGE_KEY = "dealscout_lang";

export function steamLanguage(l: LangCode): string {
  return l === "pt-BR" ? "brazilian" : "english";
}

export function translate(lang: LangCode, key: TranslationKey, params?: Record<string, string | number>): string {
  let s = dicts[lang][key] ?? en[key];
  if (params) for (const [k, v] of Object.entries(params)) s = s.replaceAll(`{${k}}`, String(v));
  return s;
}

type Ctx = { t: (k: TranslationKey, p?: Record<string, string | number>) => string; lang: LangCode; setLang: (l: LangCode) => void };
const I18nContext = createContext<Ctx | null>(null);

function initialLang(): LangCode {
  const saved = localStorage.getItem(STORAGE_KEY) as LangCode | null;
  if (saved && saved in dicts) return saved;
  return navigator.language.toLowerCase().startsWith("pt") ? "pt-BR" : "en";
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<LangCode>(initialLang);
  const setLang = (l: LangCode) => { localStorage.setItem(STORAGE_KEY, l); setLangState(l); };
  return <I18nContext.Provider value={{ lang, setLang, t: (k, p) => translate(lang, k, p) }}>{children}</I18nContext.Provider>;
}

export function useI18n(): Ctx {
  const c = useContext(I18nContext);
  if (!c) throw new Error("useI18n outside I18nProvider");
  return c;
}
