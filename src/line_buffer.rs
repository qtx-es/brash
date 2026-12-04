#[derive(Default)]
pub struct LineBuffer {
    partial: String,
}


impl LineBuffer {
    pub fn process(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        let text = String::from_utf8_lossy(chunk);
        let mut chars = text.chars().peekable();

        while let Some(ch) = chars.next() {
            match ch {
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                        lines.push(std::mem::take(&mut self.partial));
                    } else {
                        self.partial.clear();
                    }
                }
                '\n' => {
                    lines.push(std::mem::take(&mut self.partial));
                }
                _ => {
                    self.partial.push(ch);
                }
            }
        }

        lines
    }

    pub fn flush(&mut self) -> Vec<String> {
        if self.partial.is_empty() {
            vec![]
        } else {
            vec![std::mem::take(&mut self.partial)]
        }
    }

    pub fn partial(&self) -> &str {
        &self.partial
    }

    pub fn reset(&mut self) {
        self.partial.clear();
    }
}
