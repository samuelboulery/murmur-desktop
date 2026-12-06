//! Dictation modes, ported from `Modes.swift`: what the text model does
//! with the recognised text, and the apps that switch a mode on by
//! themselves. Same JSON as the `modes` and `modeActif` keys of the Mac's
//! reglages.json, both ways.
//!
//! The model is not called here. `prepare` says whether to call it and with
//! what; `accept` turns its answer, or its failure, into the text to paste:
//! a dictation is never lost because of the processing.
//!
//! On the Mac the hesitations and the user's replacements run on the
//! recognised text first, then the translation, then the mode
//! (`Coordinateur.swift`).

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::library::null_as_default;
use crate::summary::{self, language_name};
use crate::text::{prefix, trim_spaces};
use crate::text_models::strip_thinking;
use crate::Segment;

/// What the text model does with the recognised text (`Traitement`), with
/// the raw values of the Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Processing {
    /// No processing: the recognised text is pasted as it is. The fastest,
    /// and the only one without a text model.
    #[default]
    #[serde(rename = "brut")]
    Raw,
    /// Punctuation, capitals, hesitations removed, words kept.
    #[serde(rename = "nettoyage")]
    Cleanup,
    /// A message ready to send: short sentences, tone kept.
    #[serde(rename = "message")]
    Message,
    /// An email: greeting, body, closing.
    #[serde(rename = "courriel")]
    Email,
    /// A note: bullets, decisions and actions brought out.
    #[serde(rename = "note")]
    Note,
    /// Instructions written by the user (`Mode::instructions`).
    #[serde(rename = "personnalise")]
    Custom,
    /// The dictation is an instruction ("plus court", "en anglais") applied
    /// to the selected text, which it replaces. Without a selection: raw text.
    #[serde(rename = "consigne")]
    Instruction,
}

impl Processing {
    pub const ALL: [Processing; 7] = [
        Processing::Raw,
        Processing::Cleanup,
        Processing::Message,
        Processing::Email,
        Processing::Note,
        Processing::Custom,
        Processing::Instruction,
    ];

    /// Raw value, as kept in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Processing::Raw => "brut",
            Processing::Cleanup => "nettoyage",
            Processing::Message => "message",
            Processing::Email => "courriel",
            Processing::Note => "note",
            Processing::Custom => "personnalise",
            Processing::Instruction => "consigne",
        }
    }

    /// Displayed name (`libelle`).
    pub fn label(self) -> &'static str {
        match self {
            Processing::Raw => "Texte brut",
            Processing::Cleanup => "Nettoyage",
            Processing::Message => "Message",
            Processing::Email => "Courriel",
            Processing::Note => "Note",
            Processing::Custom => "Instructions à moi",
            Processing::Instruction => "Consigne sur la sélection",
        }
    }

    /// One sentence under the name (`explication`).
    pub fn explanation(self) -> &'static str {
        match self {
            Processing::Raw => "Le texte reconnu est collé tel quel, sans passer par le modèle de texte. Le plus rapide.",
            Processing::Cleanup => "Ponctuation et majuscules remises, hésitations et répétitions retirées. Les mots restent les vôtres.",
            Processing::Message => "Message prêt à envoyer : phrases courtes, ton gardé.",
            Processing::Email => "Courriel : formule d'appel, corps, formule de politesse.",
            Processing::Note => "Note structurée : titres, puces, décisions et actions dégagées.",
            Processing::Custom => "Vos instructions, données telles quelles au modèle de texte.",
            Processing::Instruction => "Sélectionnez un texte, dictez ce qu'il faut en faire (« plus court », « en anglais ») : il est remplacé. Sans sélection, la dictée est collée telle quelle.",
        }
    }

    /// Instructions sent to the model (`Traitement.instructions`). `custom`
    /// is read by `Processing::Custom` only. `None`: no model call (raw
    /// text, custom mode without instructions, and the dictated instruction,
    /// whose prompt is `instruction_prompt`).
    ///
    /// The tail shared by all of them is the Mac's guard against a model
    /// that answers the dictation instead of shaping it.
    pub fn instructions(self, language: &str, custom: &str) -> Option<String> {
        let common = format!(
            " Réponds en {}. Rends le texte seul, sans introduction, sans commentaire et sans guillemets autour. N'invente rien qui ne soit pas dit.",
            language_name(language)
        );
        let head = match self {
            Processing::Raw | Processing::Instruction => return None,
            Processing::Cleanup => "Tu remets en forme un texte dicté à la voix. Remets la ponctuation et les majuscules, retire les hésitations (euh, hum), les répétitions et les faux départs. Garde les mots et l'ordre d'origine : tu ne reformules pas.",
            Processing::Message => "Tu remets en forme un texte dicté à la voix pour en faire un message prêt à envoyer. Phrases courtes, ponctuation correcte, hésitations retirées. Garde le ton et le niveau de langue.",
            Processing::Email => "Tu remets en forme un texte dicté à la voix pour en faire un courriel : formule d'appel, corps en paragraphes courts, formule de politesse. Garde le niveau de langue dicté.",
            Processing::Note => "Tu remets en forme un texte dicté à la voix pour en faire une note structurée. Écris chaque idée en une puce courte. Regroupe à la fin les décisions et les actions, s'il y en a.",
            Processing::Custom => {
                let own = custom.trim();
                if own.is_empty() {
                    return None;
                }
                own
            }
        };
        Some(head.to_string() + &common)
    }
}

/// Instructions of `Processing::Instruction` (`instructionsConsigne`): the
/// dictation says what to do with the selected text.
pub fn instruction_prompt(spoken: &str) -> String {
    format!(
        "Tu transformes un texte selon une consigne dictée à la voix. Consigne : « {spoken} ». Applique-la au texte donné. Rends le texte transformé seul, sans introduction, sans commentaire et sans guillemets autour. Garde la langue du texte, sauf si la consigne en demande une autre."
    )
}

/// What the text model gets on top of the dictation when the mode asks for
/// the context (`ContexteDictee`): the app in front, the selected text and
/// the clipboard.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DictationContext {
    pub app: Option<String>,
    pub selection: Option<String>,
    pub clipboard: Option<String>,
}

impl DictationContext {
    /// Kept length of each piece: past it, the context would eat the window
    /// of the model.
    pub const MAX: usize = 2_000;

    pub fn is_empty(&self) -> bool {
        self.app.is_none() && self.selection.is_none() && self.clipboard.is_none()
    }

    /// Lines added to the instructions of the mode. Empty when nothing is known.
    pub fn instructions(&self) -> String {
        let mut lines = Vec::new();
        if let Some(app) = &self.app {
            lines.push(format!("App au premier plan : {app}."));
        }
        if let Some(selection) = Self::cut(self.selection.as_deref()) {
            lines.push(format!("Texte sélectionné dans cette app :\n{selection}"));
        }
        if let Some(clipboard) = Self::cut(self.clipboard.as_deref()) {
            lines.push(format!("Presse-papiers :\n{clipboard}"));
        }
        if lines.is_empty() {
            return String::new();
        }
        format!(
            "\n\nContexte, pour t'aider seulement : n'en recopie rien, réponds uniquement à partir de la dictée.\n{}",
            lines.join("\n")
        )
    }

    /// A piece trimmed and cut at `MAX` characters, with "…" when cut.
    /// `None` when blank.
    pub fn cut(text: Option<&str>) -> Option<String> {
        let t = text.map(str::trim).filter(|t| !t.is_empty())?;
        let head = prefix(t, Self::MAX);
        Some(if head.len() == t.len() {
            t.to_string()
        } else {
            format!("{head}…")
        })
    }
}

/// Modifier of a key combination (`Modificateur`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Modifier {
    #[serde(rename = "controle")]
    Control,
    #[serde(rename = "option")]
    Option,
    #[serde(rename = "majuscule")]
    Shift,
    #[serde(rename = "commande")]
    Command,
}

/// Global shortcut of a mode as the Mac writes it (`Combinaison`): `key`
/// is a macOS virtual key code. Kept so that a file goes back to the Mac
/// unchanged; it means nothing on another platform.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shortcut {
    #[serde(rename = "touche")]
    pub key: u16,
    #[serde(rename = "modificateurs")]
    pub modifiers: Vec<Modifier>,
}

/// A dictation mode. A missing key takes its default, as on the Mac: an
/// old file stays readable. Only `id` and `nom` are required.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mode {
    #[serde(serialize_with = "upper_uuid")]
    pub id: Uuid,
    #[serde(rename = "nom")]
    pub name: String,
    /// SF Symbol of the square icon.
    #[serde(
        rename = "symbole",
        default = "default_symbol",
        deserialize_with = "symbol_or_default"
    )]
    pub symbol: String,
    /// Name of a tint of the Mac's themes, kept as text.
    #[serde(
        rename = "teinte",
        default = "default_tint",
        deserialize_with = "tint_or_default"
    )]
    pub tint: String,
    #[serde(rename = "traitement", default, deserialize_with = "null_as_default")]
    pub processing: Processing,
    /// Instructions of `Processing::Custom`, ignored otherwise.
    #[serde(default, deserialize_with = "null_as_default")]
    pub instructions: String,
    /// Identifiers of the apps that switch this mode on by themselves
    /// ("com.apple.mail" on the Mac), compared as they are.
    #[serde(default, deserialize_with = "null_as_default")]
    pub applications: Vec<String>,
    /// Hosts of the web sites that switch this mode on. Out of scope here:
    /// kept as read so that the file goes back to the Mac unchanged, never
    /// looked at by `resolve` nor by `fault`.
    #[serde(default, deserialize_with = "null_as_default")]
    pub sites: Vec<String>,
    /// Gives the model the app in front, the selected text and the
    /// clipboard (`DictationContext`). No effect on raw text.
    #[serde(rename = "contexte", default, deserialize_with = "null_as_default")]
    pub context: bool,
    /// Kept for the Mac, see `Shortcut`. Absent from the file when `None`.
    #[serde(
        rename = "combinaison",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub shortcut: Option<Shortcut>,
}

fn default_symbol() -> String {
    "mic".to_string()
}

fn default_tint() -> String {
    "bleu".to_string()
}

fn symbol_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_else(default_symbol))
}

fn tint_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_else(default_tint))
}

/// Foundation writes a UUID in uppercase; any case reads back.
fn upper_uuid<S: Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(id.as_hyphenated().encode_upper(&mut Uuid::encode_buffer()))
}

fn upper_uuid_option<S: Serializer>(id: &Option<Uuid>, s: S) -> Result<S::Ok, S::Error> {
    match id {
        Some(id) => upper_uuid(id, s),
        None => s.serialize_none(),
    }
}

impl Mode {
    /// Modes at most in a file (`Mode.maximum`).
    pub const MAX: usize = 50;
    /// Length of the instructions of a custom mode.
    pub const MAX_INSTRUCTIONS: usize = 2_000;

    /// A raw-text mode with a fresh identifier and the defaults of the Mac.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            symbol: default_symbol(),
            tint: default_tint(),
            processing: Processing::Raw,
            instructions: String::new(),
            applications: Vec::new(),
            sites: Vec::new(),
            context: false,
            shortcut: None,
        }
    }

    /// Modes provided at the first launch (`Mode.defauts`). The first one,
    /// "Voix brute", pastes exactly what was recognised. Their identifiers
    /// are fixed, the same as on the Mac: a kept active mode stays valid.
    pub fn defaults() -> Vec<Mode> {
        [
            ("Voix brute", "mic", "gris", Processing::Raw),
            ("Message", "bubble.left", "bleu", Processing::Message),
            ("Courriel", "envelope", "indigo", Processing::Email),
            ("Note", "note.text", "orange", Processing::Note),
        ]
        .into_iter()
        .zip(1u128..)
        .map(|((name, symbol, tint, processing), n)| Mode {
            // "0000000n-0000-4000-8000-000000000000"
            id: Uuid::from_u128((n << 96) | 0x4000_8000_0000_0000_0000),
            symbol: symbol.to_string(),
            tint: tint.to_string(),
            processing,
            ..Mode::new(name)
        })
        .collect()
    }
}

/// The two keys of the Mac's reglages.json that hold the modes. Reading a
/// whole settings file keeps these two and ignores the rest: do not write
/// this struct over such a file, set its two keys in it instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeSettings {
    /// A file from before the modes takes the provided ones.
    #[serde(default = "Mode::defaults", deserialize_with = "modes_or_default")]
    pub modes: Vec<Mode>,
    /// The active mode; absent from the file when `None`.
    #[serde(
        rename = "modeActif",
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "upper_uuid_option"
    )]
    pub active: Option<Uuid>,
}

fn modes_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Mode>, D::Error> {
    Ok(Option::<Vec<Mode>>::deserialize(d)?.unwrap_or_else(Mode::defaults))
}

impl Default for ModeSettings {
    fn default() -> Self {
        Self {
            modes: Mode::defaults(),
            active: None,
        }
    }
}

impl ModeSettings {
    /// Why the list is refused, or `None`, with the messages of
    /// `Reglages.valider`.
    pub fn fault(&self) -> Option<String> {
        list_fault(&self.modes, self.active)
    }

    /// `resolve` on these settings.
    pub fn resolve(&self, app: Option<&str>) -> Option<&Mode> {
        resolve(&self.modes, self.active, app)
    }

    /// `next` on these settings.
    pub fn next(&self) -> Option<&Mode> {
        next(&self.modes, self.active)
    }
}

/// Mode to use for a dictation (`Modes.resoudre`): the one of the app in
/// front, otherwise the active mode, otherwise the first of the list.
/// `None` only when the list is empty. `app` is compared as it is with
/// `Mode::applications`. The site of the browser, which comes first on the
/// Mac, is not looked at.
pub fn resolve<'a>(modes: &'a [Mode], active: Option<Uuid>, app: Option<&str>) -> Option<&'a Mode> {
    app.and_then(|app| {
        modes
            .iter()
            .find(|m| m.applications.iter().any(|a| a == app))
    })
    .or_else(|| modes.iter().find(|m| Some(m.id) == active))
    .or(modes.first())
}

/// Next mode of the list (`Modes.suivant`, the "change mode" shortcut),
/// looping. Without a known active mode: the first.
pub fn next(modes: &[Mode], active: Option<Uuid>) -> Option<&Mode> {
    let after = modes
        .iter()
        .position(|m| Some(m.id) == active)
        .map_or(0, |i| i + 1);
    modes.get(after % modes.len().max(1))
}

/// Time left to the text model before the recognised text is pasted as it
/// is (`Modes.budget`). The caller holds the clock and reports
/// `Answer::TimedOut`.
pub const BUDGET: Duration = Duration::from_secs(20);

/// Why a mode is refused, or `None` (`Modes.faute`). Sites and the shortcut
/// are not checked here: they are the Mac's.
pub fn fault(mode: &Mode) -> Option<String> {
    if trim_spaces(&mode.name).is_empty() {
        return Some("le nom est vide.".to_string());
    }
    if trim_spaces(&mode.symbol).is_empty() {
        return Some("le symbole est vide.".to_string());
    }
    if mode.processing == Processing::Custom && mode.instructions.trim().is_empty() {
        return Some("traitement « personnalise » sans instructions.".to_string());
    }
    let length = mode.instructions.chars().count();
    if length > Mode::MAX_INSTRUCTIONS {
        return Some(format!(
            "instructions de {length} caractères, {} au plus.",
            Mode::MAX_INSTRUCTIONS
        ));
    }
    let apps = &mode.applications;
    if let Some(i) = apps.iter().position(|a| trim_spaces(a).is_empty()) {
        return Some(format!("l'app {} est vide.", i + 1));
    }
    if apps.iter().enumerate().any(|(i, a)| apps[..i].contains(a)) {
        return Some("une app est répétée.".to_string());
    }
    None
}

/// Why a list of modes is refused, or `None`: the checks `Reglages.valider`
/// runs on `modes` and `modeActif`, in its order, sites and shortcuts left out.
pub fn list_fault(modes: &[Mode], active: Option<Uuid>) -> Option<String> {
    if modes.len() > Mode::MAX {
        return Some(format!(
            "« modes » compte {} modes, {} au plus.",
            modes.len(),
            Mode::MAX
        ));
    }
    for (i, mode) in modes.iter().enumerate() {
        if let Some(f) = fault(mode) {
            return Some(format!("« modes » : mode {} ({}) : {f}", i + 1, mode.name));
        }
    }
    if modes
        .iter()
        .enumerate()
        .any(|(i, m)| modes[..i].iter().any(|other| other.id == m.id))
    {
        return Some("« modes » : deux modes portent le même identifiant.".to_string());
    }
    let apps: Vec<&String> = modes.iter().flat_map(|m| &m.applications).collect();
    if let Some(twice) = apps
        .iter()
        .find(|app| apps.iter().filter(|a| a == app).count() > 1)
    {
        return Some(format!(
            "« modes » : l'app « {twice} » active plus d'un mode."
        ));
    }
    if active.is_some_and(|id| !modes.iter().any(|m| m.id == id)) {
        return Some("« modeActif » désigne un mode absent de « modes ».".to_string());
    }
    None
}

/// What is sent to the text model: `instructions` as the system message,
/// `text` as the user's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub instructions: String,
    pub text: String,
}

/// The text to paste, and what went wrong if anything (for the window and
/// the log). An empty `text` means: paste nothing, the selection stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub text: String,
    pub alert: Option<String>,
}

/// First half of `Modes.appliquer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prepared {
    /// No model call: this is the result.
    Done(Applied),
    /// Call the model within `BUDGET`, then give `accept` what came back.
    Ask(Request),
}

/// What came back from the text model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer<'a> {
    Text(&'a str),
    /// `BUDGET` went by.
    TimedOut,
    /// The model failed; the message goes into the alert.
    Failed(&'a str),
}

/// What to do with the recognised `text` in this mode. `language` is the
/// code of the dictation ("fr"); `limit` is what the engine reads at once
/// (`text_models::Engine::limit`): a longer text is cut there on the end of
/// a word, as every single-call request of the Mac.
pub fn prepare(
    mode: &Mode,
    text: &str,
    language: &str,
    context: Option<&DictationContext>,
    limit: usize,
) -> Prepared {
    let done = |text: &str, alert: Option<String>| {
        Prepared::Done(Applied {
            text: text.to_string(),
            alert,
        })
    };
    let spoken = text.trim();
    if mode.processing == Processing::Instruction {
        let selection = context
            .and_then(|c| c.selection.as_deref())
            .map(str::trim)
            .unwrap_or_default();
        if selection.is_empty() || spoken.is_empty() {
            return done(text, None);
        }
        let length = selection.chars().count();
        if length > DictationContext::MAX {
            // ponytail: as on the Mac, a longer selection is refused; by
            // chunks if it ever matters.
            return done(
                "",
                Some(format!(
                    "Mode « {} » : sélection de {length} caractères, {} au plus, {UNTOUCHED}",
                    mode.name,
                    DictationContext::MAX
                )),
            );
        }
        return Prepared::Ask(Request {
            instructions: instruction_prompt(spoken),
            text: sent(selection, limit),
        });
    }
    let Some(mut instructions) = mode.processing.instructions(language, &mode.instructions) else {
        return done(text, None);
    };
    if mode.context {
        if let Some(context) = context {
            instructions += &context.instructions();
        }
    }
    if spoken.is_empty() {
        return done(text, None);
    }
    Prepared::Ask(Request {
        instructions,
        text: sent(spoken, limit),
    })
}

/// The text as the Mac sends it (`Resume.transformer`): one segment through
/// the plain text export, cut at `limit`.
fn sent(text: &str, limit: usize) -> String {
    summary::text(&[Segment::new(text, 0, 0)], limit).0
}

const PASTED_RAW: &str = "texte brut collé.";
const UNTOUCHED: &str = "sélection laissée telle quelle.";

/// Second half of `Modes.appliquer`: the answer of the model for the
/// request `prepare` gave, turned into the text to paste. An answer is
/// invalid when nothing is left of it once the thinking block and the
/// blanks are removed; that, a failure or the budget going by give the
/// recognised `text` back, with an alert. For `Processing::Instruction`
/// they give an empty text instead: nothing is pasted, the selection stays.
pub fn accept(mode: &Mode, text: &str, answer: Answer<'_>) -> Applied {
    let (fallback, kept) = if mode.processing == Processing::Instruction {
        ("", UNTOUCHED)
    } else {
        (text, PASTED_RAW)
    };
    let failure = match answer {
        Answer::Text(answer) => {
            let clean = strip_thinking(answer);
            if !clean.is_empty() {
                return Applied {
                    text: clean.to_string(),
                    alert: None,
                };
            }
            "le modèle de texte n'a rien rendu".to_string()
        }
        Answer::TimedOut => format!("le modèle de texte a dépassé {} s", BUDGET.as_secs()),
        Answer::Failed(error) => error.to_string(),
    };
    Applied {
        text: fallback.to_string(),
        alert: Some(format!("Mode « {} » : {failure}, {kept}", mode.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: usize = 12_000;

    fn ask(prepared: Prepared) -> Request {
        match prepared {
            Prepared::Ask(request) => request,
            Prepared::Done(applied) => panic!("no model call: {applied:?}"),
        }
    }

    fn done(prepared: Prepared) -> Applied {
        match prepared {
            Prepared::Done(applied) => applied,
            Prepared::Ask(request) => panic!("model called: {request:?}"),
        }
    }

    fn with(processing: Processing) -> Mode {
        Mode {
            processing,
            ..Mode::new("Essai")
        }
    }

    #[test]
    fn provided_modes() {
        let defaults = Mode::defaults();
        assert_eq!(defaults.len(), 4);
        assert_eq!(defaults[0].processing, Processing::Raw);
        let described: Vec<_> = defaults
            .iter()
            .map(|m| {
                (
                    m.id.to_string(),
                    m.name.as_str(),
                    m.symbol.as_str(),
                    m.tint.as_str(),
                    m.processing,
                )
            })
            .collect();
        assert_eq!(
            described,
            [
                (
                    "00000001-0000-4000-8000-000000000000".to_string(),
                    "Voix brute",
                    "mic",
                    "gris",
                    Processing::Raw
                ),
                (
                    "00000002-0000-4000-8000-000000000000".to_string(),
                    "Message",
                    "bubble.left",
                    "bleu",
                    Processing::Message
                ),
                (
                    "00000003-0000-4000-8000-000000000000".to_string(),
                    "Courriel",
                    "envelope",
                    "indigo",
                    Processing::Email
                ),
                (
                    "00000004-0000-4000-8000-000000000000".to_string(),
                    "Note",
                    "note.text",
                    "orange",
                    Processing::Note
                ),
            ]
        );
        assert_eq!(
            Mode::defaults(),
            defaults,
            "fixed identifiers from one call to the next"
        );
        assert!(defaults.iter().all(|m| fault(m).is_none()));
    }

    #[test]
    fn labels_and_raw_values() {
        let raw: Vec<&str> = Processing::ALL.iter().map(|p| p.as_str()).collect();
        assert_eq!(
            raw,
            [
                "brut",
                "nettoyage",
                "message",
                "courriel",
                "note",
                "personnalise",
                "consigne"
            ]
        );
        for p in Processing::ALL {
            assert_eq!(
                serde_json::to_string(&p).unwrap(),
                format!("\"{}\"", p.as_str())
            );
            assert!(!p.label().is_empty() && !p.explanation().is_empty());
        }
        assert_eq!(Processing::Custom.label(), "Instructions à moi");
        assert_eq!(Processing::Instruction.label(), "Consigne sur la sélection");
    }

    /// The resolution cases of `Modes.verifier`, without the sites.
    #[test]
    fn resolves_app_then_active_then_first() {
        let defaults = Mode::defaults();
        let mail = Mode {
            processing: Processing::Email,
            applications: vec!["com.apple.mail".to_string()],
            ..Mode::new("Courriel")
        };
        let modes = [defaults[0].clone(), mail.clone()];
        let id = |m: Option<&Mode>| m.map(|m| m.id);
        assert_eq!(
            id(resolve(
                &modes,
                Some(defaults[0].id),
                Some("com.apple.mail")
            )),
            Some(mail.id)
        );
        assert_eq!(
            id(resolve(
                &modes,
                Some(defaults[0].id),
                Some("com.apple.Safari")
            )),
            Some(defaults[0].id)
        );
        assert_eq!(id(resolve(&modes, Some(mail.id), None)), Some(mail.id));
        assert_eq!(id(resolve(&modes, None, None)), Some(defaults[0].id));
        assert_eq!(resolve(&[], None, None), None);
    }

    #[test]
    fn a_site_never_switches_a_mode_on() {
        let defaults = Mode::defaults();
        let site = Mode {
            sites: vec!["gmail.com".to_string()],
            ..with(Processing::Email)
        };
        let modes = [defaults[0].clone(), site.clone()];
        assert_eq!(
            resolve(&modes, Some(defaults[0].id), Some("gmail.com")).map(|m| m.id),
            Some(defaults[0].id)
        );
        // Whatever the Mac wrote there is neither checked nor lost.
        let odd = Mode {
            sites: vec!["about:blank".to_string()],
            ..Mode::new("a")
        };
        assert_eq!(fault(&odd), None);
    }

    #[test]
    fn next_mode_loops() {
        let defaults = Mode::defaults();
        let other = Mode::new("Autre");
        let modes = [defaults[0].clone(), other.clone()];
        assert_eq!(
            next(&modes, Some(defaults[0].id)).map(|m| m.id),
            Some(other.id)
        );
        assert_eq!(
            next(&modes, Some(other.id)).map(|m| m.id),
            Some(defaults[0].id)
        );
        // Unknown or no active mode: the Mac starts from the last, so the first comes.
        assert_eq!(next(&modes, None).map(|m| m.id), Some(defaults[0].id));
        assert_eq!(
            next(&modes, Some(Uuid::new_v4())).map(|m| m.id),
            Some(defaults[0].id)
        );
        assert_eq!(next(&[], None), None);
    }

    #[test]
    fn exact_instructions() {
        const COMMON_FR: &str = " Réponds en français. Rends le texte seul, sans introduction, sans commentaire et sans guillemets autour. N'invente rien qui ne soit pas dit.";
        assert_eq!(Processing::Raw.instructions("fr", "x"), None);
        assert_eq!(Processing::Instruction.instructions("fr", "x"), None);
        assert_eq!(
            Processing::Cleanup.instructions("fr", ""),
            Some(format!("Tu remets en forme un texte dicté à la voix. Remets la ponctuation et les majuscules, retire les hésitations (euh, hum), les répétitions et les faux départs. Garde les mots et l'ordre d'origine : tu ne reformules pas.{COMMON_FR}"))
        );
        assert_eq!(
            Processing::Message.instructions("fr", ""),
            Some(format!("Tu remets en forme un texte dicté à la voix pour en faire un message prêt à envoyer. Phrases courtes, ponctuation correcte, hésitations retirées. Garde le ton et le niveau de langue.{COMMON_FR}"))
        );
        assert_eq!(
            Processing::Email.instructions("en", ""),
            Some("Tu remets en forme un texte dicté à la voix pour en faire un courriel : formule d'appel, corps en paragraphes courts, formule de politesse. Garde le niveau de langue dicté. Réponds en anglais. Rends le texte seul, sans introduction, sans commentaire et sans guillemets autour. N'invente rien qui ne soit pas dit.".to_string())
        );
        assert_eq!(
            Processing::Note.instructions("fr", ""),
            Some(format!("Tu remets en forme un texte dicté à la voix pour en faire une note structurée. Écris chaque idée en une puce courte. Regroupe à la fin les décisions et les actions, s'il y en a.{COMMON_FR}"))
        );
        assert_eq!(
            Processing::Custom.instructions("fr", " En majuscules "),
            Some(format!("En majuscules{COMMON_FR}"))
        );
        assert_eq!(Processing::Custom.instructions("fr", "  "), None);
        assert_eq!(
            instruction_prompt("plus court"),
            "Tu transformes un texte selon une consigne dictée à la voix. Consigne : « plus court ». Applique-la au texte donné. Rends le texte transformé seul, sans introduction, sans commentaire et sans guillemets autour. Garde la langue du texte, sauf si la consigne en demande une autre."
        );
    }

    /// The application cases of `Modes.verifier`.
    #[test]
    fn raw_text_never_calls_the_model() {
        let defaults = Mode::defaults();
        assert_eq!(
            done(prepare(&defaults[0], "bonjour", "fr", None, LIMIT)),
            Applied {
                text: "bonjour".to_string(),
                alert: None
            }
        );
        // Custom mode without instructions: raw text, no alert.
        let empty = with(Processing::Custom);
        assert_eq!(
            done(prepare(&empty, "bonjour", "fr", None, LIMIT)).alert,
            None
        );
        // Nothing dictated: nothing to shape.
        assert_eq!(
            done(prepare(&defaults[1], "  ", "fr", None, LIMIT)).text,
            "  "
        );
    }

    #[test]
    fn shapes_the_dictation() {
        let message = &Mode::defaults()[1];
        let request = ask(prepare(message, " bonjour euh ça va\n", "fr", None, LIMIT));
        assert!(
            request.instructions.contains("message") && request.instructions.contains("français")
        );
        assert_eq!(request.text, "bonjour euh ça va\n");
        assert_eq!(
            accept(
                message,
                "bonjour euh ça va",
                Answer::Text(" Bonjour, ça va ? \n")
            ),
            Applied {
                text: "Bonjour, ça va ?".to_string(),
                alert: None
            }
        );
        // A thinking block is not pasted.
        assert_eq!(
            accept(
                message,
                "bonjour",
                Answer::Text("<think>il salue</think>\nBonjour.")
            )
            .text,
            "Bonjour."
        );
    }

    #[test]
    fn falls_back_on_the_raw_text() {
        let message = &Mode::defaults()[1];
        assert_eq!(
            accept(message, "bonjour", Answer::Text("   ")),
            Applied {
                text: "bonjour".to_string(),
                alert: Some(
                    "Mode « Message » : le modèle de texte n'a rien rendu, texte brut collé."
                        .to_string()
                ),
            }
        );
        assert_eq!(
            accept(message, "bonjour", Answer::Text("<think>sans fin")).text,
            "bonjour"
        );
        assert_eq!(
            accept(message, "bonjour", Answer::TimedOut),
            Applied {
                text: "bonjour".to_string(),
                alert: Some(
                    "Mode « Message » : le modèle de texte a dépassé 20 s, texte brut collé."
                        .to_string()
                ),
            }
        );
        assert_eq!(
            accept(
                message,
                "bonjour",
                Answer::Failed("Apple Intelligence est coupé.")
            ),
            Applied {
                text: "bonjour".to_string(),
                alert: Some(
                    "Mode « Message » : Apple Intelligence est coupé., texte brut collé."
                        .to_string()
                ),
            }
        );
        assert_eq!(BUDGET, Duration::from_secs(20));
    }

    #[test]
    fn long_dictation_is_cut_on_a_word() {
        let message = &Mode::defaults()[1];
        let long = "mot ".repeat(100);
        let request = ask(prepare(message, &long, "fr", None, 22));
        assert_eq!(request.text, "mot mot mot mot mot");
    }

    #[test]
    fn instruction_on_the_selection() {
        let mode = Mode {
            processing: Processing::Instruction,
            ..Mode::new("Consigne")
        };
        let selected = |s: &str| DictationContext {
            selection: Some(s.to_string()),
            ..Default::default()
        };
        let request = ask(prepare(
            &mode,
            "plus court",
            "fr",
            Some(&selected("Un très long texte.")),
            LIMIT,
        ));
        assert!(request.instructions.contains("« plus court »"));
        assert_eq!(request.text, "Un très long texte.\n");
        assert_eq!(
            accept(&mode, "plus court", Answer::Text(" Texte court. ")),
            Applied {
                text: "Texte court.".to_string(),
                alert: None
            }
        );
        // Without a selection: the dictation is pasted as it is.
        let app_only = DictationContext {
            app: Some("Notes".to_string()),
            ..Default::default()
        };
        assert_eq!(
            done(prepare(&mode, "bonjour", "fr", Some(&app_only), LIMIT)),
            Applied {
                text: "bonjour".to_string(),
                alert: None
            }
        );
        assert_eq!(
            done(prepare(&mode, "bonjour", "fr", None, LIMIT)).text,
            "bonjour"
        );
        // Any failure pastes nothing: the selection stays.
        assert_eq!(
            accept(&mode, "plus court", Answer::Failed("Apple Intelligence est coupé.")),
            Applied {
                text: String::new(),
                alert: Some("Mode « Consigne » : Apple Intelligence est coupé., sélection laissée telle quelle.".to_string()),
            }
        );
        assert_eq!(
            accept(&mode, "plus court", Answer::TimedOut).alert.as_deref(),
            Some("Mode « Consigne » : le modèle de texte a dépassé 20 s, sélection laissée telle quelle.")
        );
        assert_eq!(
            accept(&mode, "plus court", Answer::Text(" ")).alert.as_deref(),
            Some("Mode « Consigne » : le modèle de texte n'a rien rendu, sélection laissée telle quelle.")
        );
        // A selection too long is refused, nothing to paste.
        let long = selected(&"a".repeat(DictationContext::MAX + 1));
        assert_eq!(
            done(prepare(&mode, "plus court", "fr", Some(&long), LIMIT)),
            Applied {
                text: String::new(),
                alert: Some("Mode « Consigne » : sélection de 2001 caractères, 2000 au plus, sélection laissée telle quelle.".to_string()),
            }
        );
    }

    #[test]
    fn context_only_when_the_mode_asks() {
        let context = DictationContext {
            app: Some("Mail".to_string()),
            selection: Some("le devis de janvier".to_string()),
            clipboard: Some("12 000 €".to_string()),
        };
        let mut message = Mode::defaults()[1].clone();
        let without = ask(prepare(
            &message,
            "tu confirmes",
            "fr",
            Some(&context),
            LIMIT,
        ));
        assert!(!without.instructions.contains("Mail"));
        message.context = true;
        let with_context = ask(prepare(
            &message,
            "tu confirmes",
            "fr",
            Some(&context),
            LIMIT,
        ));
        assert_eq!(
            with_context.instructions,
            without.instructions.clone()
                + "\n\nContexte, pour t'aider seulement : n'en recopie rien, réponds uniquement à partir de la dictée.\nApp au premier plan : Mail.\nTexte sélectionné dans cette app :\nle devis de janvier\nPresse-papiers :\n12 000 €"
        );
        assert_eq!(
            ask(prepare(&message, "tu confirmes", "fr", None, LIMIT)),
            without
        );

        assert!(DictationContext::default().is_empty() && !context.is_empty());
        assert_eq!(DictationContext::default().instructions(), "");
        let cut = DictationContext::cut(Some(&"a".repeat(DictationContext::MAX + 10)));
        assert_eq!(
            cut.map(|c| c.chars().count()),
            Some(DictationContext::MAX + 1)
        );
        assert_eq!(DictationContext::cut(Some("  ")), None);
        assert_eq!(DictationContext::cut(None), None);
    }

    /// The validation cases of `Modes.verifier`, sites and shortcut left out.
    #[test]
    fn refuses_a_faulty_mode() {
        let has = |mode: Mode, part: &str| fault(&mode).is_some_and(|f| f.contains(part));
        assert_eq!(fault(&Mode::new(" ")).as_deref(), Some("le nom est vide."));
        assert!(has(
            Mode {
                symbol: String::new(),
                ..Mode::new("a")
            },
            "symbole"
        ));
        assert_eq!(
            fault(&Mode {
                processing: Processing::Custom,
                ..Mode::new("a")
            })
            .as_deref(),
            Some("traitement « personnalise » sans instructions.")
        );
        let twice = vec!["x".to_string(), "x".to_string()];
        assert!(has(
            Mode {
                applications: twice,
                ..Mode::new("a")
            },
            "répétée"
        ));
        assert_eq!(
            fault(&Mode {
                applications: vec!["x".to_string(), " ".to_string()],
                ..Mode::new("a")
            })
            .as_deref(),
            Some("l'app 2 est vide.")
        );
        assert_eq!(
            fault(&Mode {
                instructions: "x".repeat(Mode::MAX_INSTRUCTIONS + 1),
                ..Mode::new("a")
            })
            .as_deref(),
            Some("instructions de 2001 caractères, 2000 au plus.")
        );
    }

    /// The mode cases of `Reglages.verifier`.
    #[test]
    fn reads_the_settings_of_the_mac() {
        // A file from before the modes: the provided ones, none active.
        let old: ModeSettings = serde_json::from_str(r#"{"langue":"fr","touche":61}"#).unwrap();
        assert_eq!(old, ModeSettings::default());
        assert_eq!(old.fault(), None);
        assert_eq!(
            old.resolve(None).map(|m| m.processing),
            Some(Processing::Raw)
        );

        let one: ModeSettings = serde_json::from_str(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":"Mail","traitement":"courriel","applications":["com.apple.mail"]}]}"#,
        )
        .unwrap();
        assert_eq!(one.modes.len(), 1);
        assert_eq!(
            one.resolve(Some("com.apple.mail")).map(|m| m.name.as_str()),
            Some("Mail")
        );
        assert_eq!(
            (one.modes[0].symbol.as_str(), one.modes[0].tint.as_str()),
            ("mic", "bleu")
        );

        let refused = |json: &str, part: &str| {
            let fault = serde_json::from_str::<ModeSettings>(json).unwrap().fault();
            assert!(
                fault.as_deref().is_some_and(|f| f.contains(part)),
                "{fault:?}"
            );
        };
        refused(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":" "}]}"#,
            "mode 1 ( ) : le nom est vide.",
        );
        refused(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":"a","traitement":"personnalise"}]}"#,
            "sans instructions",
        );
        refused(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":"a"},{"id":"00000001-0000-4000-8000-000000000000","nom":"b"}]}"#,
            "deux modes portent le même identifiant",
        );
        refused(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":"a","applications":["x"]},{"id":"00000002-0000-4000-8000-000000000000","nom":"b","applications":["x"]}]}"#,
            "l'app « x » active plus d'un mode",
        );
        refused(
            r#"{"modeActif":"00000009-0000-4000-8000-000000000000"}"#,
            "« modeActif » désigne un mode absent",
        );
        let many = ModeSettings {
            modes: (0..=Mode::MAX)
                .map(|i| Mode::new(format!("m{i}")))
                .collect(),
            active: None,
        };
        assert_eq!(
            many.fault().as_deref(),
            Some("« modes » compte 51 modes, 50 au plus.")
        );

        // An unknown processing or a mode without a name fails, as on the Mac.
        assert!(serde_json::from_str::<ModeSettings>(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000","nom":"a","traitement":"poeme"}]}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ModeSettings>(
            r#"{"modes":[{"id":"00000001-0000-4000-8000-000000000000"}]}"#
        )
        .is_err());
    }

    /// A modes file as the Mac writes it (sorted keys, uppercase UUID, site
    /// and shortcut included) goes through unchanged.
    #[test]
    fn round_trip_of_a_mac_file() {
        let mac = r#"{"modeActif":"00000002-0000-4000-8000-000000000000","modes":[{"applications":[],"contexte":false,"id":"00000001-0000-4000-8000-000000000000","instructions":"","nom":"Voix brute","sites":[],"symbole":"mic","teinte":"gris","traitement":"brut"},{"applications":["com.apple.mail"],"combinaison":{"modificateurs":["option","commande"],"touche":41},"contexte":true,"id":"00000002-0000-4000-8000-000000000000","instructions":"Réponds en vers.","nom":"Gmail","sites":["gmail.com"],"symbole":"envelope","teinte":"indigo","traitement":"personnalise"},{"applications":[],"contexte":false,"id":"A1B2C3D4-0000-4000-8000-00000000ABCD","instructions":"","nom":"Consigne","sites":[],"symbole":"wand.and.stars","teinte":"orange","traitement":"consigne"}]}"#;
        let read: ModeSettings = serde_json::from_str(mac).unwrap();
        assert_eq!(read.fault(), None);
        assert_eq!(read.modes.len(), 3);
        assert_eq!(read.active, Some(read.modes[1].id));
        assert_eq!(read.modes[1].sites, ["gmail.com"]);
        assert_eq!(
            read.modes[1].shortcut,
            Some(Shortcut {
                key: 41,
                modifiers: vec![Modifier::Option, Modifier::Command]
            })
        );
        assert_eq!(read.modes[2].processing, Processing::Instruction);
        assert_eq!(read.next().map(|m| m.name.as_str()), Some("Consigne"));

        let written = serde_json::to_string(&read).unwrap();
        let (ours, theirs): (serde_json::Value, serde_json::Value) = (
            serde_json::from_str(&written).unwrap(),
            serde_json::from_str(mac).unwrap(),
        );
        assert_eq!(ours, theirs);
        assert!(
            written.contains("A1B2C3D4-0000-4000-8000-00000000ABCD"),
            "uppercase UUID"
        );
        assert_eq!(
            serde_json::from_str::<ModeSettings>(&written).unwrap(),
            read
        );

        // The provided modes written here read back the same.
        let ours = serde_json::to_string(&ModeSettings::default()).unwrap();
        assert!(!ours.contains("modeActif") && !ours.contains("combinaison"));
        assert_eq!(
            serde_json::from_str::<ModeSettings>(&ours).unwrap(),
            ModeSettings::default()
        );
    }
}
