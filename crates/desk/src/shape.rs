//! How the list of threads can look: what is chosen, the looks to begin with,
//! and which choices do something in which list. The looks are herdr-kit's.

use feed::lang::t;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    #[default]
    Threads,
    Projects,
    /// Projects above the threads; a press on one leaves its threads alone.
    Both,
    /// Two parts that scroll apart.
    Split,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    #[default]
    None,
    Status,
    Time,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Line,
    Two,
    #[default]
    Card,
}

/// What stands before a thread or a project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Agent,
    /// The folder of the project, in its colour.
    Folder,
    /// Two letters of the project, in its colour.
    #[default]
    Letters,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Under {
    #[default]
    Threads,
    /// Its checkouts with the threads open in them.
    Trees,
    /// Nothing: a press picks whose threads are listed.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub list: List,
    /// In two parts the threads are the upper one.
    pub threads_first: bool,
    /// In two parts all threads are listed, not only where something goes on.
    pub all_threads: bool,
    pub group: Group,
    pub row: Kind,
    /// Threads where nothing goes on take one line.
    pub calm_line: bool,
    /// What the thread asks or has said, under its title.
    pub words: bool,
    pub sign: Sign,
    pub branch: bool,
    /// Of a project.
    pub mark: Sign,
    pub under: Under,
    /// A thread under its project takes two lines.
    pub nest_two: bool,
    /// Threads under a project at first, 0 for all of them.
    pub few: usize,
    /// One project is unfolded at a time.
    pub one: bool,
    pub count: bool,
    /// Only the projects the person has put in the list.
    pub mine: bool,
    /// Percents: the height of the rows and the size of everything.
    pub high: u32,
    pub scale: u32,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            list: List::Threads,
            threads_first: false,
            all_threads: false,
            group: Group::None,
            row: Kind::Card,
            calm_line: false,
            words: true,
            sign: Sign::Letters,
            branch: true,
            mark: Sign::Folder,
            under: Under::Threads,
            nest_two: false,
            few: 5,
            one: false,
            count: false,
            mine: false,
            high: 100,
            scale: 100,
        }
    }
}

pub const SMALLEST: u32 = 85;
pub const LARGEST: u32 = 130;

impl Shape {
    /// As it is drawn: some choices do not go together.
    pub fn sound(mut self) -> Self {
        // With no list of threads beside them, they have to be under their projects.
        if self.list == List::Projects && self.under == Under::None {
            self.under = Under::Threads;
        }
        // Under its project a thread needs no mark of it.
        if self.list == List::Projects && self.sign != Sign::None {
            self.sign = Sign::Agent;
        }
        self.high = self.high.clamp(50, 200);
        self.scale = self.scale.clamp(SMALLEST, LARGEST);
        self
    }

    /// A press on a project picks whose threads are listed.
    pub fn picks(&self) -> bool {
        self.list == List::Both || self.list == List::Split && self.under == Under::None
    }

    fn threads(&mut self) {
        (self.group, self.row, self.calm_line) = (Group::None, Kind::Two, false);
        (self.words, self.sign, self.branch) = (true, Sign::Agent, true);
    }

    fn projects(&mut self) {
        (self.mark, self.under, self.nest_two) = (Sign::Folder, Under::Threads, false);
        (self.few, self.one, self.count) = (5, false, false);
    }
}

/// A look to begin with. It leaves which projects are listed, the height and
/// the size as they are.
pub struct Ready {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    set: fn(&mut Shape),
}

impl Ready {
    pub fn of(&self, mut shape: Shape) -> Shape {
        (self.set)(&mut shape);
        shape
    }

    pub fn is(&self, shape: &Shape) -> bool {
        self.of(*shape) == *shape
    }
}

pub fn ready() -> [Ready; 7] {
    [
        Ready {
            id: "t3",
            name: "T3 Code",
            about: t(
                "Cards: the project, the thread and its branch",
                "Карточки: проект, тред и его ветка",
            ),
            set: |s| {
                s.threads();
                (s.list, s.row, s.sign) = (List::Threads, Kind::Card, Sign::Letters);
            },
        },
        Ready {
            id: "orca",
            name: "Orca",
            about: t(
                "Projects with branches on top, all threads below",
                "Сверху проекты с ветками, ниже все треды",
            ),
            set: |s| {
                s.threads();
                s.projects();
                (s.list, s.threads_first, s.all_threads) = (List::Split, false, true);
                (s.mark, s.under) = (Sign::Letters, Under::Trees);
            },
        },
        Ready {
            id: "herdr",
            name: "Herdr",
            about: t(
                "Projects on top, agents by urgency below",
                "Сверху проекты, ниже агенты по срочности",
            ),
            set: |s| {
                s.threads();
                s.projects();
                (s.list, s.threads_first, s.all_threads) = (List::Split, false, false);
                (s.row, s.words, s.group) = (Kind::Line, false, Group::Status);
                (s.mark, s.under) = (Sign::Letters, Under::None);
            },
        },
        Ready {
            id: "focus",
            name: t("Attention", "Внимание"),
            about: t(
                "What needs you is on top, the idle ones take one line",
                "Сверху то, что ждёт вас, спокойные – в одну строку",
            ),
            set: |s| {
                s.threads();
                (s.list, s.group, s.calm_line) = (List::Threads, Group::Status, true);
            },
        },
        Ready {
            id: "desk",
            name: t("Desk", "Стол"),
            about: t(
                "Live threads on top, all projects below them",
                "Сверху живые треды, под ними все проекты",
            ),
            set: |s| {
                s.threads();
                s.projects();
                (s.list, s.threads_first, s.all_threads) = (List::Split, true, false);
            },
        },
        Ready {
            id: "tree",
            name: t("Projects", "Проекты"),
            about: t(
                "One tree, threads show what they are busy with",
                "Одно дерево, треды говорят, чем заняты",
            ),
            set: |s| {
                s.projects();
                (s.list, s.sign, s.calm_line) = (List::Projects, Sign::Agent, false);
                (s.words, s.branch, s.nest_two) = (true, true, true);
            },
        },
        Ready {
            id: "dense",
            name: t("Dense", "Плотно"),
            about: t(
                "A line for a thread, fits the most",
                "Одна строка на тред, помещается больше всего",
            ),
            set: |s| {
                s.threads();
                (s.list, s.row) = (List::Threads, Kind::Line);
                (s.words, s.branch) = (false, false);
            },
        },
    ]
}

/// Puts the option of this number into the look.
pub type Set = Box<dyn Fn(&mut Shape, usize)>;

/// One thing to choose: its words, and how it is read and set by the place of a choice.
pub struct Setting {
    pub id: &'static str,
    pub name: &'static str,
    /// What the name means, where it is not plain.
    pub about: Option<&'static str>,
    pub choices: Vec<&'static str>,
    pub at: Option<usize>,
    pub set: Set,
}

fn setting<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: &'static str,
    shape: &Shape,
    field: fn(&mut Shape) -> &mut T,
    choices: Vec<(T, &'static str)>,
) -> Setting {
    let now = *field(&mut { *shape });
    let values: Vec<T> = choices.iter().map(|c| c.0).collect();
    Setting {
        id,
        name,
        about: None,
        choices: choices.iter().map(|c| c.1).collect(),
        at: values.iter().position(|v| *v == now),
        set: Box::new(move |shape, at| *field(shape) = values[at]),
    }
}

/// What does something in this list, in three parts: of the list, of the
/// threads, of the projects.
pub fn settings(shape: &Shape) -> [Vec<Setting>; 3] {
    let s = shape;
    let split = s.list == List::Split;
    let has_threads = s.list != List::Projects;
    let has_projects = s.list != List::Threads;
    let under = split || s.list == List::Projects;
    let nests = under && s.under != Under::None;
    let folds = under && s.under == Under::Threads;
    // Some threads stand in more than one line: there is room for what they say.
    let tall = has_threads && s.row != Kind::Line || nests && s.nest_two;
    let shown = || {
        vec![
            (true, t("Shown", "Показывать")),
            (false, t("Hidden", "Скрыть")),
        ]
    };
    let when = |on: bool, setting: Setting| on.then_some(setting);
    let kinds = vec![
        (List::Threads, t("Threads", "Треды")),
        (List::Projects, t("Projects", "Проекты")),
        (List::Both, t("Both", "Оба")),
        (List::Split, t("Two parts", "Две части")),
    ];
    let heights = vec![
        (85, t("Low", "Низкие")),
        (100, t("Medium", "Средние")),
        (120, t("High", "Высокие")),
    ];
    let rows = vec![
        (Kind::Line, t("One line", "Строка")),
        (Kind::Two, t("Two lines", "Две строки")),
        (Kind::Card, t("Card", "Карточка")),
    ];
    let groups = vec![
        (Group::None, t("None", "Нет")),
        (Group::Status, t("Status", "Статус")),
        (Group::Time, t("Time", "Время")),
    ];
    let mut signs = vec![(Sign::Agent, t("Agent", "Агент"))];
    if has_threads {
        signs.push((Sign::Folder, t("Folder", "Папка")));
        signs.push((Sign::Letters, t("Letters", "Буквы")));
    }
    signs.push((Sign::None, t("None", "Нет")));
    let marks = vec![
        (Sign::Folder, t("Folder", "Папка")),
        (Sign::Letters, t("Letters", "Буквы")),
        (Sign::None, t("None", "Нет")),
    ];
    let mut inside = vec![
        (Under::Threads, t("Threads", "Треды")),
        (Under::Trees, "Worktree"),
    ];
    if split {
        inside.push((Under::None, t("Nothing", "Ничего")));
    }
    let calm = Setting {
        about: Some(t(
            "Threads where nothing goes on and nothing waits for you",
            "Треды, где ничего не идёт и ничего не ждёт вас",
        )),
        ..setting(
            "calm",
            t("Idle", "Спокойные"),
            s,
            |s| &mut s.calm_line,
            vec![
                (false, t("Like the rest", "Как все")),
                (true, t("One line", "Строка")),
            ],
        )
    };
    let list = [
        Some(setting(
            "list",
            t("List", "Список"),
            s,
            |s| &mut s.list,
            kinds,
        )),
        Some(setting(
            "high",
            t("Height", "Высота"),
            s,
            |s| &mut s.high,
            heights,
        )),
    ];
    let threads = [
        when(
            has_threads,
            setting("row", t("Row", "Строка"), s, |s| &mut s.row, rows),
        ),
        when(
            has_threads,
            setting("group", t("Groups", "Группы"), s, |s| &mut s.group, groups),
        ),
        when(tall, calm),
        when(
            split,
            setting(
                "which-threads",
                t("Which", "Какие"),
                s,
                |s| &mut s.all_threads,
                vec![(false, t("Active", "Активные")), (true, t("All", "Все"))],
            ),
        ),
        Some(setting(
            "sign",
            t("Icon", "Значок"),
            s,
            |s| &mut s.sign,
            signs,
        )),
        when(
            tall,
            setting("words", t("Answer", "Ответ"), s, |s| &mut s.words, shown()),
        ),
        when(
            tall,
            setting(
                "branch",
                t("Branch", "Ветка"),
                s,
                |s| &mut s.branch,
                shown(),
            ),
        ),
    ];
    let projects = [
        when(
            has_projects,
            setting(
                "mine",
                t("Which", "Какие"),
                s,
                |s| &mut s.mine,
                vec![
                    (true, t("My list", "Мой список")),
                    (false, t("All recent", "Все недавние")),
                ],
            ),
        ),
        when(
            split,
            setting(
                "first",
                t("On top", "Сверху"),
                s,
                |s| &mut s.threads_first,
                vec![
                    (false, t("Projects", "Проекты")),
                    (true, t("Threads", "Треды")),
                ],
            ),
        ),
        when(
            has_projects,
            setting("mark", t("Mark", "Знак"), s, |s| &mut s.mark, marks),
        ),
        when(
            under,
            setting("under", t("Inside", "Внутри"), s, |s| &mut s.under, inside),
        ),
        when(
            has_projects,
            setting("count", t("Count", "Число"), s, |s| &mut s.count, shown()),
        ),
        when(
            folds,
            setting(
                "one",
                t("Unfold", "Раскрывать"),
                s,
                |s| &mut s.one,
                vec![(true, t("One", "Один")), (false, t("Several", "Несколько"))],
            ),
        ),
        when(
            nests,
            setting(
                "nest",
                t("Thread", "Тред"),
                s,
                |s| &mut s.nest_two,
                vec![
                    (false, t("One line", "Строка")),
                    (true, t("Two lines", "Две строки")),
                ],
            ),
        ),
        when(
            folds,
            setting(
                "few",
                t("Threads", "Тредов"),
                s,
                |s| &mut s.few,
                vec![(3, "3"), (5, "5"), (10, "10"), (0, t("All", "Все"))],
            ),
        ),
    ];
    [
        list.into_iter().flatten().collect(),
        threads.into_iter().flatten().collect(),
        projects.into_iter().flatten().collect(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_known_by_its_choices() {
        let known = |shape: &Shape| ready().iter().find(|r| r.is(shape)).map(|r| r.id);
        let own = Shape {
            mine: true,
            high: 120,
            scale: 115,
            ..Shape::default()
        };
        for look in ready() {
            let shape = look.of(own);
            assert_eq!(known(&shape), Some(look.id));
            assert_eq!((shape.mine, shape.high, shape.scale), (true, 120, 115));
        }
        assert_eq!(known(&Shape::default()), Some("t3"));
        let mine = Shape {
            sign: Sign::None,
            ..Shape::default()
        };
        assert_eq!(known(&mine), None);
    }

    #[test]
    fn only_what_does_something_is_offered() {
        let ids = |list, under| {
            let shape = Shape {
                list,
                under,
                ..Shape::default()
            };
            let all = settings(&shape);
            let ids = all.iter().flatten().map(|s| s.id);
            ids.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            ids(List::Threads, Under::Threads),
            "list high row group calm sign words branch"
        );
        assert_eq!(
            ids(List::Projects, Under::Threads),
            "list high sign mine mark under count one nest few"
        );
        assert_eq!(
            ids(List::Split, Under::None),
            "list high row group calm which-threads sign words branch mine first mark under count"
        );
        assert_eq!(
            ids(List::Split, Under::Trees),
            "list high row group calm which-threads sign words branch mine first mark under count nest"
        );
    }

    #[test]
    fn every_choice_is_set_and_seen() {
        let mut shape = Shape {
            list: List::Split,
            ..Shape::default()
        };
        for part in 0..3 {
            for at in 0..settings(&shape)[part].len() {
                for choice in 0..settings(&shape)[part]
                    .get(at)
                    .map_or(0, |s| s.choices.len())
                {
                    let mut changed = shape;
                    (settings(&shape)[part][at].set)(&mut changed, choice);
                    let id = settings(&shape)[part][at].id;
                    let now = settings(&changed);
                    let now = now.iter().flatten().find(|s| s.id == id).unwrap();
                    assert_eq!(now.at, Some(choice), "{id}");
                }
            }
        }
        shape.list = List::Projects;
        shape.under = Under::None;
        let sound = shape.sound();
        assert_eq!((sound.under, sound.sign), (Under::Threads, Sign::Agent));
    }

    #[test]
    fn what_an_older_window_kept_is_read() {
        let shape: Shape = serde_json::from_str(r#"{"row":"two","high":120}"#).unwrap();
        assert_eq!((shape.row, shape.high, shape.few), (Kind::Two, 120, 5));
    }
}
