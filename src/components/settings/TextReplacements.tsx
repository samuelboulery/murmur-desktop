import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowRight, X } from "lucide-react";
import { notify } from "@/stores/noticeStore";
import type { TextReplacement } from "@/bindings";
import { useSettings } from "../../hooks/useSettings";
import { isComposingKeyEvent } from "../../lib/utils/keyboard";
import { Input } from "../ui/Input";
import { Button } from "../ui/Button";
import { SettingContainer } from "../ui/SettingContainer";

interface TextReplacementsProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

const MAX_LENGTH = 100;
const clean = (text: string) => text.replace(/\s+/g, " ").trim();
const sameWords = (a: string, b: string) =>
  a.localeCompare(b, undefined, { sensitivity: "base" }) === 0;

/** murmur: words to rewrite after transcription, such as a name the model mishears. */
export const TextReplacements: React.FC<TextReplacementsProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const [from, setFrom] = useState("");
    const [to, setTo] = useState("");
    const replacements: TextReplacement[] =
      getSetting("text_replacements") || [];
    const busy = isUpdating("text_replacements");
    const cleanFrom = clean(from);
    const valid =
      cleanFrom.length > 0 &&
      cleanFrom.length <= MAX_LENGTH &&
      clean(to).length <= MAX_LENGTH;

    const add = () => {
      if (!valid) return;
      if (replacements.some((r) => sameWords(r.from, cleanFrom))) {
        notify({
          title: t("settings.advanced.textReplacements.duplicate", {
            from: cleanFrom,
          }),
        });
        return;
      }
      updateSetting("text_replacements", [
        ...replacements,
        { from: cleanFrom, to: clean(to) },
      ]);
      setFrom("");
      setTo("");
    };

    const remove = (target: TextReplacement) =>
      updateSetting(
        "text_replacements",
        replacements.filter((r) => r.from !== target.from),
      );

    const onKeyDown = (e: React.KeyboardEvent) => {
      if (isComposingKeyEvent(e.nativeEvent)) return;
      if (e.key === "Enter") {
        e.preventDefault();
        add();
      }
    };

    return (
      <>
        <SettingContainer
          title={t("settings.advanced.textReplacements.title")}
          description={t("settings.advanced.textReplacements.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        >
          <div className="flex items-center gap-2">
            <Input
              type="text"
              className="max-w-32"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
              onKeyDown={onKeyDown}
              placeholder={t("settings.advanced.textReplacements.from")}
              aria-label={t("settings.advanced.textReplacements.from")}
              variant="compact"
              disabled={busy}
            />
            <ArrowRight className="w-4 h-4 shrink-0 opacity-60" aria-hidden />
            <Input
              type="text"
              className="max-w-32"
              value={to}
              onChange={(e) => setTo(e.target.value)}
              onKeyDown={onKeyDown}
              placeholder={t("settings.advanced.textReplacements.to")}
              aria-label={t("settings.advanced.textReplacements.to")}
              variant="compact"
              disabled={busy}
            />
            <Button
              onClick={add}
              disabled={!valid || busy}
              variant="primary"
              size="md"
            >
              {t("settings.advanced.textReplacements.add")}
            </Button>
          </div>
        </SettingContainer>
        {replacements.length > 0 && (
          <div
            className={`px-4 p-2 ${grouped ? "" : "rounded-lg border border-line"} flex flex-wrap gap-1`}
          >
            {replacements.map((r) => (
              <Button
                key={r.from}
                onClick={() => remove(r)}
                disabled={busy}
                variant="secondary"
                size="sm"
                className="inline-flex items-center gap-1 cursor-pointer"
                aria-label={t("settings.advanced.textReplacements.remove", {
                  from: r.from,
                })}
              >
                <span>{r.from}</span>
                <ArrowRight className="w-3 h-3 opacity-60" aria-hidden />
                <span>
                  {r.to || t("settings.advanced.textReplacements.nothing")}
                </span>
                <X className="w-3 h-3" aria-hidden />
              </Button>
            ))}
          </div>
        )}
      </>
    );
  },
);
