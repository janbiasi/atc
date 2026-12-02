//! A single-line text field: the URL and the sources in the playground.

/// The text and a cursor counted in chars, so it never splits a UTF-8
/// sequence.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Input {
    text: String,
    cursor: usize,
}

impl Input {
    pub fn new(text: &str) -> Self {
        Input {
            text: text.into(),
            cursor: text.chars().count(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    #[cfg(test)]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The byte offset of char `n`, or the end.
    fn byte(&self, n: usize) -> usize {
        self.text
            .char_indices()
            .nth(n)
            .map_or(self.text.len(), |(i, _)| i)
    }

    pub fn insert(&mut self, c: char) {
        let at = self.byte(self.cursor);
        self.text.insert(at, c);
        self.cursor = self.cursor.saturating_add(1);
    }

    /// Inserts pasted text, with line breaks and tabs turned into spaces.
    pub fn paste(&mut self, s: &str) {
        for c in s.trim().chars() {
            self.insert(if c.is_control() { ' ' } else { c });
        }
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor = self.cursor.saturating_sub(1);
            self.remove(self.cursor, self.cursor.saturating_add(1));
        }
    }

    pub fn delete(&mut self) {
        self.remove(self.cursor, self.cursor.saturating_add(1));
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = self.cursor.saturating_add(1).min(self.len());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.len();
    }

    /// Ctrl-U: deletes everything before the cursor.
    pub fn kill_to_start(&mut self) {
        self.remove(0, self.cursor);
        self.cursor = 0;
    }

    /// Ctrl-K: deletes everything after the cursor.
    pub fn kill_to_end(&mut self) {
        self.remove(self.cursor, self.len());
    }

    /// Ctrl-W: deletes the word before the cursor, and the spaces after it.
    pub fn delete_word(&mut self) {
        let before: Vec<char> = self.text.chars().take(self.cursor).collect();
        let mut start = before.len();
        while start > 0
            && before
                .get(start.saturating_sub(1))
                .is_some_and(|c| c.is_whitespace())
        {
            start = start.saturating_sub(1);
        }
        while start > 0
            && before
                .get(start.saturating_sub(1))
                .is_some_and(|c| !c.is_whitespace())
        {
            start = start.saturating_sub(1);
        }
        self.remove(start, self.cursor);
        self.cursor = start;
    }

    /// Removes chars `from..to`.
    fn remove(&mut self, from: usize, to: usize) {
        let (a, b) = (self.byte(from), self.byte(to));
        if a < b {
            self.text.replace_range(a..b, "");
        }
    }

    /// The part of the text that fits `width` columns with the cursor in
    /// view, and the cursor's column in it. Assumes one column per char,
    /// which holds for URLs and process names.
    pub fn view(&self, width: usize) -> (String, usize) {
        let width = width.max(1);
        let skip = self.cursor.saturating_sub(width.saturating_sub(1));
        let shown = self.text.chars().skip(skip).take(width).collect();
        (shown, self.cursor.saturating_sub(skip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_at_the_cursor() {
        let mut i = Input::new("ac");
        i.left();
        i.insert('b');
        assert_eq!((i.text(), i.cursor()), ("abc", 2));
        i.backspace();
        assert_eq!((i.text(), i.cursor()), ("ac", 1));
        i.delete();
        assert_eq!((i.text(), i.cursor()), ("a", 1));
        i.right();
        assert_eq!(i.cursor(), 1, "the cursor stops at the end");
        i.home();
        i.backspace();
        assert_eq!((i.text(), i.cursor()), ("a", 0));
    }

    #[test]
    fn handles_multibyte_chars() {
        let mut i = Input::new("çé");
        i.left();
        i.insert('ü');
        assert_eq!(i.text(), "çüé");
        i.end();
        i.backspace();
        assert_eq!(i.text(), "çü");
    }

    #[test]
    fn kills_and_words() {
        let mut i = Input::new("slack  teams kitty");
        i.delete_word();
        assert_eq!(i.text(), "slack  teams ");
        i.delete_word();
        assert_eq!(i.text(), "slack  ");
        i.home();
        i.right();
        i.kill_to_end();
        assert_eq!(i.text(), "s");
        i.insert('x');
        i.left();
        i.kill_to_start();
        assert_eq!((i.text(), i.cursor()), ("x", 0));
    }

    #[test]
    fn paste_flattens_lines() {
        let mut i = Input::default();
        i.paste(" https://example.com/a\nb\t\n");
        assert_eq!(i.text(), "https://example.com/a b");
    }

    #[test]
    fn view_scrolls_to_the_cursor() {
        let i = Input::new("abcdefgh");
        assert_eq!(i.view(4), ("fgh".to_string(), 3));
        let mut j = i.clone();
        j.home();
        assert_eq!(j.view(4), ("abcd".to_string(), 0));
        assert_eq!(Input::default().view(0), (String::new(), 0));
    }
}
