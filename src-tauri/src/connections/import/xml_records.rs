//! A flat reading of the XML files JetBrains IDEs write: every element with a given name, with its
//! attributes and the text and attributes of everything inside it, by path.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// One element: its attributes, and inside it `child/grandchild` → text and `child@attribute` → value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmlRecord {
    pub attributes: HashMap<String, String>,
    pub fields: HashMap<String, String>,
}

impl XmlRecord {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// The trimmed text at `path`, if not empty.
    pub fn field(&self, path: &str) -> Option<&str> {
        self.fields
            .get(path)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }
}

/// Every element named `name` in `text`, outermost only; `None` when the text is not well-formed XML.
pub fn records(text: &str, name: &str) -> Option<Vec<XmlRecord>> {
    let mut reader = Reader::from_str(text);
    let mut records = Vec::new();
    let mut current: Option<XmlRecord> = None;
    // The path below the current record's element.
    let mut path: Vec<String> = Vec::new();
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return Some(records),
            Event::Start(element) => match current.as_mut() {
                None if element.name().as_ref() == name => current = Some(record_of(&element)?),
                None => {}
                Some(record) => {
                    path.push(element.name().as_ref().to_owned());
                    add_attributes(record, &path, &element)?;
                }
            },
            Event::Empty(element) => match current.as_mut() {
                None if element.name().as_ref() == name => records.push(record_of(&element)?),
                None => {}
                Some(record) => {
                    path.push(element.name().as_ref().to_owned());
                    add_attributes(record, &path, &element)?;
                    path.pop();
                }
            },
            Event::End(_) if current.is_some() => {
                if path.pop().is_none() {
                    records.extend(current.take());
                }
            }
            Event::Text(text) => append(current.as_mut(), &path, &text),
            Event::CData(data) => append(current.as_mut(), &path, &data),
            Event::GeneralRef(reference) => {
                let resolved = match reference.as_ref() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => reference.resolve_char_ref().ok().flatten(),
                };
                if let Some(char) = resolved {
                    append(current.as_mut(), &path, &char.to_string());
                }
            }
            _ => {}
        }
    }
}

fn record_of(element: &BytesStart<'_>) -> Option<XmlRecord> {
    let mut record = XmlRecord::default();
    for attribute in element.attributes() {
        let attribute = attribute.ok()?;
        record.attributes.insert(
            attribute.key.as_ref().to_owned(),
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()?
                .into_owned(),
        );
    }
    Some(record)
}

fn add_attributes(record: &mut XmlRecord, path: &[String], element: &BytesStart<'_>) -> Option<()> {
    let prefix = path.join("/");
    for attribute in element.attributes() {
        let attribute = attribute.ok()?;
        record.fields.insert(
            format!("{prefix}@{}", attribute.key.as_ref()),
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()?
                .into_owned(),
        );
    }
    Some(())
}

/// Text directly inside the record's element (no path) is ignored.
fn append(record: Option<&mut XmlRecord>, path: &[String], text: &str) {
    let Some(record) = record else {
        return;
    };
    if path.is_empty() {
        return;
    }
    record
        .fields
        .entry(path.join("/"))
        .or_default()
        .push_str(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_hold_their_attributes_and_nested_text_and_attributes_by_path() {
        let xml = r#"<project><component>
            <data-source name="A &amp; B" uuid="1"><user-name>app</user-name>
              <ssl-config><mode>VERIFY_CA</mode><ca-cert>/c&#47;ca.pem</ca-cert></ssl-config>
              <ssh-properties enabled="true"/></data-source>
            <data-source name="Empty" uuid="2"/>
        </component></project>"#;

        let records = records(xml, "data-source").unwrap();

        assert_eq!(records.len(), 2);
        assert_eq!(records[0].attribute("name"), Some("A & B"));
        assert_eq!(records[0].field("user-name"), Some("app"));
        assert_eq!(records[0].field("ssl-config/mode"), Some("VERIFY_CA"));
        assert_eq!(records[0].field("ssl-config/ca-cert"), Some("/c/ca.pem"));
        assert_eq!(records[0].field("ssh-properties@enabled"), Some("true"));
        assert_eq!(records[1].attribute("uuid"), Some("2"));
    }

    #[test]
    fn broken_xml_gives_nothing() {
        assert_eq!(records("<a><b></a>", "b"), None);
    }
}
