//! Starting points for new maps.

use crate::import::plain_text;
use crate::model::{Document, Sheet, Structure};

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    structure: Structure,
    theme: &'static str,
    outline: &'static str,
}

impl Template {
    pub fn document(&self) -> Document {
        let mut sheet = Sheet::from_tree(self.name, plain_text(self.outline, self.name));
        sheet.structure = self.structure;
        sheet.theme = self.theme.to_owned();
        Document::from_sheet(sheet)
    }
}

pub static TEMPLATES: [Template; 8] = [
    Template {
        name: "Blank",
        description: "A single central topic",
        structure: Structure::MindMap,
        theme: "aurora",
        outline: "Central Topic",
    },
    Template {
        name: "Brainstorm",
        description: "Collect ideas around one question",
        structure: Structure::MindMap,
        theme: "candy",
        outline: "How might we…?\n\tIdeas\n\t\tObvious\n\t\tBold\n\t\tAbsurd\n\tConstraints\n\t\tTime\n\t\tBudget\n\tInspiration\n\tNext steps",
    },
    Template {
        name: "Project Plan",
        description: "Goals, scope, milestones and risks",
        structure: Structure::LogicRight,
        theme: "aurora",
        outline: "Project\n\tGoals\n\t\tOutcome\n\t\tSuccess metrics\n\tScope\n\t\tIn\n\t\tOut\n\tMilestones\n\t\tDiscovery\n\t\tBuild\n\t\tLaunch\n\tTeam\n\tRisks",
    },
    Template {
        name: "Org Chart",
        description: "Who reports to whom",
        structure: Structure::OrgDown,
        theme: "ocean",
        outline: "CEO\n\tProduct\n\t\tDesign\n\t\tResearch\n\tEngineering\n\t\tPlatform\n\t\tApps\n\tOperations\n\t\tFinance\n\t\tPeople",
    },
    Template {
        name: "Timeline",
        description: "Events in order",
        structure: Structure::Timeline,
        theme: "sunset",
        outline: "Roadmap\n\tQ1\n\t\tResearch\n\t\tPrototype\n\tQ2\n\t\tBeta\n\t\tFeedback\n\tQ3\n\t\tLaunch\n\tQ4\n\t\tGrow\n\t\tReview",
    },
    Template {
        name: "Root Cause",
        description: "Fishbone analysis of a problem",
        structure: Structure::Fishbone,
        theme: "aurora",
        outline: "Problem\n\tPeople\n\t\tTraining\n\t\tWorkload\n\tProcess\n\t\tHandoffs\n\t\tMissing checks\n\tTools\n\t\tOutdated\n\t\tUnreliable\n\tEnvironment\n\t\tNoise\n\t\tDeadlines",
    },
    Template {
        name: "SWOT",
        description: "Strengths, weaknesses, opportunities, threats",
        structure: Structure::MindMap,
        theme: "aurora",
        outline: "SWOT\n\tStrengths\n\t\tWhat we do well\n\tWeaknesses\n\t\tWhat to improve\n\tOpportunities\n\t\tTrends to use\n\tThreats\n\t\tRisks ahead",
    },
    Template {
        name: "Study Notes",
        description: "Break a subject into parts",
        structure: Structure::Brace,
        theme: "paper",
        outline: "Subject\n\tKey concepts\n\t\tDefinition\n\t\tExample\n\tFormulas\n\tOpen questions\n\tSummary",
    },
];
