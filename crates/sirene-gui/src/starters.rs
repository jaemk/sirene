//! The documents of File > New Diagram: a small diagram of each type to start from (WYSIWY-7).

/// A document to start from: its name in the menu, and its text.
pub(crate) type Starter = (&'static str, &'static str);

/// The Mermaid types used most.
pub(crate) const MERMAID: &[Starter] = &[
    (
        "Flowchart",
        "flowchart TD
    A[Start] --> B{Ready?}
    B -->|yes| C[Go]
    B -->|no| D[Prepare]
    D --> B
",
    ),
    (
        "Sequence",
        "sequenceDiagram
    participant C as Client
    participant S as Server
    C->>S: Request
    S-->>C: Response
",
    ),
    (
        "Class",
        "classDiagram
    class Animal {
        +String name
        +speak() void
    }
    class Dog {
        +fetch() void
    }
    Animal <|-- Dog
",
    ),
    (
        "State",
        "stateDiagram-v2
    [*] --> Idle
    Idle --> Running : start
    Running --> Idle : stop
    Running --> [*] : quit
",
    ),
    (
        "Entity Relationship",
        "erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE : contains
    ORDER {
        int id PK
        date placed
    }
",
    ),
    (
        "Mindmap",
        "mindmap
    Topic
        First
            Detail
        Second
        Third
",
    ),
    (
        "Timeline",
        "timeline
    title Releases
    Spring : Alpha : Beta
    Summer : Version 1
    Autumn : Version 2
",
    ),
    (
        "Gantt",
        "gantt
    title Plan
    dateFormat YYYY-MM-DD
    section Build
        Design : design, 2026-01-05, 5d
        Code : code, after design, 10d
    section Ship
        Release : milestone, after code, 0d
",
    ),
    (
        "Git Graph",
        "gitGraph
    commit
    branch feature
    commit
    commit
    checkout main
    merge feature
    commit
",
    ),
    (
        "Pie",
        "pie title Time
    \"Code\" : 50
    \"Review\" : 30
    \"Meetings\" : 20
",
    ),
];

/// The other Mermaid types.
pub(crate) const MORE_MERMAID: &[Starter] = &[
    (
        "Architecture",
        "architecture-beta
    group cloud(cloud)[Cloud]
    service web(server)[Web] in cloud
    service db(database)[Database] in cloud
    web:R --> L:db
",
    ),
    (
        "Block",
        "block-beta
    columns 3
    a[\"Input\"] b[\"Process\"] c[\"Output\"]
    a --> b
    b --> c
",
    ),
    (
        "C4",
        "C4Context
    title System context
    Person(user, \"User\")
    System(app, \"App\", \"What is built\")
    System_Ext(mail, \"Mail\")
    Rel(user, app, \"Uses\")
    Rel(app, mail, \"Sends with\")
",
    ),
    (
        "Kanban",
        "kanban
    todo[To do]
        docs[Write the docs]
    doing[In progress]
        bug[Fix the bug]
    done[Done]
        plan[Plan]
",
    ),
    (
        "Packet",
        "packet-beta
    0-15: \"Source port\"
    16-31: \"Destination port\"
    32-63: \"Sequence number\"
",
    ),
    (
        "Quadrant",
        "quadrantChart
    title Priorities
    x-axis Low effort --> High effort
    y-axis Low value --> High value
    quadrant-1 Plan
    quadrant-2 Do first
    quadrant-3 Fill in
    quadrant-4 Avoid
    Search: [0.3, 0.8]
    Themes: [0.7, 0.4]
",
    ),
    (
        "Radar",
        "radar-beta
    title Models
    axis speed[\"Speed\"], power[\"Power\"], range[\"Range\"], price[\"Price\"]
    curve a[\"First\"]{80, 60, 70, 40}
    curve b[\"Second\"]{50, 90, 40, 70}
    max 100
",
    ),
    (
        "Requirement",
        "requirementDiagram
    requirement login {
        id: 1
        text: Users sign in
        risk: low
        verifymethod: test
    }
    element page {
        type: component
    }
    page - satisfies -> login
",
    ),
    (
        "Sankey",
        "sankey-beta
Visits,Signups,30
Visits,Left,70
Signups,Paid,10
Signups,Free,20
",
    ),
    (
        "Treemap",
        "treemap-beta
    \"Disk\"
        \"Photos\": 40
        \"Music\": 25
        \"System\": 15
",
    ),
    (
        "User Journey",
        "journey
    title Buying a ticket
    section Find
        Search: 4: Visitor
        Compare: 2: Visitor
    section Buy
        Pay: 3: Visitor, Clerk
",
    ),
    (
        "XY Chart",
        "xychart-beta
    title \"Sales\"
    x-axis [Jan, Feb, Mar, Apr]
    y-axis \"Units\" 0 --> 100
    bar [30, 45, 60, 80]
    line [30, 45, 60, 80]
",
    ),
];

pub(crate) const PLANTUML: &[Starter] = &[
    (
        "Sequence",
        "@startuml
participant Client
participant Server
Client -> Server : Request
Server --> Client : Response
@enduml
",
    ),
    (
        "Class",
        "@startuml
class Animal {
  +name : String
  +speak()
}
class Dog {
  +fetch()
}
Animal <|-- Dog
@enduml
",
    ),
    (
        "Component",
        "@startuml
package Backend {
  component API
  database Store
}
component Web
Web --> API : HTTP
API --> Store
@enduml
",
    ),
    (
        "Deployment",
        "@startuml
node Server {
  artifact App
}
database Database
cloud Mail
App --> Database
App --> Mail
@enduml
",
    ),
    (
        "Use Case",
        "@startuml
left to right direction
actor User
rectangle Shop {
  usecase Browse
  usecase Buy
}
User --> Browse
User --> Buy
@enduml
",
    ),
    (
        "Activity",
        "@startuml
start
:Read the request;
if (Valid?) then (yes)
  :Save it;
else (no)
  :Report the error;
endif
stop
@enduml
",
    ),
    (
        "State",
        "@startuml
[*] --> Idle
Idle --> Running : start
Running --> Idle : stop
Running --> [*] : quit
@enduml
",
    ),
    (
        "Object",
        "@startuml
object order {
  id = 7
}
object customer {
  name = \"Ada\"
}
customer --> order
@enduml
",
    ),
    (
        "Timing",
        "@startuml
robust \"Browser\" as B
concise \"User\" as U
@0
U is Idle
B is Idle
@100
U is Waiting
B is Loading
@300
U is Reading
B is Idle
@enduml
",
    ),
    (
        "Mindmap",
        "@startmindmap
* Topic
** First
*** Detail
** Second
left side
** Third
@endmindmap
",
    ),
    (
        "Work Breakdown",
        "@startwbs
* Project
** Design
*** Sketch
** Build
*** Code
*** Test
@endwbs
",
    ),
    (
        "Gantt",
        "@startgantt
Project starts 2026-01-05
[Design] requires 5 days
[Code] requires 10 days
[Code] starts at [Design]'s end
@endgantt
",
    ),
    (
        "JSON",
        "@startjson
{
  \"name\": \"sirene\",
  \"tags\": [\"diagram\", \"text\"],
  \"size\": {\"width\": 800, \"height\": 600}
}
@endjson
",
    ),
];

pub(crate) const DOT: Starter = (
    "Graphviz DOT",
    "digraph {
    node [shape=box]
    parse -> layout -> draw
    parse -> check
    check -> draw
}
",
);

#[cfg(test)]
mod tests {
    use sirene_core::ascii::Options;
    use sirene_core::diagram::{self, Kind, Lang};

    use super::*;

    /// Each document is of the type its menu says and is drawn without a problem.
    #[test]
    fn starters_are_drawn() {
        let mermaid = MERMAID.iter().chain(MORE_MERMAID);
        let mut kinds = Vec::new();
        let all = (mermaid.map(|s| (s, Lang::Mermaid)))
            .chain(PLANTUML.iter().map(|s| (s, Lang::PlantUml)))
            .chain([(&DOT, Lang::Dot)]);
        for ((name, source), lang) in all {
            let kind = Kind::of(source);
            assert_eq!(kind.lang(), lang, "{name}");
            if lang == Lang::Mermaid {
                // Its type's name is the menu's, give or take a word.
                assert!(!kinds.contains(&kind), "two of {kind}");
                kinds.push(kind);
                let first = name.split(' ').next().unwrap().to_lowercase();
                let named = kind.name().to_lowercase();
                assert!(
                    named.contains(&first) || kind == Kind::Er || kind == Kind::Journey,
                    "{name}: {named}"
                );
            }
            let lowered = diagram::lower(source);
            assert!(
                lowered.diagnostics.is_empty(),
                "{name}: {:?}",
                lowered.diagnostics
            );
            let drawn = lowered.ascii(&Options::UNICODE).unwrap();
            assert!(drawn.lines().count() > 2, "{name}: {drawn}");
        }
    }
}
