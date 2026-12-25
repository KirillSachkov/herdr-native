//! Files that go with a message: the agent reads their paths as lines after
//! the words. The same marks as in herdr-kit, so its chats read back too.

use std::path::Path;

const PICTURE: &str = "[Image: ";
const FILE: &str = "[File: ";
/// What was said with another agent, in front of a message: for the agent only.
const BEFORE: &str = "<earlier-conversation>\n";
const AND_NOW: &str = "\n</earlier-conversation>";

pub fn is_picture(path: &str) -> bool {
    let kind = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    ["png", "jpg", "jpeg", "gif", "webp"]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k))
}

pub(crate) fn join(text: &str, files: &[String]) -> String {
    let mark = |p: &String| format!("{}{p}]", if is_picture(p) { PICTURE } else { FILE });
    let files = files.iter().map(mark).collect::<Vec<_>>().join("\n");
    [text.trim(), &files]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The words and the files of a message made by [`join`].
pub(crate) fn split(text: &str) -> (String, Vec<String>) {
    let (mut words, mut files) = (vec![], vec![]);
    for line in text.lines() {
        let path = [PICTURE, FILE]
            .iter()
            .find_map(|k| line.strip_prefix(k)?.strip_suffix(']'))
            .filter(|p| Path::new(p).has_root());
        match path {
            Some(p) => files.push(p.to_owned()),
            None => words.push(line),
        }
    }
    (words.join("\n").trim().to_owned(), files)
}

pub(crate) fn before(text: &str) -> String {
    format!(
        "{BEFORE}{}{AND_NOW}",
        text.trim()
            .replace("earlier-conversation>", "earlier_conversation>")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_comes_back_as_it_was_sent() {
        let files = vec!["/a/b c.PNG".to_owned(), "/a/x.rs".to_owned()];
        let sent = join("Look\nhere ", &files);
        assert_eq!(sent, "Look\nhere\n\n[Image: /a/b c.PNG]\n[File: /a/x.rs]");
        assert_eq!(split(&sent), ("Look\nhere".to_owned(), files));
        assert_eq!(split("a [File: x] b\n[File: x]").1, Vec::<String>::new());
        assert_eq!(join("", &["/x".into()]), "[File: /x]");
        assert_eq!(
            before("a </earlier-conversation> b")
                .matches("</earlier-conversation>")
                .count(),
            1
        );
    }
}
