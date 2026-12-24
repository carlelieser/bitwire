use std::collections::BTreeMap;

/// An owned bencode value; dictionaries encode in key order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bencode {
    Integer(i64),
    Bytes(Vec<u8>),
    List(Vec<Bencode>),
    Dict(BTreeMap<Vec<u8>, Bencode>),
}

impl Bencode {
    pub fn text(text: &str) -> Self {
        Self::Bytes(text.as_bytes().to_vec())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut output = Vec::new();
        self.write(&mut output);
        output
    }

    /// The entry `key` of a dictionary, to change in place.
    pub fn entry(&mut self, key: &str) -> Option<&mut Self> {
        match self {
            Self::Dict(entries) => entries.get_mut(key.as_bytes()),
            _ => None,
        }
    }

    pub fn insert(&mut self, key: &str, value: Self) {
        if let Self::Dict(entries) = self {
            entries.insert(key.as_bytes().to_vec(), value);
        }
    }

    pub fn remove(&mut self, key: &str) {
        if let Self::Dict(entries) = self {
            entries.remove(key.as_bytes());
        }
    }

    fn write(&self, output: &mut Vec<u8>) {
        match self {
            Self::Integer(number) => output.extend_from_slice(format!("i{number}e").as_bytes()),
            Self::Bytes(bytes) => write_bytes(bytes, output),
            Self::List(items) => {
                output.push(b'l');
                items.iter().for_each(|item| item.write(output));
                output.push(b'e');
            }
            Self::Dict(entries) => {
                output.push(b'd');
                for (key, value) in entries {
                    write_bytes(key, output);
                    value.write(output);
                }
                output.push(b'e');
            }
        }
    }
}

fn write_bytes(bytes: &[u8], output: &mut Vec<u8>) {
    output.extend_from_slice(format!("{}:", bytes.len()).as_bytes());
    output.extend_from_slice(bytes);
}
