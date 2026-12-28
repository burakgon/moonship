# Samples

What `samples.rs` has drawn, each under its name. A viewer of Markdown that
draws Mermaid and formulas itself shows what each should look like.

## flow-01-plain

```mermaid
flowchart LR
  App --> Core
  Core --> Keeper
  Keeper --> Terminals
```

## flow-02-decision

```mermaid
flowchart TD
    A[Start] --> B{Is it valid?}
    B -->|Yes| C[Save the record]
    B -->|No| D[Show an error]
    D --> A
    C --> E([Done])
```

## flow-03-subgraphs

```mermaid
graph TB
    subgraph Client
        UI[Window] --> State[(State)]
    end
    subgraph Server["Server side"]
        API[HTTP API] --> DB[(PostgreSQL)]
        API --> Cache[(Redis)]
    end
    UI -->|REST| API
    API -.->|events| UI
```

## flow-04-shapes

```mermaid
flowchart LR
    a[Rectangle] --> b(Rounded)
    b --> c([Stadium])
    c --> d[[Subroutine]]
    d --> e[(Database)]
    e --> f((Circle))
    f --> g>Flag]
    g --> h{Rhombus}
    h --> i{{Hexagon}}
    i --> j[/Parallelogram/]
    j --> k[\Back\]
    k --> l[/Trapezoid\]
    l --> m[\Upside/]
    m --> n(((Double)))
```

## flow-05-edges

```mermaid
flowchart LR
    A --- B
    B -.- C
    C -.-> D
    D ==> E
    E === F
    F --o G
    G --x H
    H <--> I
    I o--o J
    J x--x K
    K ---->|long| L
```

## flow-06-br

```mermaid
flowchart TD
    A["User clicks<br/>Send"] --> B["Gateway<br>checks the token"]
    B --> C{"Token<br/>valid?"}
    C -- yes --> D["Queue #1"]
    C -- no --> E["401 Unauthorized"]
```

## flow-07-styles

```mermaid
flowchart LR
    A[Input]:::blue --> B[Work]
    B --> C[Output]:::green
    classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
    classDef green fill:#dcfce7,stroke:#16a34a,stroke-width:2px
    style B fill:#fff,stroke:#333,stroke-dasharray: 5 5
    linkStyle 0 stroke:#f00,stroke-width:2px
```

## flow-08-selfloop

```mermaid
flowchart LR
    A[Idle] --> B[Poll]
    B --> B
    B -->|found| C[Work]
    C --> A
```

## flow-09-amp

```mermaid
flowchart LR
    a & b --> c & d
    c --> e
    d --> e
```

## flow-10-emoji

```mermaid
flowchart TD
    A[🚀 Deploy] --> B{✅ Tests pass?}
    B -->|yes| C[🎉 Release]
    B -->|no| D[🐛 Fix]
    D --> A
```

## flow-11-turkish

```mermaid
flowchart TD
    A[Kullanıcı girişi] --> B{Şifre doğru mu?}
    B -->|Evet| C[Oturum açılır]
    B -->|Hayır| D[Uyarı gösterilir]
    D --> A
```

## flow-12-title

```mermaid
---
title: Release flow
---
flowchart LR
    build --> test --> sign --> publish
```

## flow-13-init

```mermaid
%%{init: {'theme': 'dark', 'themeVariables': {'primaryColor': '#ff0000'}}}%%
flowchart LR
    build --> test --> sign
```

## flow-14-markdown

```mermaid
flowchart LR
    A["`**Bold** and _italic_ words`"] --> B["`line one
    line two`"]
```

## flow-15-newshapes

```mermaid
flowchart LR
    A@{ shape: cyl, label: "Store" } --> B@{ shape: doc, label: "Report" }
    B --> C@{ shape: diamond, label: "OK?" }
```

## flow-16-nested

```mermaid
flowchart TB
    subgraph cloud [Cloud]
        direction LR
        subgraph vpc [VPC]
            web --> app
        end
        app --> rds[(RDS)]
    end
    user((User)) --> web
```

## flow-17-cycle

```mermaid
flowchart LR
    Plan --> Do --> Check --> Act --> Plan
```

## flow-18-click

```mermaid
flowchart LR
    A[Docs] --> B[Site]
    click A "https://example.com" "Open the docs"
```

## flow-19-long

```mermaid
flowchart TD
    A[This is a rather long sentence that an agent wrote into one single node of the diagram] --> B[Short]
    B --> C[Another long sentence, with commas, a colon: and a (parenthesis) that must wrap somewhere]
```

## flow-20-html

```mermaid
flowchart LR
    A["<b>Bold</b> title<br/><i>small words</i>"] --> B["a < b && c > d"]
```

## flow-21-subgraph-edges

```mermaid
flowchart LR
    subgraph one
        a1 --> a2
    end
    subgraph two
        b1 --> b2
    end
    one --> two
    a2 --> b1
```

## flow-22-icons

```mermaid
flowchart LR
    A[fa:fa-user User] --> B[fa:fa-server Server]
```

## flow-23-curve

```mermaid
%%{init: {"flowchart": {"curve": "stepBefore", "htmlLabels": true}}}%%
flowchart TD
    A --> B
    A --> C
    B --> D
    C --> D
```

## flow-24-disconnected

```mermaid
flowchart TD
    A[Only one node]
```

## seq-01-plain

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Server
    C->>S: GET /users
    S-->>C: 200 OK
```

## seq-02-actor

```mermaid
sequenceDiagram
    actor U as User
    participant W as Window
    participant A as Agent
    U->>W: Types a question
    W->>A: Sends it
    A-->>W: Answers
    W-->>U: Shows the answer
```

## seq-03-alt

```mermaid
sequenceDiagram
    autonumber
    participant App
    participant Auth
    participant DB
    App->>+Auth: login(user, password)
    Auth->>+DB: find user
    DB-->>-Auth: row
    alt password matches
        Auth-->>App: token
    else wrong password
        Auth-->>App: 401
    end
    deactivate Auth
```

## seq-04-loop

```mermaid
sequenceDiagram
    Client->>Server: open
    loop every 30 s
        Client->>Server: ping
        Server-->>Client: pong
    end
    opt closed by hand
        Client-xServer: close
    end
    par to the log
        Server->>Log: write
    and to the metrics
        Server-)Metrics: count
    end
```

## seq-05-notes

```mermaid
sequenceDiagram
    participant A
    participant B
    Note over A,B: They know each other
    A->>B: Hello
    Note right of B: B thinks
    B-->>A: Hi
    Note left of A: Done
```

## seq-06-box

```mermaid
sequenceDiagram
    box Blue Front end
        participant UI
        participant Store
    end
    box Back end
        participant API
    end
    UI->>Store: dispatch
    Store->>API: fetch
    API-->>Store: data
```

## seq-07-create

```mermaid
sequenceDiagram
    participant Main
    create participant Worker
    Main->>Worker: spawn
    Worker-->>Main: ready
    destroy Worker
    Main-xWorker: kill
```

## seq-08-self

```mermaid
sequenceDiagram
    participant S as Scheduler
    participant J as Job
    S->>S: pick the next one
    S->>J: run
    activate J
    J->>J: work
    J-->>S: done
    deactivate J
```

## seq-09-rect

```mermaid
sequenceDiagram
    participant A
    participant B
    rect rgb(230, 240, 255)
        A->>B: inside a box
        B-->>A: answer
    end
    critical connect
        A->>B: connect
    option timeout
        A->>A: log
    end
    break when it fails
        B-->>A: error
    end
```

## seq-10-br

```mermaid
sequenceDiagram
    participant U as User<br/>(phone)
    participant S as Server
    U->>S: POST /login<br/>with a password
    S-->>U: token (JWT)
    U<<->>S: both ways
```

## class-01-plain

```mermaid
classDiagram
    class Animal {
        +String name
        +int age
        +eat() void
    }
    class Dog {
        +bark() void
    }
    Animal <|-- Dog
```

## class-02-relations

```mermaid
classDiagram
    Shape <|-- Circle
    Car *-- Engine
    Pond o-- Duck
    Student --> Course
    A ..> B : uses
    Interface <|.. Impl
    Customer "1" --> "*" Order : places
```

## class-03-generics

```mermaid
classDiagram
    class Repository~T~ {
        <<interface>>
        +find(id: String) T
        +save(item: T) bool
        -List~T~ cache
    }
    class UserRepository {
        #Connection db
        +find(id: String) User
    }
    Repository~T~ <|.. UserRepository : implements
```

## class-04-namespace

```mermaid
classDiagram
    direction LR
    namespace Domain {
        class User
        class Order
    }
    class Service {
        <<service>>
        +run()$
        +stop()*
    }
    User "1" o-- "0..*" Order
    Service ..> User
    note for Service "Runs once a day"
```

## state-01-plain

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Running : start
    Running --> Idle : stop
    Running --> Failed : error
    Failed --> [*]
```

## state-02-composite

```mermaid
stateDiagram-v2
    [*] --> Active
    state Active {
        [*] --> Loading
        Loading --> Ready
        Ready --> Loading : refresh
    }
    Active --> Closed
    Closed --> [*]
```

## state-03-choice

```mermaid
stateDiagram-v2
    state check <<choice>>
    state fork_state <<fork>>
    state join_state <<join>>
    [*] --> check
    check --> fork_state : ok
    check --> Failed : not ok
    fork_state --> A
    fork_state --> B
    A --> join_state
    B --> join_state
    join_state --> [*]
```

## state-04-notes

```mermaid
stateDiagram-v2
    direction LR
    s1 : The first state
    s2 : The second state
    s1 --> s2
    note right of s2 : This one is long lived
    note left of s1
        Several lines
        of words
    end note
```

## state-05-v1

```mermaid
stateDiagram
    [*] --> Still
    Still --> [*]
    Still --> Moving
    Moving --> Still
    Moving --> Crash
    Crash --> [*]
```

## er-01-plain

```mermaid
erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE_ITEM : contains
    CUSTOMER }|..|{ ADDRESS : uses
```

## er-02-attributes

```mermaid
erDiagram
    USER {
        uuid id PK
        string email UK "unique, lower case"
        timestamp created_at
    }
    POST {
        uuid id PK
        uuid user_id FK
        text body
    }
    USER ||--o{ POST : "writes"
```

## er-03-alias

```mermaid
erDiagram
    p[Person] {
        string firstName
        string lastName
    }
    a["Customer Account"] {
        string email
    }
    p ||--o| a : has
```

## gantt-01-plain

```mermaid
gantt
    title Release plan
    dateFormat YYYY-MM-DD
    section Build
    Write the code     :a1, 2026-01-05, 10d
    Review             :after a1, 5d
    section Ship
    Sign and pack      :2026-01-20, 3d
    Publish            :milestone, 2026-01-23, 0d
```

## gantt-02-states

```mermaid
gantt
    title Quarter
    dateFormat  YYYY-MM-DD
    axisFormat  %b %d
    excludes    weekends
    section Core
    Done task       :done,    d1, 2026-01-06, 2026-01-08
    Active task     :active,  d2, 2026-01-09, 3d
    Critical task   :crit,    d3, after d2, 5d
    section Window
    Future task     :         d4, after d3, 5d
```

## gantt-03-hours

```mermaid
gantt
    dateFormat HH:mm
    axisFormat %H:%M
    Boot : 08:00, 15m
    Warm up : 08:15, 30m
    Serve : 08:45, 2h
```

## pie-01-plain

```mermaid
pie title Time spent
    "Reading" : 45
    "Writing" : 30
    "Testing" : 25
```

## pie-02-data

```mermaid
pie showData
    title Languages in the repository
    "Rust" : 81.4
    "Swift" : 10.2
    "Kotlin" : 7.9
    "Shell" : 0.5
```

## git-01-plain

```mermaid
gitGraph
    commit
    commit
    branch develop
    checkout develop
    commit
    commit
    checkout main
    merge develop
    commit
```

## git-02-tags

```mermaid
gitGraph
    commit id: "init"
    commit id: "feature A" tag: "v0.1"
    branch hotfix
    commit id: "fix" type: HIGHLIGHT
    checkout main
    commit id: "bad" type: REVERSE
    merge hotfix tag: "v0.2"
    branch release
    cherry-pick id: "fix"
```

## git-03-lr

```mermaid
gitGraph TB:
    commit
    branch feature/login
    commit
    commit
    checkout main
    commit
    merge feature/login
```

## mind-01-plain

```mermaid
mindmap
  root((Moonship))
    Window
      Mac
      Linux
    Phones
      iPhone
      Android
    Core
```

## mind-02-shapes

```mermaid
mindmap
  root)Idea(
    [Square]
    (Rounded)
    ((Circle))
    ))Bang((
    {{Hexagon}}
    Plain words that are longer than the others
```

## mind-03-icons

```mermaid
mindmap
  root((Plan))
    Research
      ::icon(fa fa-book)
      Papers
    Build
    :::urgent
      Code
```

## time-01-plain

```mermaid
timeline
    title Releases of Orbit
    section 2025
        March : First window : Terminals
        June : Tabs and panes
    section 2026
        January : Chats
                : The phone app
        May : Working copies
```

## time-02-days

```mermaid
timeline
    Pazartesi : Yedekleri<br>denetle : İğne & iplik
    Salı : Uzun bir öğleden sonra süren toplantılar ve notları
    Çarşamba : Sürümü çıkar
```

## journey-01-plain

```mermaid
journey
    title A morning with the window
    section Start
      Open the window: 5: Ada
      Read what came: 3: Ada, Can
    section Work
      Write a message: 4: Ada
      Wait for the tests: 1: Can
```

## quadrant-01-plain

```mermaid
quadrantChart
    title Reach and engagement
    x-axis Low reach --> High reach
    y-axis Low engagement --> High engagement
    quadrant-1 Expand
    quadrant-2 Promote
    quadrant-3 Look again
    quadrant-4 Improve
    Campaign A: [0.3, 0.6]
    Campaign B: [0.45, 0.23]
    Campaign C: [0.57, 0.69]
    Campaign D: [0.78, 0.34]
    Kampanya Ğ: [0.92, 0.94]
```

## xy-01-plain

```mermaid
xychart-beta
    title "Open tasks"
    x-axis [Jan, Feb, Mar, Apr, May, Jun]
    y-axis "Tasks" 0 --> 120
    bar [50, 60, 75, 98, 110, 84]
    line [40, 52, 70, 90, 101, 80]
```

## xy-02-across

```mermaid
xychart-beta horizontal
    x-axis [Yazılım, Tasarım, Destek]
    y-axis 0 --> 40
    bar [32, 14, 21]
```

## requirement-01-plain

```mermaid
requirementDiagram
    requirement login {
      id: 1
      text: A person signs in once.
      risk: high
      verifymethod: test
    }
    functionalRequirement stays {
      id: 1.1
      text: The session stays for 30 days.
      risk: low
      verifymethod: inspection
    }
    element window {
      type: program
      docref: docs/window
    }
    window - satisfies -> login
    login - contains -> stays
```

## c4-01-context

```mermaid
C4Context
    title Orbit and what is around it
    Person(ada, "Ada", "Writes and reads")
    System(orbit, "Orbit", "Keeps the terminals")
    System_Ext(mail, "Mail", "Sends what was asked for")
    Rel(ada, orbit, "Uses", "HTTPS")
    Rel(orbit, mail, "Sends through", "SMTP")
```

## c4-02-containers

```mermaid
C4Container
    Person(ada, "Ada")
    System_Boundary(orbit, "Orbit") {
        Container(window, "Window", "Rust", "Draws what the Core tells")
        Container(core, "Core", "Rust", "Runs the terminals")
        ContainerDb(journal, "Journal", "Files", "What was said")
    }
    Rel(ada, window, "Types")
    Rel(window, core, "Asks", "Unix socket")
    Rel(core, journal, "Writes")
```

## sankey-01-plain

```mermaid
sankey-beta

Coal,Electricity,60
Gas,Electricity,40
Electricity,Homes,55
Electricity,Industry,35
Electricity,Losses,10
```

## block-01-plain

```mermaid
block-beta
    columns 3
    a["Window"] b["Core"] c["Keeper"]
    d["Terminals"]:3
    a --> d
```

## block-02-shapes

```mermaid
block-beta
    columns 5
    ask(("Ask")) space two{"Is it there?"} space yes["Show it"]
    ask --> two
    two -- "yes" --> yes
```

## packet-01-plain

```mermaid
packet-beta
    title UDP packet
    0-15: "Source port"
    16-31: "Destination port"
    32-47: "Length"
    48-63: "Checksum"
    64-95: "Data (variable length)"
```

## kanban-01-plain

```mermaid
kanban
  Todo
    [Write the notes]
    id2[Try it on Linux]@{ ticket: OR-12, assigned: 'Ada', priority: 'High' }
  [In progress]
    id3[Mend the search of every folder that has more than a thousand files]
  id4[Done]
    id5[Ship it]
```

## architecture-01-plain

```mermaid
architecture-beta
    group api(cloud)[API]

    service db(database)[Database] in api
    service disk1(disk)[Storage] in api
    service disk2(disk)[Storage] in api
    service server(server)[Server] in api

    db:L -- R:server
    disk1:T -- B:server
    disk2:T -- B:db
```

## architecture-02-free

```mermaid
architecture-beta
    service db(database)[Database]
    service disk1(disk)[Storage]
    service disk2(disk)[Backup]
    service server(server)[Server]

    db:L -- R:server
    disk1:T -- B:server
    disk2:T -- B:db
```

## radar-01-plain

```mermaid
radar-beta
    title Grades
    axis m["Math"], s["Science"], e["English"]
    axis h["History"], g["Geography"], a["Art"]
    curve ada["Ada"]{85, 90, 80, 70, 75, 90}
    curve can["Can"]{70, 75, 85, 80, 90, 85}
    max 100
    min 0
```

## treemap-01-plain

```mermaid
treemap-beta
"Crates"
    "vt": 22
    "desktop": 38
    "moonship": 240
"Apps"
    "iPhone": 90
    "Android": 110
```

## formula-01-min

```math
w_n = \min(b \cdot 2^{n}, 30)
```

## formula-02-quad

```math
x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
```

## formula-03-sum

```math
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
```

## formula-04-int

```math
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
```

## formula-05-matrix

```math
A = \begin{pmatrix} a & b \\ c & d \end{pmatrix}
```

## formula-06-cases

```math
f(x) = \begin{cases} x^2 & \text{if } x \ge 0 \\ -x & \text{otherwise} \end{cases}
```

## formula-07-align

```math
\begin{aligned} a &= b + c \\ &= d + e + f \end{aligned}
```

## formula-08-greek

```math
\alpha\beta\gamma\delta\epsilon\theta\lambda\mu\pi\sigma\phi\omega\Omega\Sigma
```

## formula-09-bigO

```math
O(n \log n)
```

## formula-10-softmax

```math
\mathrm{softmax}(z)_i = \frac{e^{z_i}}{\sum_{j=1}^{K} e^{z_j}}
```

## formula-11-attn

```math
\text{Attention}(Q,K,V) = \text{softmax}\left(\frac{QK^\top}{\sqrt{d_k}}\right)V
```

## formula-12-lim

```math
\lim_{x \to 0} \frac{\sin x}{x} = 1
```

## formula-13-vec

```math
\vec{F} = m\vec{a},\quad \hat{x},\ \bar{y},\ \dot{z}
```

## formula-14-sets

```math
\forall x \in \mathbb{R},\ \exists y : x < y \land y \notin \emptyset
```

## formula-15-chem

```math
\ce{2H2 + O2 -> 2H2O}
```

## formula-16-color

```math
\color{red}{x} + \textcolor{blue}{y}
```

## formula-17-turkish

```math
\text{hız} = \frac{\text{yol}}{\text{süre}} \quad \text{ığşçöü İĞŞ}
```

## formula-18-binom

```math
\binom{n}{k} = \frac{n!}{k!(n-k)!}
```

## formula-19-over

```math
\overline{AB} \perp \underline{CD}, \overbrace{a+b+c}^{3}, \underbrace{x+y}_{2}
```

## formula-20-maxwell

```math
\nabla \times \mathbf{E} = -\frac{\partial \mathbf{B}}{\partial t}
```

## formula-21-nested

```math
\cfrac{1}{1+\cfrac{1}{1+\cfrac{1}{x}}}
```

## formula-22-prob

```math
P(A \mid B) = \frac{P(B \mid A)\,P(A)}{P(B)}
```

## formula-23-norm

```math
\left\| x \right\|_2 = \sqrt{\sum_i x_i^2}
```

## formula-24-tag

```math
E = mc^2 \tag{1}
```

## formula-25-gather

```math
\begin{gather} a=b \\ c=d \end{gather}
```

## formula-26-align

```math
\begin{align} a&=b \\ c&=d \end{align}
```

## formula-27-dcases

```math
\begin{bmatrix}1&0\\0&1\end{bmatrix}^{-1}
```

## formula-28-big

```math
\Bigg( \bigg[ \Big\{ x \Big\} \bigg] \Bigg)
```

## formula-29-frak

```math
\mathcal{L}\,\mathfrak{g}\,\mathsf{T}\,\mathtt{code}
```

## formula-30-box

```math
\boxed{E=mc^2}
```

## formula-31-cancel

```math
\cancel{x} + \xrightarrow{f} y
```

## formula-32-units

```math
5\,\mathrm{km/h}\ 50\%\ \$5
```

## formula-33-prime

```math
f'(x),\ f''(x),\ x^{\prime}
```

## formula-34-array

```math
\begin{array}{c|c} a & b \\ \hline c & d \end{array}
```

## formula-x1-bad

```math
\frac{1}{
```

## formula-x2-unknown

```math
\notacommand{x}
```

## formula-x3-empty

```math
 
```

## formula-x4-html

```math
\href{https://x.y}{z}
```

## formula-x5-incl

```math
\includegraphics{a.png}
```

## formula-x6-input

```math
\input{/etc/passwd}
```

## formula-x7-def

```math
\def\a{\a\a}\a
```

## formula-x8-newcmd

```math
\newcommand{\x}[1]{#1+#1}\x{\x{\x{2}}}
```
