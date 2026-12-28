use std::{fmt::Display, ops::RangeInclusive};

use kdl::{KdlDocument, KdlEntry, KdlNode, KdlValue};

use crate::{Config, Place, config::unknown};

#[derive(Clone, Copy)]
struct Scope<'a> {
    entries: &'a [KdlEntry],
    children: Option<&'a KdlDocument>,
}

#[derive(Clone)]
pub struct Group<'a> {
    config: &'a Config,
    scopes: Vec<Scope<'a>>,
}

enum Found<'a> {
    Property(&'a KdlEntry),
    Node(&'a KdlNode),
}

impl Found<'_> {
    fn offset(&self) -> usize {
        match self {
            Found::Property(entry) => entry.span().offset(),
            Found::Node(node) => node.span().offset(),
        }
    }
}

impl<'a> Group<'a> {
    pub(crate) fn root(config: &'a Config) -> Self {
        let scope = Scope {
            entries: &[],
            children: Some(config.document()),
        };
        Self {
            config,
            scopes: vec![scope],
        }
    }

    pub fn group(&self, name: &str) -> Group<'a> {
        let nodes: Vec<&'a KdlNode> = self.named(name).collect();
        for node in &nodes {
            self.config.ask_group(node.span().offset());
            for entry in node.entries().iter().filter(|entry| entry.name().is_none()) {
                let message = format!("{name} takes settings, not a value");
                self.config.report(entry.span().offset(), message);
            }
        }
        let scopes = nodes
            .iter()
            .map(|node| Scope {
                entries: node.entries(),
                children: node.children(),
            })
            .collect();
        Group {
            config: self.config,
            scopes,
        }
    }

    pub fn named_groups(&self, kind: &str) -> Vec<(&'a str, Group<'a>)> {
        let mut found: Vec<(&'a str, &'a KdlNode)> = Vec::new();
        for node in self.named(kind) {
            let offset = node.span().offset();
            let Some(name) = name_of(node) else {
                self.config.ask_setting(offset);
                let message = format!(
                    "{kind} takes one name of ASCII letters, digits, - and _, as in {kind} \"name\""
                );
                self.config.report(offset, message);
                continue;
            };
            if let Some(at) = found.iter().position(|&(earlier, _)| earlier == name) {
                let (_, earlier) = found.remove(at);
                let ignored = earlier.span().offset();
                self.config.ask_setting(ignored);
                let kept = self.config.place(offset);
                let message =
                    format!("{kind} {name:?} is set again at {kept}, so this {kind} is ignored");
                self.config.report(ignored, message);
            }
            self.config.ask_group(offset);
            found.push((name, node));
        }
        found
            .into_iter()
            .map(|(name, node)| {
                let scope = Scope {
                    entries: node.entries(),
                    children: node.children(),
                };
                let group = Group {
                    config: self.config,
                    scopes: vec![scope],
                };
                (name, group)
            })
            .collect()
    }

    pub fn setting(&self, key: &str) -> Option<Value<'a>> {
        let found: Vec<Found<'a>> = self
            .scopes
            .iter()
            .flat_map(|scope| {
                let properties = scope
                    .entries
                    .iter()
                    .filter(|entry| entry.name().is_some_and(|name| name.value() == key))
                    .map(Found::Property);
                properties.chain(nodes(scope, key).map(Found::Node))
            })
            .collect();
        for item in &found {
            self.config.ask_setting(item.offset());
        }
        let (last, earlier) = found.split_last()?;
        let kept = self.config.place(last.offset());
        for item in earlier {
            let message = format!("{key} is set again at {kept}, so this value is ignored");
            self.config.report(item.offset(), message);
        }
        let (name, entry) = match *last {
            Found::Property(entry) => (entry.name()?.value(), entry),
            Found::Node(node) => match single_argument(node) {
                Some(entry) => (node.name().value(), entry),
                None => {
                    let message = format!("{key} takes one value");
                    self.config.report(node.span().offset(), message);
                    return None;
                }
            },
        };
        Some(Value {
            config: self.config,
            name,
            entry,
        })
    }

    pub fn holds_value(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .flat_map(|scope| {
                let properties = scope
                    .entries
                    .iter()
                    .filter(|entry| entry.name().is_some_and(|key| key.value() == name))
                    .map(|_| true);
                properties.chain(nodes(scope, name).map(|node| single_argument(node).is_some()))
            })
            .last()
            .unwrap_or(false)
    }

    pub fn nodes(&self, name: &str) -> Vec<Node<'a>> {
        self.named(name)
            .map(|node| {
                self.config.ask_setting(node.span().offset());
                Node::new(self.config, node)
            })
            .collect()
    }

    fn named(&self, name: &str) -> impl Iterator<Item = &'a KdlNode> {
        self.scopes.iter().flat_map(move |scope| nodes(scope, name))
    }
}

#[derive(Clone, Copy)]
pub struct Node<'a> {
    config: &'a Config,
    node: &'a KdlNode,
}

impl<'a> Node<'a> {
    fn new(config: &'a Config, node: &'a KdlNode) -> Self {
        let name = node.name().value();
        for entry in node.entries() {
            if let Some(key) = entry.name() {
                config.report(entry.span().offset(), unknown(key.value(), Some(name)));
            }
        }
        Node { config, node }
    }

    pub fn name(&self) -> &'a str {
        self.node.name().value()
    }

    pub fn place(&self) -> Place {
        self.config.place(self.node.span().offset())
    }

    pub fn values(&self) -> Vec<Value<'a>> {
        let name = self.name();
        self.node
            .entries()
            .iter()
            .filter(|entry| entry.name().is_none())
            .map(|entry| Value {
                config: self.config,
                name,
                entry,
            })
            .collect()
    }

    pub fn children(&self) -> Vec<Node<'a>> {
        self.node
            .children()
            .into_iter()
            .flat_map(KdlDocument::nodes)
            .map(|node| Node::new(self.config, node))
            .collect()
    }

    pub fn report(&self, message: impl Into<String>) {
        self.config.report(self.node.span().offset(), message);
    }
}

fn nodes<'a>(scope: &Scope<'a>, name: &str) -> impl Iterator<Item = &'a KdlNode> {
    scope
        .children
        .into_iter()
        .flat_map(KdlDocument::nodes)
        .filter(move |node| node.name().value() == name)
}

fn name_of(node: &KdlNode) -> Option<&str> {
    let mut arguments = node.entries().iter().filter(|entry| entry.name().is_none());
    let name = arguments.next()?.value().as_string()?;
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let fits = !name.is_empty() && name.chars().all(allowed);
    (fits && arguments.next().is_none()).then_some(name)
}

fn single_argument(node: &KdlNode) -> Option<&KdlEntry> {
    match node.entries() {
        [entry]
            if entry.name().is_none()
                && node.children().is_none_or(|children| children.is_empty()) =>
        {
            Some(entry)
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub struct Value<'a> {
    config: &'a Config,
    name: &'a str,
    entry: &'a KdlEntry,
}

impl<'a> Value<'a> {
    pub fn place(&self) -> Place {
        self.config.place(self.entry.span().offset())
    }

    pub fn string(&self) -> Option<&'a str> {
        let string = self.entry.value().as_string();
        string.or_else(|| self.reject("a string"))
    }

    pub fn boolean(&self) -> Option<bool> {
        let boolean = self.entry.value().as_bool();
        boolean.or_else(|| self.reject("#true or #false"))
    }

    pub fn integer(&self, range: RangeInclusive<i64>) -> Option<i64> {
        let integer = self.entry.value().as_integer();
        let integer = integer.and_then(|integer| i64::try_from(integer).ok());
        integer
            .filter(|integer| range.contains(integer))
            .or_else(|| {
                let (start, end) = range.into_inner();
                self.reject(format!("a whole number from {start} to {end}"))
            })
    }

    pub fn number(&self, range: RangeInclusive<f64>) -> Option<f64> {
        let number = match *self.entry.value() {
            KdlValue::Integer(integer) => Some(integer as f64),
            KdlValue::Float(float) => Some(float),
            _ => None,
        };
        number.filter(|number| range.contains(number)).or_else(|| {
            let (start, end) = range.into_inner();
            self.reject(format!("a number from {start} to {end}"))
        })
    }

    pub fn number_or_false(&self, range: RangeInclusive<f64>) -> Option<Option<f64>> {
        if self.entry.value().as_bool() == Some(false) {
            return Some(None);
        }
        let number = match *self.entry.value() {
            KdlValue::Integer(integer) => Some(integer as f64),
            KdlValue::Float(float) => Some(float),
            _ => None,
        };
        let number = number.filter(|number| range.contains(number));
        number.map(Some).or_else(|| {
            let (start, end) = range.into_inner();
            self.reject(format!("a number from {start} to {end}, or #false"))
        })
    }

    pub fn percent(&self, range: RangeInclusive<f64>) -> Option<f64> {
        let percent = self.entry.value().as_string().and_then(percent);
        percent
            .filter(|percent| range.contains(percent))
            .or_else(|| {
                let (start, end) = range.into_inner();
                self.reject(format!(
                    "a percentage from {start}% to {end}%, such as \"80%\""
                ))
            })
    }

    pub fn choice<T: Copy>(&self, choices: &[(&str, T)]) -> Option<T> {
        let string = self.entry.value().as_string();
        let found = choices.iter().find(|(name, _)| Some(*name) == string);
        found.map(|(_, choice)| *choice).or_else(|| {
            let names: Vec<&str> = choices.iter().map(|(name, _)| *name).collect();
            self.reject(listed(&names))
        })
    }

    pub fn choice_or_boolean<T: Copy>(
        &self,
        choices: &[(&str, T)],
        boolean: impl FnOnce(bool) -> T,
    ) -> Option<T> {
        if let Some(value) = self.entry.value().as_bool() {
            return Some(boolean(value));
        }
        let string = self.entry.value().as_string();
        let found = choices.iter().find(|(name, _)| Some(*name) == string);
        found.map(|(_, choice)| *choice).or_else(|| {
            let names = choices.iter().map(|(name, _)| *name);
            let names: Vec<&str> = ["#true", "#false"].into_iter().chain(names).collect();
            self.reject(listed(&names))
        })
    }

    pub fn parsed<T>(
        &self,
        wanted: impl Display,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let parsed = self.entry.value().as_string().and_then(parse);
        parsed.or_else(|| self.reject(wanted))
    }

    pub fn report(&self, message: impl Into<String>) {
        self.config.report(self.entry.span().offset(), message);
    }

    fn reject<T>(&self, wanted: impl Display) -> Option<T> {
        let message = format!("{} takes {wanted}", self.name);
        self.config.report(self.entry.span().offset(), message);
        None
    }
}

fn listed(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => "nothing".to_string(),
    }
}

fn percent(text: &str) -> Option<f64> {
    let number = text.strip_suffix('%')?;
    let (whole, fraction) = number.split_once('.').unwrap_or((number, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if digits(whole) && digits(fraction) {
        number.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the text that a percentage accepts.
    // Simulates percentages as users write them, and forms that str::parse
    // would take as numbers but a percentage should not.
    #[test]
    fn reads_plain_decimal_percentages() {
        // Whole and decimal numbers before the sign are accepted.
        assert_eq!(percent("80%"), Some(80.0));
        assert_eq!(percent("62.5%"), Some(62.5));
        // A missing sign, part or digit is rejected.
        for text in ["80", "%", ".5%", "5.%", "+5%", "-5%", "1e2%", "inf%", "5 %"] {
            assert_eq!(percent(text), None, "{text}");
        }
    }
}
