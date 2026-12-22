//! Starts the agents that are installed on this computer, without asking them anything.
//! Run with `cargo test -p tutor-tests --test installed_agents -- --ignored --nocapture`.

use tutor_core::{Project, Settings, Store, Tutor, installed_agents, shell_path};

#[tokio::test]
#[ignore = "needs real agents, and may download their adapters"]
async fn every_installed_agent_starts_and_lists_its_models() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let agents = installed_agents(&search_path, None);
    let mut failed = Vec::new();
    for agent in agents {
        let settings = Settings {
            agents: vec![agent.clone()],
            store: Store::new(folder.path().join("state")),
            notes: folder.path().join("notes"),
            search_path: search_path.clone(),
            on_event: Box::new(|_| {}),
        };
        let tutor = Tutor::open(Project::open(folder.path()).unwrap(), settings).await.unwrap();
        match tutor.models().await {
            Ok(models) => println!("{}: {} models, now {:?}", agent.name, models.choices.len(), models.current),
            Err(error) => failed.push(format!("{}: {error}", agent.name)),
        }
        tutor.close().await.unwrap();
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
