//! Starting points for new maps and diagrams.

use crate::diagram::Kind;
use crate::import::plain_text;
use crate::mermaid::Chart;
use crate::model::{Document, Sheet, Structure};

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    start: Start,
    theme: &'static str,
    outline: &'static str,
}

/// Maps have an outline, diagrams a Mermaid text.
enum Start {
    Map(Structure),
    Diagram(Kind),
}

impl Template {
    pub fn document(&self) -> Document {
        let mut sheet = match self.start {
            Start::Map(structure) => {
                let mut sheet = Sheet::from_tree(self.name, plain_text(self.outline, self.name));
                sheet.structure = structure;
                sheet
            }
            Start::Diagram(kind) => {
                let mut sheet = Sheet::new_diagram(self.name, kind);
                // A test reads them all.
                let chart = Chart::read(self.outline);
                chart.unwrap_or_default().apply(&mut sheet);
                sheet
            }
        };
        sheet.theme = self.theme.to_owned();
        Document::from_sheet(sheet)
    }
}

pub static TEMPLATES: [Template; 15] = [
    Template {
        name: "Blank",
        description: "A single central topic",
        start: Start::Map(Structure::MindMap),
        theme: "aurora",
        outline: "Central Topic",
    },
    Template {
        name: "Brainstorm",
        description: "Collect ideas around one question",
        start: Start::Map(Structure::MindMap),
        theme: "candy",
        outline: "How might we…?\n\tIdeas\n\t\tObvious\n\t\tBold\n\t\tAbsurd\n\tConstraints\n\t\tTime\n\t\tBudget\n\tInspiration\n\tNext steps",
    },
    Template {
        name: "Project Plan",
        description: "Goals, scope, milestones and risks",
        start: Start::Map(Structure::LogicRight),
        theme: "aurora",
        outline: "Project\n\tGoals\n\t\tOutcome\n\t\tSuccess metrics\n\tScope\n\t\tIn\n\t\tOut\n\tMilestones\n\t\tDiscovery\n\t\tBuild\n\t\tLaunch\n\tTeam\n\tRisks",
    },
    Template {
        name: "Org Chart",
        description: "Who reports to whom",
        start: Start::Map(Structure::OrgDown),
        theme: "ocean",
        outline: "CEO\n\tProduct\n\t\tDesign\n\t\tResearch\n\tEngineering\n\t\tPlatform\n\t\tApps\n\tOperations\n\t\tFinance\n\t\tPeople",
    },
    Template {
        name: "Timeline",
        description: "Events in order",
        start: Start::Map(Structure::Timeline),
        theme: "sunset",
        outline: "Roadmap\n\tQ1\n\t\tResearch\n\t\tPrototype\n\tQ2\n\t\tBeta\n\t\tFeedback\n\tQ3\n\t\tLaunch\n\tQ4\n\t\tGrow\n\t\tReview",
    },
    Template {
        name: "Root Cause",
        description: "Fishbone analysis of a problem",
        start: Start::Map(Structure::Fishbone),
        theme: "aurora",
        outline: "Problem\n\tPeople\n\t\tTraining\n\t\tWorkload\n\tProcess\n\t\tHandoffs\n\t\tMissing checks\n\tTools\n\t\tOutdated\n\t\tUnreliable\n\tEnvironment\n\t\tNoise\n\t\tDeadlines",
    },
    Template {
        name: "SWOT",
        description: "Strengths, weaknesses, opportunities, threats",
        start: Start::Map(Structure::MindMap),
        theme: "aurora",
        outline: "SWOT\n\tStrengths\n\t\tWhat we do well\n\tWeaknesses\n\t\tWhat to improve\n\tOpportunities\n\t\tTrends to use\n\tThreats\n\t\tRisks ahead",
    },
    Template {
        name: "Study Notes",
        description: "Break a subject into parts",
        start: Start::Map(Structure::Brace),
        theme: "paper",
        outline: "Subject\n\tKey concepts\n\t\tDefinition\n\t\tExample\n\tFormulas\n\tOpen questions\n\tSummary",
    },
    Template {
        name: "Flowchart",
        description: "Steps and decisions of a process",
        start: Start::Diagram(Kind::Flowchart),
        theme: "aurora",
        outline: r#"flowchart TD
  a(["Start"]) --> b["Collect the facts"]
  b --> c{"Enough to decide?"}
  c -->|No| b
  c -->|Yes| d["Decide"]
  d --> e@{ shape: doc, label: "Write it down" }
  e --> f(["Done"])"#,
    },
    Template {
        name: "Swimlanes",
        description: "Who does what, and when it is handed over",
        start: Start::Diagram(Kind::Flowchart),
        theme: "ocean",
        outline: r#"flowchart TD
  subgraph one["Customer"]
    a(["Has a problem"])
    b["Sends a request"]
    g(["Is happy"])
  end
  subgraph two["Support"]
    c["Reads the request"]
    d{"Known problem?"}
    e["Sends the answer"]
  end
  subgraph three["Engineering"]
    f["Finds a solution"]
  end
  a --> b --> c --> d
  d -->|Yes| e
  d -->|No| f --> e --> g
  class one,two,three lane"#,
    },
    Template {
        name: "Concept Map",
        description: "Ideas and how they are related",
        start: Start::Diagram(Kind::ConceptMap),
        theme: "candy",
        outline: r#"flowchart LR
  a("Sun") -->|gives| b("Light")
  b -->|is needed for| c("Photosynthesis")
  d("Water") -->|is needed for| c
  c -->|makes| e("Sugar")
  c -->|releases| f("Oxygen")
  e -->|feeds| g("Plant growth")"#,
    },
    Template {
        name: "State Diagram",
        description: "What something can be, and what changes it",
        start: Start::Diagram(Kind::State),
        theme: "aurora",
        outline: r#"stateDiagram-v2
  [*] --> Draft
  Draft --> Review : submit
  state decision <<choice>>
  Review --> decision
  decision --> Draft : changes needed
  decision --> Published : approved
  Published --> [*] : archive"#,
    },
    Template {
        name: "Database Diagram",
        description: "Entities, their attributes and relationships",
        start: Start::Diagram(Kind::Entity),
        theme: "ocean",
        outline: r#"erDiagram
  Customer {
    int id PK
    string name
    string email UK
  }
  Order {
    int id PK
    int customer_id FK
    date placed_on
  }
  Line {
    int order_id PK, FK
    int product_id PK, FK
    int quantity
  }
  Product {
    int id PK
    string name
    decimal price "without tax"
  }
  Customer ||--o{ Order : places
  Order ||--|{ Line : contains
  Product ||--o{ Line : "is in""#,
    },
    Template {
        name: "Class Diagram",
        description: "Classes, their members and relations",
        start: Start::Diagram(Kind::Class),
        theme: "aurora",
        outline: r#"classDiagram
  class Payment {
    <<interface>>
    +pay(amount) bool
  }
  class Card {
    -String number
    +pay(amount) bool
  }
  class Cash {
    +pay(amount) bool
  }
  class Order {
    +int id
    +total() decimal
  }
  class Line {
    +int quantity
    +decimal price
  }
  Order --> Payment : paid by
  Card ..|> Payment
  Cash ..|> Payment
  Order "1" *-- "1..*" Line"#,
    },
    Template {
        name: "Sequence Diagram",
        description: "Who sends what to whom, in order",
        start: Start::Diagram(Kind::Sequence),
        theme: "aurora",
        outline: r#"sequenceDiagram
  autonumber
  actor user as Customer
  participant shop as Shop
  participant pay as Payments
  user->>shop: Place order
  activate shop
  shop->>pay: Charge card
  activate pay
  alt Card accepted
    pay-->>shop: Paid
    shop-->>user: Order confirmed
  else Card declined
    pay-->>shop: Refused
    shop-->>user: Ask for another card
  end
  deactivate pay
  deactivate shop
  note right of pay: Keeps no card numbers
  shop-)user: Shipping news"#,
    },
];
