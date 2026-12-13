//! GUI calls carry either inline Java objects or argument bytes for resolution against a later tracker.
pub mod delta;
pub mod game_view;
mod inputs;
pub mod views;
use super::{
    JavaString, MAX_ARRAY, MAX_PAYLOAD, invalid,
    object_stream::{self, Object, Value},
    read_array, read_descriptor, read_string, write_descriptor, write_string,
};
pub use inputs::PlayerInput;
pub(in crate::netplay) use inputs::{card_reference, player_reference, selected_card_id};
use std::io;

pub const PROTOCOL_METHODS: &str = include_str!("../../resources/protocol-methods.txt");
const METHOD_ENUM: &str = "forge.gamemodes.net.ProtocolMethod";
const OBJECT_ARRAY: &str = "[Ljava.lang.Object;";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuiEvent {
    pub id: i32,
    pub method: String,
    pub arguments: Arguments,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Arguments {
    Inline(InlineArguments),
    /// A separate Java object stream. The original client resolves it after earlier state deltas.
    Deferred(Vec<u8>),
}

/// The element stream retains Java object identity, including references into the enclosing GUI message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InlineArguments {
    array_class: String,
    count: usize,
    elements: Vec<u8>,
}

impl InlineArguments {
    pub fn from_text(fields: &[Option<JavaString>]) -> io::Result<Self> {
        if fields.len() > MAX_ARRAY {
            return Err(invalid("too many GUI arguments"));
        }
        let mut elements = Vec::new();
        for field in fields {
            write_string(&mut elements, field)?;
        }
        Ok(Self {
            array_class: OBJECT_ARRAY.to_owned(),
            count: fields.len(),
            elements,
        })
    }

    pub fn from_objects(fields: &[Object]) -> io::Result<Self> {
        if fields.len() > MAX_ARRAY {
            return Err(invalid("too many GUI arguments"));
        }
        Ok(Self {
            array_class: OBJECT_ARRAY.to_owned(),
            count: fields.len(),
            elements: object_stream::encode_inline(fields)?,
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn starts_with_object_class(&self, class: &str) -> bool {
        // The first object cannot refer to a descriptor from a later array element.
        let Some(mut descriptor) = self.elements.strip_prefix(&[0x73, 0x72, 1]) else {
            return false;
        };
        JavaString::read_short(&mut descriptor)
            .is_ok_and(|name| name.0.iter().copied().eq(class.encode_utf16()))
            && descriptor.starts_with(&[0x78])
    }
}

impl GuiEvent {
    /// Interpret supported data objects in inline or deferred arguments.
    pub fn object_arguments(&self) -> io::Result<Vec<Object>> {
        match &self.arguments {
            Arguments::Inline(args) => object_stream::decode_inline(
                &args.elements,
                args.count,
                args.array_class == OBJECT_ARRAY,
                &self.method,
            ),
            Arguments::Deferred(bytes) => {
                let args = object_stream::decode(bytes)?;
                let Some(Value::Array(values)) = args.as_deref() else {
                    return Err(invalid("expected a deferred object array"));
                };
                Ok(values.clone())
            }
        }
    }

    /// Returns text and null arguments for calls such as showErrorDialog. Other objects remain serialized.
    pub fn text_arguments(&self) -> io::Result<Vec<Option<JavaString>>> {
        let Arguments::Inline(args) = &self.arguments else {
            return Err(invalid("GUI arguments need deferred resolution"));
        };
        // Handles 0..4 are the outer class, object, enum class, java.lang.Enum and enum instance.
        // Handle 5 is the enum name, followed by the object-array descriptor and the array itself.
        let mut handles = vec![None; 8];
        handles[5] = Some(self.method.as_str().into());
        let mut bytes = args.elements.as_slice();
        let fields = (0..args.count)
            .map(|_| read_string(&mut bytes, &mut handles))
            .collect::<io::Result<_>>()?;
        if !bytes.is_empty() {
            return Err(invalid("trailing GUI argument bytes"));
        }
        Ok(fields)
    }

    pub(super) fn write(&self, out: &mut Vec<u8>) -> io::Result<()> {
        if !PROTOCOL_METHODS.lines().any(|name| name == self.method) {
            return Err(invalid("unknown GUI protocol method"));
        }
        out.extend_from_slice(&self.id.to_be_bytes());
        match &self.arguments {
            Arguments::Inline(_) => out.push(0x70),
            Arguments::Deferred(bytes) => {
                if bytes.len() > MAX_ARRAY {
                    return Err(invalid("oversized encoded GUI arguments"));
                }
                out.push(0x75);
                write_descriptor(out, "[B")?;
                out.extend_from_slice(&(bytes.len() as i32).to_be_bytes());
                out.extend_from_slice(bytes);
            }
        }
        out.extend_from_slice(&[0x7e, 0x72, 1]); // TC_ENUM, thin class descriptor
        JavaString::from(METHOD_ENUM).write_short(out)?;
        out.push(0x78);
        write_descriptor(out, "java.lang.Enum")?;
        write_string(out, &Some(self.method.as_str().into()))?;
        out.push(0x75); // objects
        let (class, count, elements) = match &self.arguments {
            Arguments::Inline(args) => (
                args.array_class.as_str(),
                args.count,
                args.elements.as_slice(),
            ),
            Arguments::Deferred(_) => (OBJECT_ARRAY, 0, &[][..]),
        };
        write_descriptor(out, class)?;
        out.extend_from_slice(&(count as i32).to_be_bytes());
        if elements.len() > MAX_PAYLOAD - out.len() {
            return Err(invalid("oversized GUI message"));
        }
        out.extend_from_slice(elements);
        Ok(())
    }

    pub(super) fn read(input: &mut &[u8]) -> io::Result<Self> {
        let id = i32::from_be_bytes(read_array(input)?);
        let encoded = match read_array::<1>(input)? {
            [0x70] => None,
            [0x75] if read_descriptor(input)? == "[B" => {
                let len = array_length(input)?;
                let (data, rest) = input
                    .split_at_checked(len)
                    .ok_or_else(|| invalid("incomplete GUI argument stream"))?;
                *input = rest;
                Some(data.to_vec())
            }
            _ => return Err(invalid("expected GUI encoded arguments")),
        };
        if read_array::<3>(input)? != [0x7e, 0x72, 1]
            || JavaString::read_short(input)? != METHOD_ENUM.into()
            || read_array::<1>(input)? != [0x78]
            || read_descriptor(input)? != "java.lang.Enum"
        {
            return Err(invalid("invalid GUI protocol enum"));
        }
        if read_array::<1>(input)? != [0x74] {
            return Err(invalid("expected protocol method name"));
        }
        let method = JavaString::read_short(input)?.to_string();
        if !PROTOCOL_METHODS.lines().any(|name| name == method) {
            return Err(invalid("unknown GUI protocol method"));
        }
        if read_array::<1>(input)? != [0x75] {
            return Err(invalid("expected GUI object array"));
        }
        let class = read_descriptor(input)?;
        if !(class.starts_with("[L") && class.ends_with(';') || class.starts_with("[[")) {
            return Err(invalid("expected reference array for GUI objects"));
        }
        let count = array_length(input)?;
        if count > input.len() || (count == 0 && !input.is_empty()) {
            return Err(invalid("invalid GUI argument count"));
        }
        let arguments = if let Some(data) = encoded {
            if count != 0 || class != OBJECT_ARRAY {
                return Err(invalid("invalid deferred GUI object array"));
            }
            Arguments::Deferred(data)
        } else {
            Arguments::Inline(InlineArguments {
                array_class: class,
                count,
                elements: std::mem::take(input).to_vec(),
            })
        };
        Ok(Self {
            id,
            method,
            arguments,
        })
    }
}

fn array_length(input: &mut &[u8]) -> io::Result<usize> {
    let count = u32::from_be_bytes(read_array(input)?) as usize;
    if count > MAX_ARRAY {
        return Err(invalid("Java array exceeds wire size limit"));
    }
    Ok(count)
}
