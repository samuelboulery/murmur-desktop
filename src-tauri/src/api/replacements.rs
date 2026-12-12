//! Import and export of the replacement list as a file (K1). The format is
//! the Mac's (`Remplacements.importer` and `exporter`), see
//! `klythi_core::replacements`. The list itself is `AppSettings::text_replacements`.

use std::io::Read;
use std::path::Path;

use klythi_core::replacements::{self as core, Replacement};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;

use super::{ApiError, ApiErrorCode, ApiResult};
use crate::settings::{self, TextReplacement};

/// What an import did: the rules added to the list, and the lines or rules
/// left out (not a rule, or already in the list under another case or accent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ReplacementsImport {
    pub added: u32,
    pub ignored: u32,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ApiErrorCode::InvalidInput, message)
}

fn io(what: &str, path: &Path, e: std::io::Error) -> ApiError {
    log::error!("replacements {what} {}: {e}", path.display());
    ApiError::new(
        ApiErrorCode::Io,
        format!("Failed to {what} {}: {e}", path.display()),
    )
}

fn absolute_file(path: &str) -> ApiResult<&Path> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(invalid(format!("Not an absolute path: {}", path.display())));
    }
    if path.is_dir() {
        return Err(invalid(format!("{} is a folder", path.display())));
    }
    Ok(path)
}

/// The list after adding the rules of a file, and the report. Nothing is
/// added when the list would pass the Mac's ceiling (`Remplacements.maximum`).
fn merged(
    existing: &[TextReplacement],
    bytes: &[u8],
    name: &str,
) -> ApiResult<(Vec<TextReplacement>, ReplacementsImport)> {
    let read = core::parse_import(bytes, name)
        .map_err(|e| invalid(format!("Import of {name} impossible: {e}")))?;
    let current: Vec<Replacement> = existing
        .iter()
        .map(|r| Replacement::new(&r.from, &r.to))
        .collect();
    let (rules, dropped) = core::merge(&current, &read.rules);
    if rules.len() > core::MAX {
        return Err(invalid(format!(
            "{} rules after the import, {} at most: nothing is added",
            rules.len(),
            core::MAX
        )));
    }
    let added = read.rules.len() - dropped;
    let list = rules
        .into_iter()
        .map(|r| TextReplacement {
            from: r.from,
            to: r.to,
        })
        .collect();
    let report = ReplacementsImport {
        added: added as u32,
        ignored: (dropped + read.invalid.len()) as u32,
    };
    Ok((list, report))
}

/// Adds the rules of a JSON or CSV file to the list and saves it (the Mac
/// asks to save afterwards; here the list is the setting itself). A rule
/// whose spoken word is already there is left out, the existing one wins, as
/// do lines that are not a rule: both are counted in `ignored`.
/// `InvalidInput` for a relative path, a folder, a file over 1 MiB, not
/// UTF-8, bad JSON, or a list that would pass 200 rules (nothing changes
/// then); `Io`.
#[tauri::command]
#[specta::specta]
pub fn import_replacements(app: AppHandle, path: String) -> ApiResult<ReplacementsImport> {
    let path = absolute_file(&path)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| {
            f.take(core::MAX_IMPORT_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|e| io("read", path, e))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut current = settings::get_settings(&app);
    let (list, report) = merged(&current.text_replacements, &bytes, &name)?;
    current.text_replacements = list;
    settings::write_settings(&app, current);
    Ok(report)
}

/// Writes the list to `path`, picked in a save dialog (which asked before
/// replacing), as the Mac's JSON. Returns the number of rules written.
/// `InvalidInput` for a relative path or a folder; `Io`.
#[tauri::command]
#[specta::specta]
pub fn export_replacements(app: AppHandle, path: String) -> ApiResult<u32> {
    let path = absolute_file(&path)?;
    let rules = settings::get_settings(&app).text_replacements;
    write_list(&rules, path)?;
    Ok(rules.len() as u32)
}

fn write_list(rules: &[TextReplacement], path: &Path) -> ApiResult<()> {
    let rules: Vec<Replacement> = rules
        .iter()
        .map(|r| Replacement::new(&r.from, &r.to))
        .collect();
    std::fs::write(path, core::export_json(&rules)).map_err(|e| io("write", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(from: &str, to: &str) -> TextReplacement {
        TextReplacement {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn an_import_adds_the_new_rules_and_counts_what_it_leaves_out() {
        let existing = vec![rule("Alpha", "A")];
        let csv = "de,vers\nalpha,X\nbeta,B\nbroken line only\n";
        let (list, report) = merged(&existing, csv.as_bytes(), "d.csv").unwrap();
        assert_eq!(list, [rule("Alpha", "A"), rule("beta", "B")]);
        // "alpha" is a duplicate, the third line is not a rule.
        assert_eq!(
            report,
            ReplacementsImport {
                added: 1,
                ignored: 2
            }
        );
    }

    #[test]
    fn an_import_past_the_ceiling_adds_nothing() {
        let csv: String = (0..=core::MAX).map(|i| format!("w{i},x\n")).collect();
        let err = merged(&[], csv.as_bytes(), "d.csv").unwrap_err();
        assert_eq!(err.code, ApiErrorCode::InvalidInput);
        assert!(merged(&[], b"\xFF", "d.csv").is_err());
    }

    #[test]
    fn an_export_is_read_back_by_the_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.json");
        let rules = vec![rule("gamma", "G"), rule("delta", "D")];
        write_list(&rules, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (list, report) = merged(&[], &bytes, "list.json").unwrap();
        assert_eq!(list, rules);
        assert_eq!(report.added, 2);
        assert_eq!(
            absolute_file("relative.json").unwrap_err().code,
            ApiErrorCode::InvalidInput
        );
        assert_eq!(
            absolute_file(dir.path().to_str().unwrap())
                .unwrap_err()
                .code,
            ApiErrorCode::InvalidInput
        );
    }
}
