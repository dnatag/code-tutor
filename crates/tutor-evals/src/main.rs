//! Measures how good the courses and lessons are, before and after a change to what agents are told.
//!
//! `record` lets the app teach the projects in `evals/projects` and keeps what the learner would read. `grade` measures
//! that, partly by counting and partly by asking a judge. `compare` says what got better or worse than chance explains.
//! Start with `evals/README.md`.

mod compare;
mod files;
mod judge;
mod lab;
mod measure;
mod project;
mod record;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use crate::judge::Judge;
use crate::project::Subject;
use crate::record::Teacher;

#[derive(Parser)]
struct Arguments {
    /// The folder with a file for each project to teach.
    #[arg(long, global = true, default_value = "evals/projects")]
    projects: PathBuf,
    /// Only what has one of these in its name, such as `huey-expert`. An empty text takes everything.
    #[arg(long, global = true, value_delimiter = ',', default_value = "huey-expert,code-tutor-newcomer")]
    only: Vec<String>,
    /// How many to work on at the same time.
    #[arg(long, global = true, default_value_t = 4)]
    at_once: usize,
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Lets the app teach, and keeps what it wrote. What is already there isn't done again.
    Record {
        into: PathBuf,
        #[command(flatten)]
        teacher: Teacher,
        /// How often each learner is taught, because a model never writes the same thing twice.
        #[arg(long, default_value_t = 1)]
        times: usize,
    },
    /// Measures what was recorded. What was already measured in the same way isn't done again.
    Grade {
        folder: PathBuf,
        /// The Claude model that judges. Use the same one for everything you compare.
        #[arg(long, default_value = judge::MODEL)]
        judge: String,
    },
    /// Does the lab after lessons that were recorded before, and measures it. Costs much less than `record`.
    Lab {
        into: PathBuf,
        /// The recorded lessons. Use the same ones for everything you compare.
        #[arg(long, default_value = "evals/baseline/claude")]
        lessons: PathBuf,
        #[command(flatten)]
        teacher: Teacher,
        /// How many recorded lessons of each learner to use.
        #[arg(long, default_value_t = 1)]
        times: usize,
        #[arg(long, default_value = judge::MODEL)]
        judge: String,
    },
    /// Shows what was measured, or with a second folder what changed. Fails when something got worse.
    Compare { before: PathBuf, after: Option<PathBuf> },
    /// Damages recorded lessons in known ways, and fails when the judge doesn't notice.
    TestJudge {
        folder: PathBuf,
        #[arg(long, default_value = judge::MODEL)]
        judge: String,
    },
    /// The same for the judge of the lab.
    TestLabJudge {
        folder: PathBuf,
        #[arg(long, default_value = "evals/baseline/claude")]
        lessons: PathBuf,
        #[arg(long, default_value = judge::MODEL)]
        judge: String,
    },
}

#[tokio::main]
async fn main() -> Result<ExitCode> {
    let Arguments { projects, only, at_once, task } = Arguments::parse();
    let subjects = || async { load(&projects).await };
    let good = match task {
        Task::Record { into, teacher, times } => {
            record::all(&into, &subjects().await?, &teacher, times, &only, at_once).await?
        }
        Task::Grade { folder, judge } => {
            let judge = Arc::new(Judge::new(judge).await);
            judge::grade_all(&folder, &subjects().await?, &judge, &only, at_once).await?
        }
        Task::Lab { into, lessons, teacher, times, judge } => {
            let judge = Arc::new(Judge::new(judge).await);
            lab::all(&into, lab::Plan { lessons, teacher, judge, times }, &subjects().await?, &only, at_once).await?
        }
        Task::Compare { before, after } => compare::show(&before, after.as_deref(), &only)?,
        Task::TestJudge { folder, judge } => {
            let judge = Judge::new(judge).await;
            judge::test(&folder, &subjects().await?, &judge, &only).await?
        }
        Task::TestLabJudge { folder, lessons, judge } => {
            let judge = Judge::new(judge).await;
            lab::test(&folder, &lessons, &subjects().await?, &judge, &only).await?
        }
    };
    Ok(if good { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

async fn load(folder: &Path) -> Result<Vec<Subject>> {
    let mut subjects = Vec::new();
    for path in files::in_folder(folder, ".toml").context("Run this from the root of the repository.")? {
        subjects.push(Subject::load(&path).await?);
    }
    Ok(subjects)
}
