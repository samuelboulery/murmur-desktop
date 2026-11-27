import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, Check, Copy, Download, Pencil, Trash2 } from "lucide-react";
import {
  commands,
  type MeetingDetail as Meeting,
  type MeetingJob,
} from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { Dialog, Dropdown, SettingsGroup } from "@/components/ui";
import { Alert } from "../../ui/Alert";
import { AudioPlayer, AudioPlayerGroup } from "../../ui/AudioPlayer";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Input";
import { copyToClipboard } from "../history/clipboard";
import { TEMPLATES } from "./MeetingsSettings";
import { clock, headingText, isHeading } from "./format";

const EXPORTS = ["md", "txt", "srt"] as const;

const failed = (error: string) => notify({ title: error, level: "error" });

/** The summary as the model wrote it, with its headings set apart. */
const Summary: React.FC<{ text: string }> = ({ text }) => (
  <div className="px-4 py-3 text-sm space-y-1 select-text">
    {text.split("\n").map((line, i) =>
      line.trim() === "" ? (
        <div key={i} className="h-1" />
      ) : isHeading(line) ? (
        <h3 key={i} className="pt-2 font-semibold">
          {headingText(line)}
        </h3>
      ) : (
        <p key={i} className="whitespace-pre-wrap">
          {line}
        </p>
      ),
    )}
  </div>
);

/** A name shown as text, edited in place. */
const Renamable: React.FC<{
  value: string;
  label: string;
  className?: string;
  onRename: (value: string) => void;
}> = ({ value, label, className = "", onRename }) => {
  const [draft, setDraft] = useState<string | null>(null);
  if (draft === null) {
    return (
      <button
        onClick={() => setDraft(value)}
        className={`group inline-flex items-center gap-1 text-start cursor-pointer ${className}`}
        title={label}
      >
        <span className="truncate">{value}</span>
        <Pencil
          className="w-3 h-3 shrink-0 opacity-0 group-hover:opacity-60 group-focus-visible:opacity-60"
          aria-hidden
        />
      </button>
    );
  }
  const commit = () => {
    const next = draft.trim();
    if (next && next !== value) onRename(next);
    setDraft(null);
  };
  return (
    <Input
      autoFocus
      type="text"
      className={className}
      value={draft}
      aria-label={label}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
        if (e.key === "Escape") setDraft(null);
      }}
      variant="compact"
    />
  );
};

interface MeetingDetailProps {
  id: string;
  /** Grows when the library changes. */
  revision: number;
  /** The summary being written for this meeting, if any. */
  job?: MeetingJob;
  onClose: () => void;
}

export const MeetingDetail: React.FC<MeetingDetailProps> = ({
  id,
  revision,
  job,
  onClose,
}) => {
  const { t, i18n } = useTranslation();
  const [meeting, setMeeting] = useState<Meeting | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [noTextModel, setNoTextModel] = useState(false);

  const load = useCallback(async () => {
    const result = await commands.getMeeting(id);
    if (result.status === "ok") setMeeting(result.data);
    else onClose();
  }, [id, onClose]);

  useEffect(() => {
    load();
  }, [load, revision]);

  const speakers = useMemo(
    () => [
      ...new Set(
        (meeting?.segments ?? [])
          .map((segment) => segment.speaker)
          .filter((speaker): speaker is string => !!speaker),
      ),
    ],
    [meeting],
  );

  if (!meeting) return null;

  const summarize = async (template: string | null) => {
    setNoTextModel(false);
    const result = await commands.summarizeMeeting(id, template);
    if (result.status === "ok") return;
    if (result.error === "no_text_model") setNoTextModel(true);
    else failed(result.error);
  };

  const copy = async (format: string, done: string) => {
    const result = await commands.meetingText(id, format);
    if (result.status === "error") return failed(result.error);
    if (await copyToClipboard(result.data)) notify({ title: done });
  };

  const exportTo = async (format: string) => {
    const name = await commands.meetingFileName(id);
    const path = await save({
      defaultPath: `${name.status === "ok" ? name.data : meeting.title}.${format}`,
      filters: [{ name: format.toUpperCase(), extensions: [format] }],
    });
    if (!path) return;
    const result = await commands.exportMeeting(id, format, path);
    if (result.status === "error") failed(result.error);
    else notify({ title: t("meetings.detail.exported"), detail: path });
  };

  const when = new Intl.DateTimeFormat(i18n.language, {
    dateStyle: "long",
    timeStyle: "short",
  }).format(new Date(meeting.started_at));
  const summarizing = job?.step.state === "summarizing";
  const summaryFailed = job?.step.state === "failed" ? job.step.message : null;

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <div className="flex items-start gap-2 px-1">
        <Button
          onClick={onClose}
          variant="ghost"
          size="sm"
          aria-label={t("meetings.detail.back")}
          title={t("meetings.detail.back")}
        >
          <ArrowLeft className="w-4 h-4" aria-hidden />
        </Button>
        <div className="flex-1 min-w-0">
          <Renamable
            value={meeting.title}
            label={t("meetings.detail.rename")}
            className="text-lg font-semibold max-w-full"
            onRename={async (title) => {
              const result = await commands.renameMeeting(id, title);
              if (result.status === "error") failed(result.error);
            }}
          />
          <p className="text-xs text-ink-3">
            {[
              when,
              meeting.duration_secs != null && clock(meeting.duration_secs),
            ]
              .filter(Boolean)
              .join(" · ")}
          </p>
        </div>
        <Dropdown
          options={EXPORTS.map((value) => ({
            value,
            label: t(`meetings.detail.exportAs.${value}`),
          }))}
          selectedValue={null}
          onSelect={exportTo}
          placeholder={t("meetings.detail.export")}
          tone="neutral"
        />
        <Button
          onClick={() => setConfirmDelete(true)}
          variant="danger-ghost"
          size="sm"
          aria-label={t("meetings.detail.delete")}
          title={t("meetings.detail.delete")}
        >
          <Trash2 className="w-4 h-4" aria-hidden />
        </Button>
      </div>

      {meeting.tracks.length > 0 && (
        <SettingsGroup title={t("meetings.detail.audio")}>
          <AudioPlayerGroup>
            {meeting.tracks.map((track) => (
              <div
                key={track.label}
                className="flex items-center gap-3 px-4 py-2"
              >
                <span className="w-16 text-sm">{track.label}</span>
                <AudioPlayer
                  src={convertFileSrc(track.path)}
                  className="flex-1"
                />
              </div>
            ))}
          </AudioPlayerGroup>
        </SettingsGroup>
      )}

      <SettingsGroup title={t("meetings.detail.summary")}>
        {meeting.summary ? (
          <Summary text={meeting.summary} />
        ) : (
          <p className="px-4 py-3 text-sm text-ink-3">
            {summarizing
              ? t("meetings.jobs.summarizing")
              : t("meetings.detail.noSummary")}
          </p>
        )}
        {noTextModel && (
          <Alert variant="warning" contained>
            {t("meetings.detail.noTextModel")}
          </Alert>
        )}
        {summaryFailed && (
          <Alert variant="error" contained>
            {summaryFailed}
          </Alert>
        )}
        <div className="flex items-center gap-2 px-4 py-2">
          <Dropdown
            options={TEMPLATES.map((value) => ({
              value,
              label: t(`meetings.templates.${value}`),
            }))}
            selectedValue={null}
            onSelect={summarize}
            disabled={summarizing}
            placeholder={
              meeting.summary
                ? t("meetings.detail.summarizeAgain")
                : t("meetings.detail.summarize")
            }
            tone="neutral"
          />
          {meeting.summary && (
            <Button
              onClick={() => copy("md", t("meetings.detail.copied"))}
              variant="secondary"
              size="sm"
            >
              <span className="inline-flex items-center gap-1">
                <Copy className="w-3.5 h-3.5" aria-hidden />
                {t("meetings.detail.copyReport")}
              </span>
            </Button>
          )}
        </div>
      </SettingsGroup>

      {meeting.actions.length > 0 && (
        <SettingsGroup title={t("meetings.detail.actions")}>
          <ul>
            {meeting.actions.map((action, index) => (
              <li key={`${index}-${action.text}`}>
                <label className="flex items-start gap-3 px-4 py-2 text-sm cursor-pointer">
                  <input
                    type="checkbox"
                    className="mt-0.5 accent-logo-primary"
                    checked={action.done}
                    onChange={async (e) => {
                      const result = await commands.setMeetingActionDone(
                        id,
                        index,
                        e.target.checked,
                      );
                      if (result.status === "ok") setMeeting(result.data);
                      else failed(result.error);
                    }}
                  />
                  <span
                    className={action.done ? "line-through text-ink-3" : ""}
                  >
                    {action.text}
                  </span>
                </label>
              </li>
            ))}
          </ul>
        </SettingsGroup>
      )}

      {speakers.length > 0 && (
        <SettingsGroup
          title={t("meetings.detail.voices")}
          description={t("meetings.detail.voicesHint")}
        >
          <div className="flex flex-wrap gap-2 px-4 py-3">
            {speakers.map((speaker) => (
              <Renamable
                key={speaker}
                value={speaker}
                label={t("meetings.detail.renameVoice", { name: speaker })}
                className="rounded-md border border-line bg-wash px-2 py-1 text-sm max-w-48"
                onRename={async (name) => {
                  const result = await commands.renameMeetingSpeaker(
                    id,
                    speaker,
                    name,
                  );
                  if (result.status === "ok") setMeeting(result.data);
                  else failed(result.error);
                }}
              />
            ))}
          </div>
        </SettingsGroup>
      )}

      <SettingsGroup title={t("meetings.detail.transcript")}>
        {meeting.segments.length === 0 ? (
          <p className="px-4 py-3 text-sm text-ink-3">
            {t("meetings.detail.noSpeech")}
          </p>
        ) : (
          <>
            <div className="px-4 py-2">
              <Button
                onClick={() => copy("txt", t("meetings.detail.copied"))}
                variant="secondary"
                size="sm"
              >
                <span className="inline-flex items-center gap-1">
                  <Copy className="w-3.5 h-3.5" aria-hidden />
                  {t("meetings.detail.copyTranscript")}
                </span>
              </Button>
            </div>
            <ol className="select-text">
              {meeting.segments.map((segment, i) => (
                <li
                  key={`${segment.start_ms}-${i}`}
                  className="flex gap-3 px-4 py-1.5 text-sm"
                >
                  <span className="w-12 shrink-0 text-xs text-ink-3 tabular-nums pt-0.5">
                    {clock(segment.start_ms / 1000)}
                  </span>
                  <p className="flex-1">
                    {segment.speaker && (
                      <span className="font-medium text-logo-primary">
                        {segment.speaker}
                        {t("meetings.detail.speakerSeparator")}
                      </span>
                    )}
                    {segment.text}
                  </p>
                </li>
              ))}
            </ol>
          </>
        )}
      </SettingsGroup>

      <Dialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={t("meetings.detail.deleteTitle")}
        description={t("meetings.detail.deleteDescription")}
        closeLabel={t("meetings.detail.cancel")}
        footer={
          <div className="flex justify-end gap-2">
            <Button
              onClick={() => setConfirmDelete(false)}
              variant="secondary"
              size="md"
            >
              {t("meetings.detail.cancel")}
            </Button>
            <Button
              onClick={async () => {
                const result = await commands.deleteMeeting(id);
                if (result.status === "error") failed(result.error);
                else onClose();
              }}
              variant="danger"
              size="md"
            >
              <span className="inline-flex items-center gap-1">
                <Check className="w-3.5 h-3.5" aria-hidden />
                {t("meetings.detail.delete")}
              </span>
            </Button>
          </div>
        }
      >
        {null}
      </Dialog>
    </div>
  );
};
