use std::env;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

const MARK: &str = "code-tutor-path:";

/// The PATH of the user's terminal. An app opened from the Dock or Finder gets a much shorter one,
/// which hides most agents.
pub async fn shell_path() -> String {
    let inherited = env::var("PATH").unwrap_or_default();
    if cfg!(windows) {
        return inherited;
    }
    let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());
    let mut command = Command::new(shell);
    // The mark sets the answer apart from anything a start-up file prints.
    command.args(["-ilc", &format!("printf '\\n{MARK}%s\\n' \"$PATH\"")]).kill_on_drop(true);
    match timeout(Duration::from_secs(5), command.output()).await {
        Ok(Ok(output)) => marked_line(&String::from_utf8_lossy(&output.stdout)).unwrap_or(inherited),
        // An unusual shell or a slow start-up file: the inherited PATH may still be enough.
        Ok(Err(_)) | Err(_) => inherited,
    }
}

fn marked_line(output: &str) -> Option<String> {
    let path = output.lines().find_map(|line| line.strip_prefix(MARK))?;
    (!path.is_empty()).then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_what_start_up_files_print() {
        assert_eq!(marked_line("Welcome!\n\ncode-tutor-path:/a:/b\n").as_deref(), Some("/a:/b"));
        assert_eq!(marked_line("Welcome!\n"), None);
        assert_eq!(marked_line("code-tutor-path:\n"), None);
    }
}
