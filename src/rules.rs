//! The rules a failure names. Each is a section of `docs/checks.md`, embedded in the
//! binary: the document and `paula explain` cannot disagree.

use clap::ValueEnum;

use crate::support::markdown;

const DOC: &str = include_str!("../docs/checks.md");

/// Named after its section heading: `paula explain <rule>` takes the kebab-case name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Rule {
    AdrLifecycle,
    AdrFormat,
    AdrBudget,
    DanglingReferences,
    DocumentStructure,
    PrdFormat,
    DocumentBudgets,
    HexagonalBoundaries,
    WebAndDatabaseApart,
    NoCrossFeature,
    UiImportsNoFeature,
    CoreImportsNoFeature,
    GeneratedClientInFeatureApi,
    LocalImportResolves,
    UnitTestsInTheirOwnFile,
    OneIntegrationTestCrate,
    InstrumentSkipsAll,
    NoCatchAllError,
}

impl Rule {
    /// The heading of the rule's section.
    pub fn title(self) -> &'static str {
        match self {
            Self::AdrLifecycle => "ADR lifecycle",
            Self::AdrFormat => "ADR format",
            Self::AdrBudget => "ADR budget",
            Self::DanglingReferences => "Dangling references",
            Self::DocumentStructure => "Document structure",
            Self::PrdFormat => "PRD format",
            Self::DocumentBudgets => "Document budgets",
            Self::HexagonalBoundaries => "Hexagonal boundaries",
            Self::WebAndDatabaseApart => "Web and database apart",
            Self::NoCrossFeature => "No cross feature",
            Self::UiImportsNoFeature => "UI imports no feature",
            Self::CoreImportsNoFeature => "Core imports no feature",
            Self::GeneratedClientInFeatureApi => "Generated client in feature api",
            Self::LocalImportResolves => "Local import resolves",
            Self::UnitTestsInTheirOwnFile => "Unit tests in their own file",
            Self::OneIntegrationTestCrate => "One integration test crate",
            Self::InstrumentSkipsAll => "Instrument skips all",
            Self::NoCatchAllError => "No catch-all error",
        }
    }

    /// What a message and `paula explain` call it: the title, as an anchor.
    pub fn id(self) -> String {
        self.title().to_lowercase().replace(' ', "-")
    }

    /// The why, an example and the fix, in Markdown.
    pub fn text(self) -> String {
        markdown::section(DOC, self.title())
    }

    /// The three parts of [`Self::text`]: the why, the example, the fix.
    pub fn parts(self) -> [String; 3] {
        let text = self.text();
        let (why, rest) = text.split_once("\n### Example\n").unwrap_or((&text, ""));
        let (example, fix) = rest.split_once("\n### Fix\n").unwrap_or((rest, ""));
        [why, example, fix].map(|part| part.trim().to_owned())
    }
}

#[cfg(test)]
mod tests;
