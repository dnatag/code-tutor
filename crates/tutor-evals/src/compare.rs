//! Says what changed between two folders of grades, and whether chance explains it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Result, ensure};

use crate::files;
use crate::judge::Grades;
use crate::measure::{Better, MEASURES, number};

/// The grades of each project and learner.
type Cases = BTreeMap<String, Vec<Grades>>;

/// How many standard errors a difference needs. Models never write the same thing twice, so there is always one. With
/// this many measures and a lower limit, one of them would seem to change in most comparisons.
const CERTAIN: f64 = 3.0;
const LIKELY: f64 = 2.0;

fn load(folder: &Path, only: &[String]) -> Result<Cases> {
    let mut cases = Cases::new();
    for path in files::in_folder(folder, ".grades.json")? {
        let name = path.file_name().unwrap_or_default().to_string_lossy().replace(".grades.json", "");
        let case = name.rsplit_once('-').map_or(name.as_str(), |(case, _)| case).to_owned();
        if files::is_wanted(&name, only) {
            cases.entry(case).or_default().push(files::read(&path)?);
        }
    }
    ensure!(!cases.is_empty(), "There are no grades in {}", folder.display());
    Ok(cases)
}

/// Prints one folder, or what changed. False when something is certainly worse.
pub fn show(before: &Path, after: Option<&Path>, only: &[String]) -> Result<bool> {
    let before = load(before, only)?;
    let Some(after) = after else {
        show_one(&before);
        return Ok(true);
    };
    let after = load(after, only)?;
    let judges: BTreeSet<&str> =
        before.values().chain(after.values()).flatten().map(|grades| grades.judge.as_str()).collect();
    ensure!(judges.len() == 1, "Different judges can't be compared: {judges:?}. Grade both again with the same one.");
    let left: Vec<_> = before.keys().filter(|case| !after.contains_key(*case)).collect();
    if !left.is_empty() {
        println!("Only in the first folder, so not compared: {left:?}\n");
    }
    println!("{:46} {:>9} {:>9}", "", "before", "after");
    let mut good = true;
    for (measure, better) in MEASURES {
        let pairs: Vec<_> = before
            .iter()
            .filter_map(|(case, old)| Some((values(old, measure), values(after.get(case)?, measure))))
            .filter(|(old, new)| !old.is_empty() && !new.is_empty())
            .collect();
        if pairs.is_empty() {
            continue;
        }
        let (old, new): (Vec<f64>, Vec<f64>) = pairs.iter().map(|(old, new)| (mean(old), mean(new))).unzip();
        let verdict = verdict(difference(&pairs), better);
        good &= verdict != "WORSE";
        println!("{measure:46} {:>9.1} {:>9.1}  {verdict}", mean(&old), mean(&new));
    }
    Ok(good)
}

fn show_one(cases: &Cases) {
    println!("{:46} {}", "", cases.keys().map(|case| format!("{case:>22}")).collect::<String>());
    for (measure, _) in MEASURES {
        if cases.values().all(|grades| values(grades, measure).is_empty()) {
            continue; // Courses and labs have measures of their own.
        }
        let cells = cases.values().map(|grades| {
            let values = values(grades, measure);
            let (least, most) =
                values.iter().fold((f64::MAX, f64::MIN), |(low, high), one| (low.min(*one), high.max(*one)));
            let cell = if values.is_empty() {
                "-".to_owned()
            } else {
                format!("{:.1} ({least:.0} to {most:.0})", mean(&values))
            };
            format!("{cell:>22}")
        });
        println!("{measure:46} {}", cells.collect::<String>());
    }
}

fn values(grades: &[Grades], measure: &str) -> Vec<f64> {
    grades.iter().filter_map(|grades| grades.values.get(measure).copied()).collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / number(values.len())
}

/// The mean difference within the cases, in standard errors. Positive when the new values are higher.
///
/// How much a measure varies is estimated from all cases together, because three runs of one say little about it.
fn difference(pairs: &[(Vec<f64>, Vec<f64>)]) -> f64 {
    let change = mean(&pairs.iter().map(|(old, new)| mean(new) - mean(old)).collect::<Vec<_>>());
    if change == 0.0 {
        return 0.0;
    }
    let groups = || pairs.iter().flat_map(|(old, new)| [old, new]);
    let squares: f64 = groups().map(|group| group.iter().map(|value| (value - mean(group)).powi(2)).sum::<f64>()).sum();
    let free = groups().map(Vec::len).sum::<usize>().saturating_sub(pairs.len() * 2);
    if free == 0 {
        return 0.0; // One run each says nothing about chance.
    }
    if squares == 0.0 && pairs.iter().all(|(_, new)| new.len() == 1) {
        return LIKELY.copysign(change); // A single odd run must not look certain.
    }
    let shares: f64 = groups().map(|group| 1.0 / number(group.len())).sum();
    let error = (squares / number(free) * shares).sqrt() / number(pairs.len());
    change / error // Infinite when nothing varied, which is certain.
}

fn verdict(difference: f64, better: Better) -> &'static str {
    let size = difference.abs();
    if size < LIKELY {
        return "";
    }
    match (better, (difference > 0.0) == (better == Better::More), size >= CERTAIN) {
        (Better::Neither, _, true) => "different",
        (Better::Neither, _, false) => "maybe different",
        (_, true, true) => "BETTER",
        (_, true, false) => "maybe better",
        (_, false, true) => "WORSE",
        (_, false, false) => "maybe worse",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_is_not_a_change() {
        let pairs = [(vec![2.0, 4.0, 3.0], vec![3.0, 4.0, 3.0]), (vec![1.0, 3.0, 2.0], vec![2.0, 1.0, 3.0])];
        assert_eq!(verdict(difference(&pairs), Better::Less), "");
    }

    #[test]
    fn a_clear_change_has_a_direction() {
        let pairs = [(vec![2.0, 3.0, 2.0], vec![8.0, 9.0, 9.0]), (vec![1.0, 2.0, 2.0], vec![7.0, 8.0, 8.0])];
        assert_eq!(verdict(difference(&pairs), Better::Less), "WORSE");
        assert_eq!(verdict(difference(&pairs), Better::More), "BETTER");
        assert_eq!(verdict(difference(&pairs), Better::Neither), "different");
    }

    #[test]
    fn a_change_without_any_variation_is_certain() {
        assert_eq!(verdict(difference(&[(vec![0.0, 0.0], vec![1.0, 1.0])]), Better::Less), "WORSE");
        let single = [(vec![0.0, 0.0], vec![1.0]), (vec![0.0, 0.0], vec![0.0])];
        assert_eq!(verdict(difference(&single), Better::Less), "maybe worse");
    }

    #[test]
    fn one_run_each_says_nothing() {
        assert_eq!(difference(&[(vec![0.0], vec![5.0])]), 0.0);
    }
}
