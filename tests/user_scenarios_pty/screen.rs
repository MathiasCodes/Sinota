//! What a terminal shows after the output of Sinota. It understands only the
//! sequences which Sinota sends and fails on any other which would move text.

use unicode_width::UnicodeWidthChar;

pub struct Screen {
    /// The text of each cell; empty behind a wide character.
    cells: Vec<Vec<String>>,
    row: usize,
    column: usize,
    /// The start of a sequence whose end has not arrived yet.
    rest: Vec<u8>,
}

impl Screen {
    pub fn new(rows: u16, columns: u16) -> Self {
        Screen {
            cells: vec![vec![" ".to_string(); columns.into()]; rows.into()],
            row: 0,
            column: 0,
            rest: Vec::new(),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let mut input = std::mem::take(&mut self.rest);
        input.extend_from_slice(bytes);
        let mut at = 0;
        while at < input.len() {
            let Some(length) = self.take(&input[at..]) else {
                break;
            };
            at += length;
        }
        self.rest = input.split_off(at);
    }

    /// Handle what `input` begins with. Returns its length, or `None` if it is
    /// incomplete.
    fn take(&mut self, input: &[u8]) -> Option<usize> {
        match input[0] {
            0x1b => self.escape(input),
            b'\r' => {
                self.column = 0;
                Some(1)
            }
            b'\n' => {
                self.row += 1;
                Some(1)
            }
            byte if byte < 0x20 || byte == 0x7f => Some(1),
            byte => {
                let length = match byte {
                    0xf0.. => 4,
                    0xe0.. => 3,
                    0xc0.. => 2,
                    _ => 1,
                };
                let text = std::str::from_utf8(input.get(..length)?).expect("output is UTF-8");
                self.print(text.chars().next().unwrap());
                Some(length)
            }
        }
    }

    fn escape(&mut self, input: &[u8]) -> Option<usize> {
        match input.get(1)? {
            b'[' => {
                let end = 2 + input[2..]
                    .iter()
                    .position(|byte| (0x40..=0x7e).contains(byte))?;
                let parameters = std::str::from_utf8(&input[2..end]).unwrap();
                self.control(parameters, input[end]);
                Some(end + 1)
            }
            // A string such as the window title, up to BEL or ESC \.
            b']' | b'P' | b'_' | b'^' | b'X' => {
                let bell = input.iter().position(|byte| *byte == 0x07).map(|at| at + 1);
                let end = input[2..]
                    .windows(2)
                    .position(|pair| pair == b"\x1b\\")
                    .map(|at| at + 4);
                match (bell, end) {
                    (Some(bell), Some(end)) => Some(bell.min(end)),
                    (one, other) => one.or(other),
                }
            }
            b'(' | b')' => input.get(2).map(|_| 3),
            _ => Some(2),
        }
    }

    fn control(&mut self, parameters: &str, last: u8) {
        let number = |index: usize| {
            parameters
                .split(';')
                .nth(index)
                .and_then(|number| number.parse::<usize>().ok())
                .unwrap_or(1)
        };
        match (last, parameters) {
            (b'H', _) => (self.row, self.column) = (number(0) - 1, number(1) - 1),
            (b'J', "2") | (b'h', "?1049") => self.clear(),
            // Colours, modes, cursor shape, queries and window operations.
            (b'm' | b'h' | b'l' | b'q' | b'u' | b'c' | b'n' | b'p' | b't', _) => {}
            _ => panic!(
                "unknown terminal sequence: CSI {parameters}{}",
                last as char
            ),
        }
    }

    fn clear(&mut self) {
        for cell in self.cells.iter_mut().flatten() {
            *cell = " ".to_string();
        }
    }

    fn print(&mut self, character: char) {
        let width = character.width().unwrap_or(0);
        let Some(row) = self.cells.get_mut(self.row) else {
            return;
        };
        if width == 0 {
            if let Some(cell) = self.column.checked_sub(1).and_then(|at| row.get_mut(at)) {
                cell.push(character);
            }
            return;
        }
        for offset in 0..width {
            if let Some(cell) = row.get_mut(self.column + offset) {
                *cell = match offset {
                    0 => character.to_string(),
                    _ => String::new(),
                };
            }
        }
        self.column += width;
    }

    pub fn text(&self) -> String {
        let lines = self.cells.iter().map(|row| row.concat());
        lines.collect::<Vec<_>>().join("\n")
    }

    /// The text of the alert box in one line, if one is shown.
    pub fn alert(&self) -> Option<String> {
        let (top, left) = self.cells.iter().enumerate().find_map(|(top, row)| {
            // Tables and code blocks have no title.
            let left = row.iter().position(|cell| cell == "┌")?;
            let title: String = row[left + 1..].iter().take(4).map(String::as_str).collect();
            title
                .starts_with(char::is_alphabetic)
                .then_some((top, left))
        })?;
        let right = left
            + self.cells[top][left..]
                .iter()
                .position(|cell| cell == "┐")?;
        let lines = self.cells[top + 1..]
            .iter()
            .take_while(|row| row[left] == "│")
            .map(|row| row[left + 1..right].concat().trim().to_string());
        Some(lines.collect::<Vec<_>>().join(" "))
    }
}

#[test]
fn screen_shows_text_where_it_was_written() {
    let mut screen = Screen::new(3, 12);
    screen.feed(b"old\x1b[?1049h\x1b[2;3H\x1b[1mab\x1b");
    screen.feed(b"[0m\x1b[2;4Hc\x1b]0;title\x07\xe6\x97");
    screen.feed(b"\xa5d\x1b[1;1H");
    assert_eq!(screen.text(), "            \n  ac日d     \n            ");
}

#[test]
fn alert_is_read_beside_the_page() {
    let mut screen = Screen::new(4, 20);
    screen.feed("one ┌Error──┐\r\ntwo │a long │\r\nthr │alert  │\r\nfou └───────┘".as_bytes());
    assert_eq!(screen.alert().as_deref(), Some("a long alert"));
    assert_eq!(Screen::new(4, 20).alert(), None);
}
