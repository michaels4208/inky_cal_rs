//! Splits iCal text into nested components and their properties (RFC 5545,
//! section 3). Malformed lines are skipped rather than failing the whole file.

#[derive(Debug, Default)]
pub struct Component {
    pub name: String,
    pub properties: Vec<Property>,
    pub children: Vec<Component>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Component {
    pub fn property(&self, name: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find(|property| property.name == name)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.property(name).map(|property| property.value.as_str())
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Property> {
        self.properties
            .iter()
            .filter(move |property| property.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Component> {
        self.children.iter().filter(move |child| child.name == name)
    }
}

impl Property {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The value as text, without its escapes.
    pub fn text(&self) -> String {
        let mut text = String::with_capacity(self.value.len());
        let mut chars = self.value.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n' | 'N') => text.push('\n'),
                    Some(escaped) => text.push(escaped),
                    None => {}
                },
                c => text.push(c),
            }
        }
        text
    }
}

/// Returns the top-level `VCALENDAR` components.
pub fn parse(ical: &[u8]) -> Vec<Component> {
    let mut root = Component::default();
    let mut open: Vec<Component> = Vec::new();

    for property in unfold(ical).lines().filter_map(parse_line) {
        match property.name.as_str() {
            "BEGIN" => open.push(Component {
                name: property.value.trim().to_ascii_uppercase(),
                ..Component::default()
            }),
            "END" => {
                if let Some(done) = open.pop() {
                    open.last_mut().unwrap_or(&mut root).children.push(done);
                }
            }
            _ => {
                if let Some(component) = open.last_mut() {
                    component.properties.push(property);
                }
            }
        }
    }
    root.children.retain(|child| child.name == "VCALENDAR");
    root.children
}

/// Joins continuation lines. This works on bytes because a line can be folded in
/// the middle of a UTF-8 character.
fn unfold(ical: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(ical.len());
    for line in ical.split(|&byte| byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let [b' ' | b'\t', rest @ ..] = line {
            bytes.extend_from_slice(rest);
        } else {
            bytes.push(b'\n');
            bytes.extend_from_slice(line);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Parses `NAME;PARAM=value;PARAM="quoted":value`.
fn parse_line(line: &str) -> Option<Property> {
    let line = line.trim_start_matches('\u{FEFF}');
    let mut quoted = false;
    let mut parts = Vec::new();
    let mut start = 0;
    let mut value = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' | ':' if !quoted => {
                parts.push(&line[start..i]);
                start = i + 1;
                if c == ':' {
                    value = Some(&line[start..]);
                    break;
                }
            }
            _ => {}
        }
    }
    let value = value?.to_owned();
    let (name, params) = parts.split_first()?;
    Some(Property {
        name: name.trim().to_ascii_uppercase(),
        params: params
            .iter()
            .filter_map(|param| param.split_once('='))
            .map(|(key, value)| {
                let value = value.trim_matches('"').to_owned();
                (key.trim().to_ascii_uppercase(), value)
            })
            .collect(),
        value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_components() {
        let ical = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:One\r\nBEGIN:VALARM\r\n\
            SUMMARY:Alarm\r\nEND:VALARM\r\nnonsense\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let calendars = parse(ical);
        assert_eq!(calendars.len(), 1);
        let event = calendars[0].children_named("VEVENT").next().unwrap();
        assert_eq!(event.properties.len(), 1);
        assert_eq!(event.value("SUMMARY"), Some("One"));
    }

    #[test]
    fn unfolds_inside_a_character() {
        // "é" is C3 A9.
        assert_eq!(unfold(b"A:caf\xC3\r\n \xA9\r\nB:x"), "\nA:café\nB:x");
    }

    #[test]
    fn parses_quoted_parameters() {
        let property = parse_line(r#"dtstart;TZID="A:B;C";VALUE=DATE:2026:01"#).unwrap();
        assert_eq!(property.name, "DTSTART");
        assert_eq!(property.param("TZID"), Some("A:B;C"));
        assert_eq!(property.param("VALUE"), Some("DATE"));
        assert_eq!(property.value, "2026:01");
    }

    #[test]
    fn unescapes_text() {
        let property = parse_line(r"SUMMARY:Eggs\, milk\; a\\b\nmore").unwrap();
        assert_eq!(property.text(), "Eggs, milk; a\\b\nmore");
    }
}
