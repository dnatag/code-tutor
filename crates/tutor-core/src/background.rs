//! What the learner already knows. It is kept beside the course notes, because it holds for every
//! project and the skill reads it there when it is used without this app.

use std::io::ErrorKind;
use std::path::Path;

use crate::{Error, Result};

const FILE: &str = "background.txt";
const MAX_CHARACTERS: usize = 500;

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) async fn read(notes: &Path) -> Result<String> {
    match tokio::fs::read_to_string(notes.join(FILE)).await {
        Ok(text) => Ok(one_line(&text).chars().take(MAX_CHARACTERS).collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(Error::io("read your background")(error)),
    }
}

/// Saves the background and returns it as it will be read back.
pub(crate) async fn write(notes: &Path, text: &str) -> Result<String> {
    let background = one_line(text);
    if background.chars().count() > MAX_CHARACTERS {
        return Err(Error::BackgroundTooLong(MAX_CHARACTERS));
    }
    let action = "save your background";
    tokio::fs::create_dir_all(notes).await.map_err(Error::io(action))?;
    tokio::fs::write(notes.join(FILE), &background).await.map_err(Error::io(action))?;
    Ok(background)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn is_kept_as_one_line() {
        let folder = tempfile::tempdir().unwrap();
        let notes = folder.path().join("notes");
        assert_eq!(read(&notes).await.unwrap(), "");
        assert_eq!(write(&notes, "  Python,\n some SQL ").await.unwrap(), "Python, some SQL");
        assert_eq!(read(&notes).await.unwrap(), "Python, some SQL");
        assert!(matches!(write(&notes, &"x".repeat(501)).await, Err(Error::BackgroundTooLong(500))));
        assert_eq!(read(&notes).await.unwrap(), "Python, some SQL");
    }
}
