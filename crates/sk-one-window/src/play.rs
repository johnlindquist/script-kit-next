//! Small local tools that live in a display under the input: a stopwatch, a silent hangman
//! round and an editable tree diagram. Nothing here plays sound, sends text or touches files.

/// Elapsed time from Start. No duration is asked for; Stop freezes the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    pub id: u128,
    started: u64,
    /// The reading when stopped, or the last tick while running.
    pub shown_ms: u64,
    pub running: bool,
}

impl Watch {
    pub fn start(id: u128, now: u64) -> Self {
        Self {
            id,
            started: now,
            shown_ms: 0,
            running: true,
        }
    }
    pub fn tick(&mut self, now: u64) {
        if self.running {
            self.shown_ms = now.saturating_sub(self.started);
        }
    }
    pub fn stop(&mut self, now: u64) {
        self.tick(now);
        self.running = false;
    }
}

/// `m:ss.t`, or `h:mm:ss.t` from an hour on.
pub fn clock(ms: u64) -> String {
    let tenths = (ms / 100) % 10;
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{tenths}")
    } else {
        format!("{m}:{s:02}.{tenths}")
    }
}

const WORDS: &[&str] = &[
    "LANTERN",
    "CURTAIN",
    "REHEARSAL",
    "SPOTLIGHT",
    "PUPPET",
    "MATINEE",
    "COSTUME",
    "SCENERY",
    "ORCHESTRA",
    "BALLAD",
    "MEADOW",
    "HARBOR",
    "COMPASS",
    "VOLCANO",
    "PENGUIN",
    "TEACUP",
];
pub const MISSES_ALLOWED: u8 = 6;

/// One round: a hidden word, the letters guessed so far and the misses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hangman {
    word: &'static str,
    pub guessed: Vec<char>,
    pub misses: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guess {
    Hit,
    Miss,
    Again,
    NotALetter,
    Over,
}

impl Hangman {
    pub fn new(pick: u32) -> Self {
        Self {
            word: WORDS[pick as usize % WORDS.len()],
            guessed: Vec::new(),
            misses: 0,
        }
    }
    /// Blanks for hidden letters, the letter where guessed: `L A _ _ E R N`.
    pub fn board(&self) -> String {
        self.word
            .chars()
            .map(|c| {
                if self.guessed.contains(&c) || self.over() {
                    c
                } else {
                    '_'
                }
            })
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub fn letters(&self) -> usize {
        self.word.chars().count()
    }
    pub fn won(&self) -> bool {
        self.word.chars().all(|c| self.guessed.contains(&c))
    }
    pub fn lost(&self) -> bool {
        self.misses >= MISSES_ALLOWED
    }
    pub fn over(&self) -> bool {
        self.won() || self.lost()
    }
    pub fn word_if_over(&self) -> Option<&'static str> {
        self.over().then_some(self.word)
    }
    pub fn wrong(&self) -> Vec<char> {
        self.guessed
            .iter()
            .copied()
            .filter(|c| !self.word.contains(*c))
            .collect()
    }
    /// The single letter typed in the input, if that's what it holds.
    pub fn letter(text: &str) -> Option<char> {
        let mut chars = text.trim().chars();
        let c = chars.next()?;
        (chars.next().is_none() && c.is_ascii_alphabetic()).then(|| c.to_ascii_uppercase())
    }
    pub fn guess(&mut self, text: &str) -> Guess {
        if self.over() {
            return Guess::Over;
        }
        let Some(c) = Self::letter(text) else {
            return Guess::NotALetter;
        };
        if self.guessed.contains(&c) {
            return Guess::Again;
        }
        self.guessed.push(c);
        if self.word.contains(c) {
            Guess::Hit
        } else {
            self.misses += 1;
            Guess::Miss
        }
    }
    pub fn status(&self) -> String {
        if self.won() {
            return format!("Solved: {} · Return for a new word", self.word);
        }
        if self.lost() {
            return format!("The word was {} · Return for a new word", self.word);
        }
        let wrong = self.wrong();
        let mut line = format!(
            "{} letters · {} of {MISSES_ALLOWED} misses left",
            self.letters(),
            MISSES_ALLOWED - self.misses
        );
        if !wrong.is_empty() {
            line.push_str(" · not in it: ");
            line.push_str(
                &wrong
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        line
    }
}

/// A tree typed as `Parent > child, child`; statements are separated by `;` or new lines.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tree {
    pub roots: Vec<Node>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub children: Vec<Node>,
}
const MAX_NODES: usize = 40;

impl Tree {
    pub fn parse(text: &str) -> Self {
        let mut names: Vec<String> = Vec::new();
        let mut parent_of: Vec<Option<usize>> = Vec::new();
        let mut kids: Vec<Vec<usize>> = Vec::new();
        let id = |name: &str,
                  names: &mut Vec<String>,
                  parent_of: &mut Vec<Option<usize>>,
                  kids: &mut Vec<Vec<usize>>|
         -> Option<usize> {
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            if let Some(i) = names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
                return Some(i);
            }
            if names.len() >= MAX_NODES {
                return None;
            }
            names.push(name.to_string());
            parent_of.push(None);
            kids.push(Vec::new());
            Some(names.len() - 1)
        };
        for statement in text.split([';', '\n']) {
            let Some((parent, children)) = statement
                .split_once("->")
                .or_else(|| statement.split_once('>'))
                .or_else(|| statement.split_once(':'))
            else {
                id(statement, &mut names, &mut parent_of, &mut kids);
                continue;
            };
            let Some(p) = id(parent, &mut names, &mut parent_of, &mut kids) else {
                continue;
            };
            for child in children.split([',', '&']).flat_map(|c| c.split(" and ")) {
                let Some(c) = id(child, &mut names, &mut parent_of, &mut kids) else {
                    continue;
                };
                // One parent each, and never one of its own ancestors.
                let mut up = Some(p);
                let mut cycle = false;
                while let Some(a) = up {
                    if a == c {
                        cycle = true;
                        break;
                    }
                    up = parent_of[a];
                }
                if cycle || parent_of[c].is_some() {
                    continue;
                }
                parent_of[c] = Some(p);
                kids[p].push(c);
            }
        }
        fn build(i: usize, names: &[String], kids: &[Vec<usize>]) -> Node {
            Node {
                name: names[i].clone(),
                children: kids[i].iter().map(|&c| build(c, names, kids)).collect(),
            }
        }
        Self {
            roots: (0..names.len())
                .filter(|&i| parent_of[i].is_none())
                .map(|i| build(i, &names, &kids))
                .collect(),
        }
    }
    pub fn has_branches(&self) -> bool {
        self.roots.iter().any(|r| !r.children.is_empty())
    }
    /// Parent → child pairs, top-down.
    pub fn edges(&self) -> Vec<(String, String)> {
        fn walk(n: &Node, out: &mut Vec<(String, String)>) {
            for c in &n.children {
                out.push((n.name.clone(), c.name.clone()));
                walk(c, out);
            }
        }
        let mut out = Vec::new();
        for r in &self.roots {
            walk(r, &mut out);
        }
        out
    }
    /// The same tree as a Mermaid flowchart, for pasting into docs.
    pub fn mermaid(&self) -> String {
        let quote = |s: &str| format!("[\"{}\"]", s.replace('"', "'"));
        let mut lines = vec!["graph TD".to_string()];
        let mut ids: Vec<String> = Vec::new();
        let node_id = |name: &str, ids: &mut Vec<String>| {
            let i = ids.iter().position(|n| n == name).unwrap_or_else(|| {
                ids.push(name.to_string());
                ids.len() - 1
            });
            format!("n{i}")
        };
        for (p, c) in self.edges() {
            let (a, b) = (node_id(&p, &mut ids), node_id(&c, &mut ids));
            lines.push(format!("  {a}{} --> {b}{}", quote(&p), quote(&c)));
        }
        for r in self.roots.iter().filter(|r| r.children.is_empty()) {
            let a = node_id(&r.name, &mut ids);
            lines.push(format!("  {a}{}", quote(&r.name)));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopwatch_measures_from_start_and_freezes_on_stop() {
        let mut w = Watch::start(1, 1_000);
        w.tick(62_340);
        assert_eq!(clock(w.shown_ms), "1:01.3");
        w.stop(63_000);
        w.tick(90_000);
        assert_eq!(clock(w.shown_ms), "1:02.0");
        assert_eq!(clock(3_725_400), "1:02:05.4");
    }

    #[test]
    fn hangman_reveals_guessed_letters_and_counts_misses() {
        let mut g = Hangman::new(0);
        assert_eq!(g.board(), "_ _ _ _ _ _ _");
        assert_eq!(g.guess("n"), Guess::Hit);
        assert_eq!(g.board(), "_ _ N _ _ _ N");
        assert_eq!(g.guess("N"), Guess::Again);
        assert_eq!(g.guess("ab"), Guess::NotALetter);
        assert_eq!(g.guess("q"), Guess::Miss);
        assert!(g.status().contains("5 of 6 misses left") && g.status().contains("Q"));
        for c in "LATER".chars() {
            g.guess(&c.to_string());
        }
        assert!(g.won());
        assert_eq!(g.guess("z"), Guess::Over);
    }

    #[test]
    fn a_tree_has_one_parent_per_child_and_two_branches_from_robin() {
        let t = Tree::parse("Robin > Finch, Wren");
        assert_eq!(t.roots.len(), 1);
        assert_eq!(t.roots[0].name, "Robin");
        let kids: Vec<_> = t.roots[0]
            .children
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(kids, ["Finch", "Wren"]);
        assert!(
            t.mermaid().contains("--> n1[\"Finch\"]") && t.mermaid().contains("--> n2[\"Wren\"]")
        );
        // A chain stays a chain; a loop or a second parent is ignored.
        let t = Tree::parse("A > B; B > C; C > A; D > C");
        assert_eq!(
            t.edges(),
            [("A".into(), "B".into()), ("B".into(), "C".into())]
        );
        assert_eq!(t.roots.len(), 2);
    }
}
