//! What the text model does with a meeting for `api::voices` (workstream P2):
//! the summary templates, the title, a question on one project and a
//! question to all the meetings (`Traitements.swift`, `Reunions.swift`).
//!
//! Every rule is the core's (`murmur_core::summary`, `murmur_core::questions`).
//! The functions here take the library and the model as arguments, so a
//! test swaps the model for a closure.

use murmur_core::summary::Template;

use super::voices::SummaryTemplate;

/// The six templates of the Mac, in the order of its menus.
pub fn templates() -> Vec<SummaryTemplate> {
    Template::ALL
        .into_iter()
        .map(|t| SummaryTemplate {
            id: t.as_str().to_string(),
            name: t.name().to_string(),
            parts: t.parts().iter().map(|p| p.to_string()).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_templates_come_in_the_order_of_the_menus() {
        let all = templates();
        let ids: Vec<&str> = all.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "general",
                "decisions",
                "equipe",
                "entretien",
                "cours",
                "perso"
            ]
        );
        assert_eq!(all[1].name, "Compte rendu et actions");
        assert_eq!(
            all[1].parts,
            ["En bref", "Sujets abordés", "Décisions", "Actions"]
        );
        assert!(all[0].parts.is_empty() && all[5].parts.is_empty());
    }
}
