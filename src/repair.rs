//! Smart repair's fixes: runs one, checks the connection again, and goes on
//! until the problem is gone or nothing is left to try. What counts is the
//! check afterwards, not whether the commands succeeded.

use crate::backup::NetworkBackup;
use crate::diagnose::{Check, Kind, Path, State};
use crate::Action;
use std::time::Duration;

/// Upper limit of fixes in one repair.
const MAX_STEPS: usize = 6;
/// A connection that just came up can take a moment; an unsolved problem is
/// checked once more after this.
const SETTLE: Duration = Duration::from_secs(3);

/// The settings and the checks at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub settings: Result<NetworkBackup, String>,
    pub checks: Vec<Check>,
    pub path: Path,
}

/// Reads the settings and runs all checks.
pub fn look() -> Snapshot {
    let settings = crate::backup::capture().map_err(|e| format!("{e:#}"));
    let (checks, path) = crate::diagnose::run_full(settings.as_ref().ok());
    Snapshot { settings, checks, path }
}

/// Runs the checks after a fix, twice if something fixable is still wrong.
pub fn look_after(only: Option<Kind>) -> Snapshot {
    settled(only, SETTLE, &mut look)
}

fn settled(only: Option<Kind>, settle: Duration, look: &mut dyn FnMut() -> Snapshot) -> Snapshot {
    let now = look();
    if next_step(&now.checks, only, &[]).is_none() {
        return now;
    }
    std::thread::sleep(settle);
    look()
}

/// One fix that was run.
#[derive(Debug, Clone)]
pub struct Step {
    pub action: Action,
    pub result: Result<String, String>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub steps: Vec<Step>,
    /// Titles of the problems that are gone.
    pub solved: Vec<String>,
    /// Problems that are still there, as the last checks describe them.
    pub left: Vec<Check>,
    /// The last checks; `None` if there was nothing to run.
    pub after: Option<Snapshot>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.left.is_empty()
    }

    /// One or two sentences: what is solved and what isn't.
    pub fn summary(&self) -> String {
        let solved = self.solved.join(", ");
        let left = self.left.iter().map(|c| c.title.as_str()).collect::<Vec<_>>().join(", ");
        match (solved.is_empty(), self.left.as_slice()) {
            (true, []) => crate::ts("There was nothing to fix.", "Düzeltilecek bir şey yoktu.").into(),
            (false, []) => t!("Solved and checked: {solved}.", "Çözüldü ve kontrol edildi: {solved}."),
            (true, [one]) => t!("Not solved: {}. {}", "Çözülemedi: {}. {}", one.title, one.detail),
            (false, [one]) => t!("Solved: {solved}. Not solved: {}. {}", "Çözüldü: {solved}. Çözülemedi: {}. {}", one.title, one.detail),
            (true, _) => t!("Not solved: {left}.", "Çözülemedi: {left}."),
            (false, _) => t!("Solved: {solved}. Not solved: {left}.", "Çözüldü: {solved}. Çözülemedi: {left}."),
        }
    }

    /// Everything that was done, for the Activity log and History.
    pub fn log(&self) -> String {
        let mut out = vec![self.summary()];
        for s in &self.steps {
            let (mark, text) = match &s.result {
                Ok(t) => ("✓", t),
                Err(e) => ("✗", e),
            };
            out.push(format!("== {mark} {} ==\n{}", s.action.title(), text.trim()));
        }
        if let Some(a) = &self.after {
            let checks: Vec<String> = a.checks.iter().map(|c| format!("{:?}  {}: {}", c.state, c.title, c.detail)).collect();
            out.push(format!("== {} ==\n{}", crate::ts("Checks afterwards", "Sonraki kontroller"), checks.join("\n")));
        }
        out.join("\n\n")
    }
}

/// The next fix for the problems in `checks` (or only for those of kind
/// `only`) that hasn't been tried. They are in the order the connection runs,
/// so what breaks the rest comes first.
pub fn next_step(checks: &[Check], only: Option<Kind>, tried: &[Action]) -> Option<Action> {
    checks.iter().filter(|c| c.state == State::Problem && only.is_none_or(|k| k == c.kind)).find_map(|c| {
        let fix = c.fix.as_ref()?;
        if !tried.contains(fix) {
            return Some(fix.clone());
        }
        c.then.clone().filter(|t| !tried.contains(t))
    })
}

/// Compares the problems in `before` with the checks after the repair.
pub fn compare(before: &[Check], after: &Snapshot, only: Option<Kind>) -> (Vec<String>, Vec<Check>) {
    let wanted = |c: &&Check| c.state == State::Problem && only.is_none_or(|k| k == c.kind);
    let now = |k: Kind| after.checks.iter().find(|c| c.kind == k);
    let (mut solved, mut left) = (Vec::new(), Vec::new());
    for c in before.iter().filter(wanted) {
        match now(c.kind) {
            Some(n) if n.state == State::Problem => left.push(n.clone()),
            // Skipped because the connection is down isn't solved.
            Some(n) if n.state == State::Skipped && !after.path.online => left.push(n.clone()),
            _ => solved.push(c.title.clone()),
        }
    }
    // Problems the repair uncovered (or caused).
    for n in after.checks.iter().filter(wanted) {
        if !left.iter().any(|l| l.kind == n.kind) {
            left.push(n.clone());
        }
    }
    (solved, left)
}

/// Repairs the problems in `before`, or only those of kind `only`.
pub fn run(before: &[Check], only: Option<Kind>) -> Report {
    run_with(before, only, SETTLE, &mut |a| a.apply().map_err(|e| format!("{e:#}")), &mut look)
}

fn run_with(before: &[Check], only: Option<Kind>, settle: Duration, apply: &mut dyn FnMut(&Action) -> Result<String, String>, look: &mut dyn FnMut() -> Snapshot) -> Report {
    let mut steps: Vec<Step> = Vec::new();
    let mut tried: Vec<Action> = Vec::new();
    let mut after: Option<Snapshot> = None;
    while tried.len() < MAX_STEPS {
        let Some(action) = next_step(after.as_ref().map_or(before, |a| &a.checks), only, &tried) else { break };
        let result = apply(&action);
        tried.push(action.clone());
        steps.push(Step { action, result });
        after = Some(settled(only, settle, look));
    }
    let (solved, left) = match &after {
        Some(a) => compare(before, a, only),
        // Nothing to run: what was wrong still is.
        None => (Vec::new(), before.iter().filter(|c| c.state == State::Problem && only.is_none_or(|k| k == c.kind)).cloned().collect()),
    };
    Report { steps, solved, left, after }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DnsProvider;

    fn problem(kind: Kind, fix: Option<Action>, then: Option<Action>) -> Check {
        Check { then, ..Check::new(kind, State::Problem, "broken").fix(fix) }
    }

    fn snap(checks: Vec<Check>, online: bool) -> Snapshot {
        Snapshot { settings: Err(String::new()), checks, path: Path { online, ..Default::default() } }
    }

    fn fine(kind: Kind) -> Check {
        Check::new(kind, State::Ok, "fine")
    }

    /// Runs a repair in which `heals` is the action that helps.
    fn repair(before: Vec<Check>, heals: Option<Action>, fails: bool) -> Report {
        let fixed = std::cell::Cell::new(false);
        let good: Vec<Check> = before.iter().map(|c| fine(c.kind)).collect();
        run_with(
            &before,
            None,
            Duration::ZERO,
            &mut |a| {
                fixed.set(fixed.get() || heals.as_ref() == Some(a));
                if fails { Err("command failed".into()) } else { Ok("done".into()) }
            },
            &mut || if fixed.get() { snap(good.clone(), true) } else { snap(before.clone(), false) },
        )
    }

    #[test]
    fn stops_when_the_problem_is_gone() {
        let before = vec![problem(Kind::Internet, Some(Action::RenewIp), Some(Action::RestartAdapter))];
        let r = repair(before, Some(Action::RenewIp), false);
        assert_eq!(r.steps.len(), 1);
        assert!(r.ok());
        assert_eq!(r.solved.len(), 1);
    }

    #[test]
    fn goes_on_with_the_stronger_fix() {
        let before = vec![problem(Kind::Internet, Some(Action::RenewIp), Some(Action::RestartAdapter))];
        let r = repair(before, Some(Action::RestartAdapter), false);
        assert_eq!(r.steps.iter().map(|s| s.action.clone()).collect::<Vec<_>>(), [Action::RenewIp, Action::RestartAdapter]);
        assert!(r.ok());
    }

    #[test]
    fn commands_that_succeed_without_helping_are_not_a_success() {
        let before = vec![problem(Kind::Lookup, Some(Action::FlushDns), None)];
        let r = repair(before, None, false);
        assert!(!r.ok());
        assert!(r.solved.is_empty());
        assert!(r.summary().contains("broken"), "{}", r.summary());
    }

    #[test]
    fn a_failing_fix_does_not_stop_the_others() {
        let before = vec![
            problem(Kind::Internet, Some(Action::RenewIp), None),
            problem(Kind::Proxy, Some(Action::ClearProxy), None),
        ];
        let r = repair(before, Some(Action::ClearProxy), true);
        assert_eq!(r.steps.len(), 2);
        assert!(r.ok(), "the check decides, not the command");
    }

    #[test]
    fn repairs_only_the_row_asked_for() {
        let checks = vec![
            problem(Kind::Lookup, Some(Action::SetDns(DnsProvider::Google)), None),
            problem(Kind::Proxy, Some(Action::ClearProxy), None),
        ];
        assert_eq!(next_step(&checks, Some(Kind::Proxy), &[]), Some(Action::ClearProxy));
        assert_eq!(next_step(&checks, Some(Kind::Proxy), &[Action::ClearProxy]), None);
        let after = snap(vec![checks[0].clone(), fine(Kind::Proxy)], true);
        let (solved, left) = compare(&checks, &after, Some(Kind::Proxy));
        assert_eq!((solved.len(), left.len()), (1, 0));
    }

    #[test]
    fn skipped_without_a_connection_is_not_solved() {
        let before = vec![problem(Kind::Lookup, Some(Action::FlushDns), None)];
        let after = snap(vec![problem(Kind::Internet, None, None), Check::new(Kind::Lookup, State::Skipped, "offline")], false);
        let (solved, left) = compare(&before, &after, None);
        assert!(solved.is_empty());
        assert_eq!(left.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Lookup, Kind::Internet]);
    }

    #[test]
    fn problems_without_a_fix_stay_listed() {
        let r = repair(vec![problem(Kind::Firewall, None, None)], None, false);
        assert!(r.steps.is_empty() && r.after.is_none());
        assert_eq!(r.left.len(), 1);
    }
}
