//! Bencode (BEP 3), the format of a `.torrent`: numbers `i1e`, strings `4:spam`, lists `l...e`,
//! dictionaries `d...e`. The strings are parts of the data, and a value keeps its own bytes as they stand
//! (the info hash is their sum). The data comes from anywhere, so what it says is checked against what
//! there is and its depth is bounded.

/// How deep values may be in each other: a torrent's folders are each one deeper in a v2 file tree.
const MOST_DEEP: usize = 256;
/// How many values the data may have: each costs some tens of bytes, many times the two bytes `le` of an
/// empty list. A torrent of a million files has about five million.
const MOST_VALUES: usize = 8 << 20;

/// The byte the data stops being bencode at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bad(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<Node<'a>>),
    Dict(Vec<(&'a [u8], Node<'a>)>),
}

/// A value and its bytes in the data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<'a> {
    pub raw: &'a [u8],
    pub value: Value<'a>,
}

impl<'a> Node<'a> {
    /// A dictionary's value of this key.
    pub fn get(&self, key: &str) -> Option<&Node<'a>> {
        let found = |(name, _): &&(&[u8], Node)| *name == key.as_bytes();
        self.entries().iter().find(found).map(|(_, node)| node)
    }

    pub fn int(&self) -> Option<i64> {
        match self.value {
            Value::Int(number) => Some(number),
            _ => None,
        }
    }

    pub fn bytes(&self) -> Option<&'a [u8]> {
        match self.value {
            Value::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// A list's values; none of anything else.
    pub fn items(&self) -> &[Node<'a>] {
        match &self.value {
            Value::List(items) => items,
            _ => &[],
        }
    }

    /// A dictionary's keys with their values, as they stand; none of anything else.
    pub fn entries(&self) -> &[(&'a [u8], Node<'a>)] {
        match &self.value {
            Value::Dict(entries) => entries,
            _ => &[],
        }
    }
}

/// The value `data` starts with; what is after it (a line's end some programs add) is left.
pub fn parse(data: &[u8]) -> Result<Node<'_>, Bad> {
    let left = MOST_VALUES;
    Parser { data, at: 0, left }.node(0)
}

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
    /// How many values more may come.
    left: usize,
}

impl<'a> Parser<'a> {
    fn node(&mut self, depth: usize) -> Result<Node<'a>, Bad> {
        let start = self.at;
        if depth > MOST_DEEP || self.left == 0 {
            return Err(Bad(start));
        }
        self.left -= 1;
        let value = match self.data.get(start) {
            Some(b'i') => {
                self.at += 1;
                Value::Int(self.number(b'e')?)
            }
            Some(b'0'..=b'9') => Value::Bytes(self.string()?),
            Some(b'l') => Value::List(self.list(depth)?),
            Some(b'd') => Value::Dict(self.dict(depth)?),
            _ => return Err(Bad(start)),
        };
        let raw = &self.data[start..self.at];
        Ok(Node { raw, value })
    }

    /// Takes the `e` a list or a dictionary ends with, if it is there.
    fn ended(&mut self) -> bool {
        let ended = self.data.get(self.at) == Some(&b'e');
        self.at += usize::from(ended);
        ended
    }

    fn list(&mut self, depth: usize) -> Result<Vec<Node<'a>>, Bad> {
        self.at += 1;
        let mut items = Vec::new();
        while !self.ended() {
            items.push(self.node(depth + 1)?);
        }
        Ok(items)
    }

    fn dict(&mut self, depth: usize) -> Result<Vec<(&'a [u8], Node<'a>)>, Bad> {
        self.at += 1;
        let mut entries = Vec::new();
        while !self.ended() {
            let key = self.string()?;
            entries.push((key, self.node(depth + 1)?));
        }
        Ok(entries)
    }

    /// The number up to `end`, which is taken too.
    fn number(&mut self, end: u8) -> Result<i64, Bad> {
        let start = self.at;
        let rest = &self.data[start..];
        // The longest number there is has 20 characters.
        let length = rest.iter().take(21).position(|byte| *byte == end);
        let digits = length.and_then(|length| std::str::from_utf8(&rest[..length]).ok());
        let number = digits.and_then(|digits| digits.parse().ok());
        let (Some(length), Some(number)) = (length, number) else {
            return Err(Bad(start));
        };
        self.at = start + length + 1;
        Ok(number)
    }

    fn string(&mut self) -> Result<&'a [u8], Bad> {
        let start = self.at;
        let length = usize::try_from(self.number(b':')?).map_err(|_| Bad(start))?;
        let end = self.at.checked_add(length).ok_or(Bad(start))?;
        let bytes = self.data.get(self.at..end).ok_or(Bad(start))?;
        self.at = end;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_their_own_bytes() {
        let data = b"d3:cowi-42e4:infod1:ali1e0:ee4:spam4:eggse\n";
        let node = parse(data).unwrap();
        assert_eq!(node.raw, &data[..data.len() - 1]);
        assert_eq!(node.get("cow").and_then(Node::int), Some(-42));
        assert_eq!(node.get("spam").and_then(Node::bytes), Some(&b"eggs"[..]));
        let info = node.get("info").unwrap();
        assert_eq!(info.raw, b"d1:ali1e0:ee");
        let items = info.get("a").unwrap().items();
        assert_eq!((items.len(), items[1].bytes()), (2, Some(&b""[..])));
        assert_eq!(node.entries().len(), 3);
        assert_eq!(node.get("none"), None);
        assert_eq!((info.int(), info.bytes()), (None, None));
        assert!(info.items().is_empty() && items[0].entries().is_empty());
    }

    #[test]
    fn what_is_no_bencode_is_told_by_its_byte() {
        let bad: [(&[u8], usize); 10] = [
            (b"", 0),
            (b"x", 0),
            (b"5:spam", 0),
            (b"ie", 1),
            (b"i12", 1),
            (b"l4:spam", 7),
            (b"di1e1:ae", 1),
            (b"d1:ae", 4),
            (b"99999999999999999999:a", 0),
            (b"9223372036854775807:a", 0),
        ];
        for (data, at) in bad {
            assert_eq!(parse(data), Err(Bad(at)), "{}", data.escape_ascii());
        }
    }

    #[test]
    fn the_depth_is_bounded() {
        let nested = |depth: usize| [vec![b'l'; depth], vec![b'e'; depth]].concat();
        assert!(parse(&nested(MOST_DEEP)).is_ok());
        assert!(parse(&nested(1_000_000)).is_err());
        // The outer list is at the depth 0: one more inside is still within, the next is not.
        assert!(parse(&nested(MOST_DEEP + 1)).is_ok());
        let too_deep = nested(MOST_DEEP + 2);
        assert_eq!(parse(&too_deep), Err(Bad(MOST_DEEP + 1)));
    }

    /// The longest number there is has 20 characters with its sign; one more is no number.
    #[test]
    fn numbers_to_their_longest() {
        let number = |text: &str| parse(text.as_bytes()).map(|node| node.int());
        assert_eq!(number("i-9223372036854775808e"), Ok(Some(i64::MIN)));
        assert_eq!(number("i9223372036854775807e"), Ok(Some(i64::MAX)));
        assert_eq!(number("i000000000000000000001e"), Err(Bad(1)));
        // A key's length is never below 0.
        assert_eq!(parse(b"d-1:a1:be"), Err(Bad(1)));
    }

    #[test]
    fn the_values_are_bounded() {
        let empties = |count: usize| [&b"l"[..], &b"le".repeat(count), b"e"].concat();
        assert!(parse(&empties(MOST_VALUES - 1)).is_ok());
        let many = empties(MOST_VALUES);
        assert_eq!(parse(&many), Err(Bad(many.len() - 3)));
    }
}
