//! Minimal single-line text input with a char-indexed cursor.

#[derive(Clone, Debug, Default)]
pub struct TextInput {
    chars: Vec<char>,
    pub cursor: usize,
}

impl TextInput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_value(value: &str) -> Self {
        let chars: Vec<char> = value.chars().collect();
        let cursor = chars.len();
        Self { chars, cursor }
    }

    pub fn value(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.chars.len());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.chars.len();
    }

    pub fn clear(&mut self) {
        self.chars.clear();
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing() {
        let mut t = TextInput::with_value("abc");
        t.home();
        t.insert('x');
        assert_eq!(t.value(), "xabc");
        t.backspace();
        assert_eq!(t.value(), "abc");
        t.end(); // cursor was at 0 after backspace; move to end first
        t.left(); // cursor now sits on 'c'
        t.delete(); // deletes the char under the cursor → "ab"
        assert_eq!(t.value(), "ab");
        t.end();
        t.insert('c');
        assert_eq!(t.value(), "abc");
        t.clear();
        assert!(t.is_empty());
    }
}
